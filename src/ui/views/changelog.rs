use crate::models::{ReleaseInfo, RemoteEngineInfo, APP_VERSION, DEDRM_SOURCE_URL};
use crate::ui::theme::{
    action_button, action_button_icon, font_medium, progress_track, render_markdown_changelog,
    section_surface, status_dot_label, ButtonVariant, IconKind, ACCENT, ACCENT_LIGHT, BG_RAISED,
    CONTROL_HEIGHT, ERROR, HAIRLINE_SOLID, RADIUS_PILL, SUCCESS, TEXT_MUTED, TEXT_PRIMARY,
    TEXT_SECONDARY,
};
use crate::updater::EMBEDDED_CHANGELOG;
use egui::{CornerRadius, Frame, Margin, OpenUrl, RichText, Stroke, Ui};

pub struct ChangelogViewState<'a> {
    pub is_checking: bool,
    pub has_checked: bool,
    pub is_downloading: bool,
    pub download_progress: f32,
    pub update_ready_to_apply: bool,
    pub latest_is_newer: bool,
    pub releases: &'a [ReleaseInfo],
    pub error: &'a Option<String>,
    pub local_engines: &'a [String],
    pub remote_engines: &'a [RemoteEngineInfo],
    pub is_checking_engines: bool,
    pub is_syncing_engines: bool,
    pub engines_error: &'a Option<String>,
}

pub enum ChangelogAction {
    CheckUpdates,
    DownloadLatestUpdate,
    ApplyUpdateNow,
    CheckRemoteEngines,
    SyncMissingEngines,
}

pub fn render_changelog_view(
    ui: &mut Ui,
    state: ChangelogViewState<'_>,
) -> Vec<ChangelogAction> {
    let mut actions = Vec::new();

    ui.label(
        RichText::new("업데이트")
            .font(font_medium(20.0))
            .color(TEXT_PRIMARY),
    );
    ui.add_space(12.0);

    // 1. App release updater card
    section_surface(ui, "앱 버전", |ui| {
        ui.horizontal(|ui| {
            ui.set_height(CONTROL_HEIGHT);
            ui.label(
                RichText::new(format!("v{APP_VERSION}"))
                    .font(font_medium(16.0))
                    .color(TEXT_PRIMARY),
            );
            ui.add_space(10.0);
            if state.is_checking {
                status_dot_label(ui, "GitHub에서 확인 중...", ACCENT, TEXT_SECONDARY);
            } else if state.update_ready_to_apply {
                status_dot_label(ui, "업데이트 적용 준비 완료", SUCCESS, TEXT_PRIMARY);
            } else if state.latest_is_newer {
                let tag = state
                    .releases
                    .first()
                    .map(|r| r.tag_name.as_str())
                    .unwrap_or("새 버전");
                status_dot_label(ui, &format!("{tag} 업데이트 가능"), ACCENT, TEXT_PRIMARY);
            } else if state.error.is_some() {
                status_dot_label(ui, "원격 확인 실패", ERROR, ERROR);
            } else if state.has_checked {
                status_dot_label(ui, "최신 버전입니다", SUCCESS, TEXT_SECONDARY);
            } else {
                status_dot_label(ui, "업데이트 확인 대기", TEXT_MUTED, TEXT_MUTED);
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if state.update_ready_to_apply {
                    if action_button(
                        ui,
                        "cl_apply",
                        true,
                        ButtonVariant::Primary,
                        "재실행하여 적용",
                    )
                    .clicked()
                    {
                        actions.push(ChangelogAction::ApplyUpdateNow);
                    }
                } else if state.latest_is_newer {
                    if state
                        .releases
                        .first()
                        .and_then(|r| r.exe_download_url.as_ref())
                        .is_some()
                    {
                        let dl_label = if state.is_downloading {
                            "다운로드 중..."
                        } else {
                            "지금 업데이트"
                        };
                        if action_button(
                            ui,
                            "cl_dl",
                            !state.is_downloading,
                            ButtonVariant::Primary,
                            dl_label,
                        )
                        .clicked()
                        {
                            actions.push(ChangelogAction::DownloadLatestUpdate);
                        }
                    } else if let Some(url) = state
                        .releases
                        .first()
                        .map(|r| r.html_url.as_str())
                        .filter(|u| !u.is_empty())
                    {
                        if action_button(
                            ui,
                            "cl_open_release",
                            true,
                            ButtonVariant::Primary,
                            "릴리즈 페이지 열기",
                        )
                        .clicked()
                        {
                            ui.ctx().open_url(OpenUrl::new_tab(url));
                        }
                    }
                }

                if action_button(
                    ui,
                    "cl_check",
                    !state.is_checking && !state.is_downloading,
                    ButtonVariant::Secondary,
                    "업데이트 확인",
                )
                .clicked()
                {
                    actions.push(ChangelogAction::CheckUpdates);
                }
            });
        });

        if state.is_downloading {
            ui.add_space(10.0);
            progress_track(
                ui,
                "cl_dl_prog",
                state.download_progress,
                "실행 파일 다운로드 및 무결성 검증",
                &format!("{:.0}%", state.download_progress * 100.0),
            );
        }

        if let Some(err) = state.error {
            ui.add_space(8.0);
            ui.label(
                RichText::new(format!("원격 조회 실패 (내장 로그 표시): {err}"))
                    .size(11.5)
                    .color(ERROR),
            );
        }
    });

    ui.add_space(12.0);

    // 2. Remote DeDRM Engine Sync card (buttons cleanly placed in header row)
    section_surface(ui, "", |ui| {
        let missing_count = state
            .remote_engines
            .iter()
            .filter(|r| !state.local_engines.contains(&r.version_label))
            .count();

        ui.horizontal(|ui| {
            ui.set_height(CONTROL_HEIGHT);
            ui.label(
                RichText::new("DeDRM 엔진 (MS_KINDLE_*.exe) 동기화")
                    .font(font_medium(13.5))
                    .color(TEXT_PRIMARY),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if missing_count > 0 {
                    if action_button_icon(
                        ui,
                        "cl_sync_eng",
                        !state.is_syncing_engines && !state.is_checking_engines,
                        ButtonVariant::Primary,
                        IconKind::Download,
                        &format!("누락 엔진 {missing_count}개 받기"),
                    )
                    .clicked()
                    {
                        actions.push(ChangelogAction::SyncMissingEngines);
                    }
                }
                if action_button_icon(
                    ui,
                    "cl_chk_eng",
                    !state.is_checking_engines && !state.is_syncing_engines,
                    ButtonVariant::Secondary,
                    IconKind::Refresh,
                    "엔진 확인",
                )
                .clicked()
                {
                    actions.push(ChangelogAction::CheckRemoteEngines);
                }
            });
        });

        ui.add_space(6.0);
        if state.is_checking_engines {
            status_dot_label(ui, "원격 엔진 목록 확인 중...", ACCENT, TEXT_SECONDARY);
        } else if state.is_syncing_engines {
            status_dot_label(ui, "엔진 다운로드 중...", ACCENT, TEXT_PRIMARY);
        } else if missing_count > 0 {
            status_dot_label(
                ui,
                &format!(
                    "로컬 {}개 · 신규 다운로드 가능 {}개",
                    state.local_engines.len(),
                    missing_count
                ),
                ACCENT,
                TEXT_PRIMARY,
            );
        } else {
            status_dot_label(
                ui,
                &format!(
                    "로컬 엔진 {}개 (원격 조회 {}개)",
                    state.local_engines.len(),
                    state.remote_engines.len()
                ),
                SUCCESS,
                TEXT_SECONDARY,
            );
        }

        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new("원본 DeDRM 프로젝트:")
                    .size(11.5)
                    .color(TEXT_MUTED),
            );
            ui.hyperlink_to(
                RichText::new(DEDRM_SOURCE_URL).size(11.5).color(ACCENT_LIGHT),
                DEDRM_SOURCE_URL,
            );
        });

        if let Some(err) = state.engines_error {
            ui.add_space(6.0);
            ui.label(RichText::new(err).size(11.5).color(ERROR));
        }
    });

    ui.add_space(12.0);

    // 3. Release notes / embedded CHANGELOG
    if !state.releases.is_empty() {
        for rel in state.releases {
            section_surface(ui, "", |ui| {
                ui.horizontal(|ui| {
                    let title = if rel.name.is_empty() {
                        rel.tag_name.clone()
                    } else {
                        rel.name.clone()
                    };
                    Frame::new()
                        .fill(BG_RAISED)
                        .stroke(Stroke::new(1.0_f32, HAIRLINE_SOLID))
                        .corner_radius(CornerRadius::same(RADIUS_PILL))
                        .inner_margin(Margin::symmetric(7, 2))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(&rel.tag_name)
                                    .monospace()
                                    .size(11.5)
                                    .color(ACCENT),
                            );
                        });
                    ui.label(RichText::new(title).font(font_medium(14.0)).color(TEXT_PRIMARY));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if !rel.published_at.is_empty() {
                            ui.label(
                                RichText::new(&rel.published_at)
                                    .size(11.5)
                                    .color(TEXT_MUTED),
                            );
                        }
                    });
                });
                ui.add_space(8.0);
                let body = if rel.body.trim().is_empty() {
                    "릴리즈 노트가 없습니다."
                } else {
                    rel.body.trim()
                };
                render_markdown_changelog(ui, body);
                if !rel.html_url.is_empty() {
                    ui.add_space(6.0);
                    ui.hyperlink_to("GitHub에서 보기", &rel.html_url);
                }
            });
            ui.add_space(10.0);
        }
    } else {
        section_surface(ui, "변경 이력", |ui| {
            render_markdown_changelog(ui, EMBEDDED_CHANGELOG);
        });
    }

    actions
}
