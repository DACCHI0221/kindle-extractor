use crate::config::dedrm_dir;
use crate::kindle::detect::is_ms_store_kindle_path;
use crate::models::{AppConfig, ModelItem, DEDRM_SOURCE_URL};
use crate::ui::theme::{
    action_button, action_button_icon, begin_equal_height_row, end_equal_height_row,
    equal_height_card, font_medium, icon_button, lerp_color, metric_tile, paint_svg_in_rect,
    section_surface, segmented_control, singleline_input, singleline_input_password,
    status_dot_label, toggle_switch, truncate_text_to_width, ButtonVariant, IconKind, ACCENT,
    ACCENT_LIGHT, ACCENT_SOFT, BG_CARD, BG_DISABLED, BG_HOVER, BG_INPUT, BG_RAISED, BORDER_STRONG,
    CONTROL_HEIGHT, ERROR, HAIRLINE_SOLID, RADIUS_CONTROL, RADIUS_PILL, SUCCESS, TEXT_DISABLED,
    TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY, WARNING,
};
use egui::{
    Align2, CornerRadius, CursorIcon, Frame, Id, Key, Margin, OpenUrl, Pos2, Rect, RichText,
    ScrollArea, Sense, Stroke, StrokeKind, Ui, Vec2,
};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsSubTab {
    GeneralAndAi,
    Calibre,
}

pub struct SettingsViewState<'a> {
    pub config: &'a mut AppConfig,
    pub sub_tab: &'a mut SettingsSubTab,
    pub new_api_key_input: &'a mut String,
    pub show_api_keys: &'a mut bool,
    pub dragging_model_idx: &'a mut Option<usize>,
    pub new_model_input: &'a mut String,
    pub is_verifying_keys: bool,
    pub is_syncing_models: bool,
    pub is_syncing_engines: bool,
    pub models_sync_status: &'a Option<Result<String, String>>,
    pub calibre_detected_path: &'a Option<(PathBuf, &'static str)>,
    pub supported_versions: &'a [String],
    pub busy_extracting: bool,
}

pub enum SettingsAction {
    ConfigChanged,
    BrowseKindleFolder,
    AutoDetectKindleFolder,
    OpenDedrmFolder,
    SyncRemoteEngines,
    VerifyApiKeys,
    SyncRemoteModels,
    RedetectCalibre,
}

fn mask_api_key(key: &str) -> String {
    let chars: Vec<char> = key.chars().collect();
    if chars.len() <= 10 {
        return "•".repeat(chars.len());
    }
    let head: String = chars[..6].iter().collect();
    let tail: String = chars[chars.len() - 4..].iter().collect();
    format!("{head}••••••{tail}")
}

fn append_api_keys(cfg: &mut AppConfig, raw: &str) -> bool {
    let mut added = false;
    for part in raw.split(|c: char| c == '\n' || c == '\r' || c == ',') {
        let trimmed = part.trim();
        if !trimmed.is_empty() && !cfg.api_keys.iter().any(|k| k == trimmed) {
            cfg.api_keys.push(trimmed.to_string());
            added = true;
        }
    }
    added
}

pub fn render_settings_view(ui: &mut Ui, state: SettingsViewState<'_>) -> Vec<SettingsAction> {
    let mut actions = Vec::new();
    let mut changed = false;

    ui.horizontal(|ui| {
        ui.label(
            RichText::new("환경 설정")
                .font(font_medium(20.0))
                .color(TEXT_PRIMARY),
        );
        ui.add_space(16.0);
        ui.allocate_ui(Vec2::new(260.0, 32.0), |ui| {
            let cur_idx = match *state.sub_tab {
                SettingsSubTab::GeneralAndAi => 0,
                SettingsSubTab::Calibre => 1,
            };
            if let Some(next_idx) = segmented_control(
                ui,
                "set_subtabs",
                true,
                cur_idx,
                &["추출 · AI 설정", "Calibre 변환 설정"],
            ) {
                *state.sub_tab = if next_idx == 0 {
                    SettingsSubTab::GeneralAndAi
                } else {
                    SettingsSubTab::Calibre
                };
            }
        });
    });
    ui.add_space(12.0);

    match *state.sub_tab {
        SettingsSubTab::GeneralAndAi => {
            render_general_ai_tab(ui, state, &mut actions, &mut changed);
        }
        SettingsSubTab::Calibre => {
            render_calibre_tab(ui, state, &mut actions, &mut changed);
        }
    }

    if changed {
        actions.push(SettingsAction::ConfigChanged);
    }
    actions
}

fn render_general_ai_tab(
    ui: &mut Ui,
    state: SettingsViewState<'_>,
    actions: &mut Vec<SettingsAction>,
    changed: &mut bool,
) {
    let locked = state.busy_extracting;

    // 1. Kindle Content Folder + Output options
    section_surface(ui, "Kindle Content 폴더 & 출력 옵션", |ui| {
        ui.horizontal(|ui| {
            let input_w = (ui.available_width() - 190.0).max(180.0);
            let mut folder_disp = state.config.kindle_folder.clone();
            singleline_input(
                ui,
                false,
                &mut folder_disp,
                "Kindle Content 폴더를 지정하거나 자동 탐색하세요",
                input_w,
            );
            if action_button(
                ui,
                "set_detect_kindle",
                !locked,
                ButtonVariant::Secondary,
                "자동 탐색",
            )
            .clicked()
            {
                actions.push(SettingsAction::AutoDetectKindleFolder);
            }
            if action_button(
                ui,
                "set_browse_kindle",
                !locked,
                ButtonVariant::Primary,
                "폴더 설정",
            )
            .clicked()
            {
                actions.push(SettingsAction::BrowseKindleFolder);
            }
        });
        ui.add_space(6.0);
        if state.config.kindle_folder.trim().is_empty() {
            status_dot_label(
                ui,
                "폴더가 지정되지 않았습니다 (MS Store Kindle 자동 탐색 권장)",
                WARNING,
                TEXT_SECONDARY,
            );
        } else if is_ms_store_kindle_path(&state.config.kindle_folder) {
            status_dot_label(
                ui,
                "Microsoft Store Kindle 환경 감지됨",
                SUCCESS,
                TEXT_SECONDARY,
            );
        } else {
            status_dot_label(
                ui,
                "일반 폴더 환경입니다 (MS Store Kindle 전용 엔진 기준)",
                WARNING,
                TEXT_SECONDARY,
            );
        }

        ui.add_space(10.0);
        if ui.available_width() >= 720.0 {
            ui.horizontal(|ui| {
                if toggle_switch(
                    ui,
                    "set_keep_target",
                    !locked,
                    &mut state.config.keep_existing_target_files,
                    "기존 파일 유지 (추출 시 미선택 도서 삭제 안 함)",
                ) {
                    *changed = true;
                }
                ui.add_space(18.0);
                if toggle_switch(
                    ui,
                    "set_rename_title",
                    !locked,
                    &mut state.config.rename_output_to_title,
                    "변환 파일명을 번역 제목으로 저장",
                ) {
                    *changed = true;
                }
            });
        } else {
            if toggle_switch(
                ui,
                "set_keep_target",
                !locked,
                &mut state.config.keep_existing_target_files,
                "기존 파일 유지 (추출 시 미선택 도서 삭제 안 함)",
            ) {
                *changed = true;
            }
            ui.add_space(6.0);
            if toggle_switch(
                ui,
                "set_rename_title",
                !locked,
                &mut state.config.rename_output_to_title,
                "변환 파일명을 번역 제목으로 저장",
            ) {
                *changed = true;
            }
        }
    });

    ui.add_space(12.0);

    // 2. DeDRM Engine folder & remote sync (header row holds buttons, body holds path + link)
    section_surface(ui, "", |ui| {
        ui.horizontal(|ui| {
            ui.set_height(CONTROL_HEIGHT);
            ui.label(
                RichText::new("DeDRM 추출 엔진")
                    .font(font_medium(13.5))
                    .color(TEXT_PRIMARY),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if action_button_icon(
                    ui,
                    "set_open_dedrm",
                    true,
                    ButtonVariant::Secondary,
                    IconKind::Folder,
                    "엔진 폴더 열기",
                )
                .clicked()
                {
                    actions.push(SettingsAction::OpenDedrmFolder);
                }
                if action_button_icon(
                    ui,
                    "set_sync_engines",
                    !state.is_syncing_engines && !locked,
                    ButtonVariant::Secondary,
                    IconKind::Download,
                    if state.is_syncing_engines {
                        "동기화 중..."
                    } else {
                        "GitHub 엔진 동기화"
                    },
                )
                .clicked()
                {
                    actions.push(SettingsAction::SyncRemoteEngines);
                }
            });
        });

        ui.add_space(6.0);
        let eng_count = state.supported_versions.len();
        let dir_str = dedrm_dir().to_string_lossy().to_string();
        let line_text = format!("로컬 엔진 {eng_count}개 감지됨 · 경로: {dir_str}");
        let disp = truncate_text_to_width(
            ui.painter(),
            &line_text,
            egui::FontId::proportional(12.0),
            (ui.available_width() - 8.0).max(160.0),
        );
        ui.label(RichText::new(disp).size(12.0).color(TEXT_SECONDARY))
            .on_hover_text(&dir_str);

        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new("추출 엔진(.exe) 출처:")
                    .size(11.5)
                    .color(TEXT_MUTED),
            );
            ui.hyperlink_to(
                RichText::new(DEDRM_SOURCE_URL).size(11.5).color(ACCENT_LIGHT),
                DEDRM_SOURCE_URL,
            );
        });
    });

    ui.add_space(12.0);

    // 3. API Keys + Translation Options row (exact epub-translator style)
    let total_w = ui.available_width();
    if total_w >= 680.0 {
        let (eq_prev_h, mut eq_max_h) = begin_equal_height_row(ui, "set_top_row_eq");
        let gap = 12.0_f32;
        let top_left_w = ((total_w - gap) * 0.56).floor().max(260.0);
        let top_right_w = (total_w - gap - top_left_w).max(220.0);

        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.allocate_ui_with_layout(
                Vec2::new(top_left_w, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(top_left_w);
                    equal_height_card(ui, eq_prev_h, &mut eq_max_h, |ui| {
                        render_api_keys_card_body(ui, state.config, state.new_api_key_input, state.show_api_keys, state.is_verifying_keys, locked, actions, changed);
                    });
                },
            );
            ui.add_space(gap);
            ui.allocate_ui_with_layout(
                Vec2::new(top_right_w, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(top_right_w);
                    equal_height_card(ui, eq_prev_h, &mut eq_max_h, |ui| {
                        render_batch_options_card_body(ui, state.config, locked, changed);
                    });
                },
            );
        });
        end_equal_height_row(ui, "set_top_row_eq", eq_prev_h, eq_max_h);
    } else {
        section_surface(ui, "", |ui| {
            render_api_keys_card_body(
                ui,
                state.config,
                state.new_api_key_input,
                state.show_api_keys,
                state.is_verifying_keys,
                locked,
                actions,
                changed,
            );
        });
        ui.add_space(12.0);
        section_surface(ui, "", |ui| {
            render_batch_options_card_body(ui, state.config, locked, changed);
        });
    }

    ui.add_space(12.0);

    // 4. Full-width AI Model Priority card (exact epub-translator drag-to-reorder block style, without detail settings)
    section_surface(ui, "", |ui| {
        ui.horizontal(|ui| {
            ui.set_height(CONTROL_HEIGHT);
            ui.label(
                RichText::new("AI 모델 우선순위")
                    .font(font_medium(13.5))
                    .color(TEXT_PRIMARY),
            );
            ui.add_space(6.0);
            if ui.available_width() >= 480.0 {
                ui.label(
                    RichText::new("드래그로 호출 순서 변경 · 스위치로 활성/비활성")
                        .size(11.5)
                        .color(TEXT_MUTED),
                );
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let sync_label = if state.is_syncing_models {
                    "동기화 중..."
                } else {
                    "GitHub 동기화"
                };
                if action_button_icon(
                    ui,
                    "set_sync_models",
                    !locked && !state.is_syncing_models,
                    ButtonVariant::Secondary,
                    IconKind::Refresh,
                    sync_label,
                )
                .on_hover_text("GitHub(models.json)에서 최신 모델 목록을 가져옵니다")
                .clicked()
                {
                    actions.push(SettingsAction::SyncRemoteModels);
                }

                ui.add_space(6.0);
                let active_cnt = state
                    .config
                    .model_items
                    .iter()
                    .filter(|m| m.enabled)
                    .count();
                if state.is_syncing_models {
                    status_dot_label(ui, "가져오는 중", ACCENT, TEXT_SECONDARY);
                } else if state.config.models_custom_override {
                    status_dot_label(
                        ui,
                        &format!("사용자 설정 ({active_cnt}개 활성)"),
                        WARNING,
                        TEXT_SECONDARY,
                    );
                } else if let Some(Ok(msg)) = state.models_sync_status {
                    status_dot_label(ui, msg, SUCCESS, TEXT_SECONDARY);
                } else if let Some(Err(_)) = state.models_sync_status {
                    status_dot_label(
                        ui,
                        &format!("기본 목록 ({active_cnt}개 활성)"),
                        TEXT_MUTED,
                        TEXT_MUTED,
                    );
                } else {
                    status_dot_label(
                        ui,
                        &format!("{active_cnt}개 활성"),
                        SUCCESS,
                        TEXT_SECONDARY,
                    );
                }
            });
        });
        ui.add_space(10.0);

        render_model_blocks(
            ui,
            state.config,
            state.dragging_model_idx,
            state.new_model_input,
            locked,
            changed,
        );
    });
}

fn render_api_keys_card_body(
    ui: &mut Ui,
    cfg: &mut AppConfig,
    new_api_key_input: &mut String,
    show_api_keys: &mut bool,
    is_verifying_keys: bool,
    locked: bool,
    actions: &mut Vec<SettingsAction>,
    changed: &mut bool,
) {
    let keys_editable = !locked && !is_verifying_keys;

    ui.horizontal(|ui| {
        ui.set_height(CONTROL_HEIGHT);
        ui.label(
            RichText::new("API 키")
                .font(font_medium(13.5))
                .color(TEXT_PRIMARY),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if action_button_icon(
                ui,
                "set_open_aistudio",
                true,
                ButtonVariant::Secondary,
                IconKind::ExternalLink,
                "AI Studio",
            )
            .on_hover_text("Google AI Studio API 키 발급 페이지 열기")
            .clicked()
            {
                ui.ctx()
                    .open_url(OpenUrl::new_tab("https://aistudio.google.com/api-keys"));
            }
            let (eye_icon, eye_tip) = if *show_api_keys {
                (IconKind::EyeOff, "API 키 마스킹")
            } else {
                (IconKind::Eye, "API 키 보기")
            };
            if icon_button(
                ui,
                "set_toggle_key_mask",
                true,
                eye_icon,
                Vec2::new(CONTROL_HEIGHT, CONTROL_HEIGHT),
                eye_tip,
            )
            .clicked()
            {
                *show_api_keys = !*show_api_keys;
            }
        });
    });
    ui.add_space(8.0);

    let list_h = 84.0_f32;
    Frame::new()
        .fill(BG_INPUT)
        .stroke(Stroke::new(1.0_f32, HAIRLINE_SOLID))
        .corner_radius(CornerRadius::same(RADIUS_CONTROL))
        .inner_margin(Margin::same(8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ScrollArea::vertical()
                .id_salt("set_api_keys_list")
                .max_height(list_h)
                .min_scrolled_height(list_h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if cfg.api_keys.is_empty() {
                        ui.add_space(30.0);
                        ui.vertical_centered(|ui| {
                            ui.label(
                                RichText::new("등록된 API 키가 없습니다")
                                    .size(12.0)
                                    .color(TEXT_MUTED),
                            );
                        });
                    } else {
                        let mut remove_idx: Option<usize> = None;
                        let count = cfg.api_keys.len();
                        for idx in 0..count {
                            let key = &cfg.api_keys[idx];
                            let verified_opt = cfg.verified_keys.get(key).copied();
                            let display_key = if *show_api_keys {
                                key.clone()
                            } else {
                                mask_api_key(key)
                            };
                            if idx > 0 {
                                ui.add_space(4.0);
                            }
                            ui.horizontal(|ui| {
                                let dot_color = match verified_opt {
                                    Some(true) => SUCCESS,
                                    Some(false) => ERROR,
                                    None => TEXT_MUTED,
                                };
                                let (d_rect, _) =
                                    ui.allocate_exact_size(Vec2::new(8.0, 18.0), Sense::hover());
                                ui.painter()
                                    .circle_filled(d_rect.center(), 3.0, dot_color);
                                ui.label(
                                    RichText::new(format!("#{}", idx + 1))
                                        .size(11.0)
                                        .color(TEXT_MUTED),
                                );
                                let key_max_w = (ui.available_width() - 42.0).max(60.0);
                                let key_disp = truncate_text_to_width(
                                    ui.painter(),
                                    &display_key,
                                    egui::FontId::proportional(11.5),
                                    key_max_w,
                                );
                                ui.label(
                                    RichText::new(key_disp)
                                        .size(11.5)
                                        .color(TEXT_PRIMARY),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let del_resp = ui.add(
                                            egui::Label::new(
                                                RichText::new("삭제")
                                                    .size(11.5)
                                                    .color(if keys_editable {
                                                        TEXT_SECONDARY
                                                    } else {
                                                        TEXT_MUTED
                                                    }),
                                            )
                                            .sense(if keys_editable {
                                                Sense::click()
                                            } else {
                                                Sense::hover()
                                            }),
                                        );
                                        if keys_editable && del_resp.hovered() {
                                            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                                        }
                                        if keys_editable && del_resp.clicked() {
                                            remove_idx = Some(idx);
                                        }
                                    },
                                );
                            });
                        }
                        if let Some(idx) = remove_idx {
                            let removed = cfg.api_keys.remove(idx);
                            cfg.verified_keys.remove(&removed);
                            *changed = true;
                        }
                    }
                });
        });

    ui.add_space(8.0);

    ui.horizontal(|ui| {
        let add_btn_w = 58.0_f32;
        let input_w = (ui.available_width() - add_btn_w - 8.0).max(120.0);
        let resp = singleline_input_password(
            ui,
            keys_editable,
            new_api_key_input,
            "Gemini API 키 입력 (Enter로 추가)",
            input_w,
            !*show_api_keys,
        );
        let submit_enter = resp.lost_focus()
            && ui.input(|i| i.key_pressed(Key::Enter))
            && keys_editable;
        let clicked_add = action_button(
            ui,
            "set_add_api_key",
            keys_editable && !new_api_key_input.trim().is_empty(),
            ButtonVariant::Secondary,
            "추가",
        )
        .clicked();
        if (submit_enter || clicked_add) && append_api_keys(cfg, new_api_key_input) {
            new_api_key_input.clear();
            *changed = true;
        }
    });

    ui.add_space(10.0);

    ui.horizontal(|ui| {
        ui.set_height(CONTROL_HEIGHT);
        let btn_txt = if is_verifying_keys {
            "확인 중..."
        } else {
            "키 확인"
        };
        if action_button(
            ui,
            "set_verify",
            keys_editable && !cfg.api_keys.is_empty(),
            ButtonVariant::Primary,
            btn_txt,
        )
        .clicked()
        {
            actions.push(SettingsAction::VerifyApiKeys);
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let total = cfg.api_keys.len();
            let verified_cnt = cfg
                .api_keys
                .iter()
                .filter(|k| *cfg.verified_keys.get(*k).unwrap_or(&false))
                .count();
            if total == 0 {
                status_dot_label(ui, "키 없음", WARNING, TEXT_MUTED);
            } else if verified_cnt == total {
                status_dot_label(
                    ui,
                    &format!("{verified_cnt}/{total} 확인됨"),
                    SUCCESS,
                    TEXT_SECONDARY,
                );
            } else {
                status_dot_label(
                    ui,
                    &format!("{verified_cnt}/{total} 확인됨"),
                    ERROR,
                    TEXT_SECONDARY,
                );
            }
        });
    });
}

fn render_batch_options_card_body(
    ui: &mut Ui,
    cfg: &mut AppConfig,
    locked: bool,
    changed: &mut bool,
) {
    ui.horizontal(|ui| {
        ui.set_height(CONTROL_HEIGHT);
        ui.label(
            RichText::new("제목 번역 옵션")
                .font(font_medium(13.5))
                .color(TEXT_PRIMARY),
        );
    });
    ui.add_space(8.0);

    metric_tile(ui, "배치 크기", "한 번의 요청으로 번역할 도서 수", |ui| {
        let mut bs = cfg.batch_size;
        if ui
            .add_enabled(
                !locked,
                egui::DragValue::new(&mut bs).range(5..=40).suffix("권"),
            )
            .changed()
        {
            cfg.batch_size = bs.clamp(5, 40);
            *changed = true;
        }
    });
    ui.add_space(10.0);

    if toggle_switch(
        ui,
        "set_auto_trans",
        !locked,
        &mut cfg.auto_translate,
        "도서 스캔 후 배치 자동 제목 번역 실행",
    ) {
        *changed = true;
    }
    ui.add_space(10.0);

    Frame::new()
        .fill(BG_INPUT)
        .stroke(Stroke::new(1.0_f32, HAIRLINE_SOLID))
        .corner_radius(CornerRadius::same(RADIUS_CONTROL))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new("• 여러 권의 원제를 JSON 묶음으로 전송해 API 호출 횟수를 줄입니다.")
                    .size(11.5)
                    .color(TEXT_SECONDARY),
            );
            ui.add_space(3.0);
            ui.label(
                RichText::new("• 429 한도 초과 시 등록된 다음 키와 다음 모델로 자동 로테이션됩니다.")
                    .size(11.5)
                    .color(TEXT_SECONDARY),
            );
        });
}

fn render_model_blocks(
    ui: &mut Ui,
    cfg: &mut AppConfig,
    dragging_idx: &mut Option<usize>,
    custom_input: &mut String,
    locked: bool,
    changed: &mut bool,
) {
    let mut rank = 0usize;
    let priority_ranks: Vec<Option<usize>> = cfg
        .model_items
        .iter()
        .map(|p| {
            if p.enabled {
                rank += 1;
                Some(rank)
            } else {
                None
            }
        })
        .collect();

    let count = cfg.model_items.len();
    let mut block_rects: Vec<(usize, Rect)> = Vec::with_capacity(count);
    let mut toggle_flip_idx: Option<usize> = None;
    let mut remove_idx: Option<usize> = None;
    let mut started_drag_idx: Option<usize> = None;
    let mut stopped_drag = false;

    for idx in 0..count {
        let p = &cfg.model_items[idx];
        let is_dragging = *dragging_idx == Some(idx);

        let w = ui.available_width();
        let (card_rect, _) = ui.allocate_exact_size(Vec2::new(w, 46.0), Sense::hover());
        block_rects.push((idx, card_rect));

        let switch_w = 34.0_f32;
        let del_w = if p.is_custom && count > 1 { 22.0_f32 } else { 0.0_f32 };
        let right_pad = 12.0_f32;
        let controls_total_w =
            right_pad + switch_w + if del_w > 0.0 { del_w + 8.0 } else { 0.0 };

        let body_rect = Rect::from_min_max(
            card_rect.min,
            Pos2::new(card_rect.right() - controls_total_w - 4.0, card_rect.bottom()),
        );
        let body_resp = ui.interact(
            body_rect,
            Id::new(("mod_blk", idx, &p.id)),
            if locked {
                Sense::hover()
            } else {
                Sense::click_and_drag()
            },
        );
        if !locked && body_resp.drag_started() {
            started_drag_idx = Some(idx);
        }
        if body_resp.drag_stopped() {
            stopped_drag = true;
        }
        if !locked {
            if is_dragging || body_resp.dragged() {
                ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
            } else if body_resp.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::Grab);
            }
        }

        let switch_center_x =
            card_rect.right() - right_pad - if del_w > 0.0 { del_w + 6.0 } else { 0.0 } - switch_w * 0.5;
        let switch_rect = Rect::from_center_size(
            Pos2::new(switch_center_x, card_rect.center().y),
            Vec2::new(34.0, 18.0),
        );
        let sw_resp = ui.interact(
            switch_rect,
            Id::new(("mod_blk_sw", idx, &p.id)),
            if locked { Sense::hover() } else { Sense::click() },
        );
        if !locked && sw_resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        if !locked && sw_resp.clicked() {
            toggle_flip_idx = Some(idx);
        }

        let mut del_hovered = false;
        if del_w > 0.0 {
            let del_rect = Rect::from_center_size(
                Pos2::new(card_rect.right() - right_pad - del_w * 0.5, card_rect.center().y),
                Vec2::splat(22.0),
            );
            let del_resp = ui.interact(
                del_rect,
                Id::new(("mod_blk_del", idx, &p.id)),
                if locked { Sense::hover() } else { Sense::click() },
            );
            del_hovered = del_resp.hovered();
            if !locked && del_hovered {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            if !locked && del_resp.on_hover_text("커스텀 모델 제거").clicked() {
                remove_idx = Some(idx);
            }
        }

        let fill = if is_dragging {
            ACCENT_SOFT
        } else if body_resp.hovered() {
            BG_HOVER
        } else if p.enabled {
            BG_INPUT
        } else {
            BG_DISABLED
        };
        let stroke_color = if is_dragging { ACCENT } else { HAIRLINE_SOLID };
        ui.painter().rect(
            card_rect,
            CornerRadius::same(RADIUS_CONTROL),
            fill,
            Stroke::new(1.0_f32, stroke_color),
            StrokeKind::Inside,
        );

        let grip_rect = Rect::from_center_size(
            Pos2::new(card_rect.left() + 14.0, card_rect.center().y),
            Vec2::new(14.0, 14.0),
        );
        paint_svg_in_rect(
            ui,
            grip_rect,
            IconKind::GripVertical,
            13.0,
            if is_dragging || body_resp.hovered() {
                TEXT_SECONDARY
            } else {
                TEXT_MUTED
            },
        );

        let rank_rect = Rect::from_center_size(
            Pos2::new(card_rect.left() + 34.0, card_rect.center().y),
            Vec2::new(20.0, 20.0),
        );
        let rank_bg = if p.enabled { ACCENT_SOFT } else { BG_CARD };
        let rank_bd = if p.enabled { ACCENT } else { HAIRLINE_SOLID };
        let rank_txt = priority_ranks[idx]
            .map(|r| r.to_string())
            .unwrap_or_else(|| "–".to_string());
        ui.painter().rect(
            rank_rect,
            CornerRadius::same(RADIUS_PILL),
            rank_bg,
            Stroke::new(1.0_f32, rank_bd),
            StrokeKind::Inside,
        );
        ui.painter().text(
            rank_rect.center(),
            Align2::CENTER_CENTER,
            &rank_txt,
            font_medium(11.0),
            if p.enabled { ACCENT_LIGHT } else { TEXT_MUTED },
        );

        let text_left = card_rect.left() + 54.0;
        let title_color = if p.enabled { TEXT_PRIMARY } else { TEXT_MUTED };
        let title_galley =
            ui.painter()
                .layout_no_wrap(p.label.clone(), font_medium(12.5), title_color);
        ui.painter().galley(
            Pos2::new(text_left, card_rect.top() + 7.0),
            title_galley.clone(),
            title_color,
        );

        let tag_label = if p.id.to_ascii_lowercase().contains("lite") {
            Some(("Lite", ACCENT_LIGHT))
        } else if p.is_custom {
            Some(("사용자", TEXT_SECONDARY))
        } else {
            None
        };
        if let Some((tag_txt, tag_fg)) = tag_label {
            let tag_x = text_left + title_galley.size().x + 8.0;
            let tag_w = if tag_txt == "Lite" { 28.0 } else { 38.0 };
            if tag_x + tag_w < switch_rect.left() - 8.0 {
                let tag_rect = Rect::from_min_size(
                    Pos2::new(tag_x, card_rect.top() + 8.0),
                    Vec2::new(tag_w, 15.0),
                );
                ui.painter().rect(
                    tag_rect,
                    CornerRadius::same(4),
                    BG_CARD,
                    Stroke::new(1.0_f32, HAIRLINE_SOLID),
                    StrokeKind::Inside,
                );
                ui.painter().text(
                    tag_rect.center(),
                    Align2::CENTER_CENTER,
                    tag_txt,
                    egui::FontId::proportional(10.0),
                    tag_fg,
                );
            }
        }

        let max_id_w = (switch_rect.left() - 10.0 - text_left).max(40.0);
        let id_color = if p.enabled { TEXT_MUTED } else { TEXT_DISABLED };
        let id_trunc = truncate_text_to_width(
            ui.painter(),
            &p.id,
            egui::FontId::proportional(11.0),
            max_id_w,
        );
        ui.painter().text(
            Pos2::new(text_left, card_rect.top() + 26.0),
            Align2::LEFT_TOP,
            id_trunc,
            egui::FontId::proportional(11.0),
            id_color,
        );

        // Toggle switch visual
        let sw_t = ui
            .ctx()
            .animate_bool_with_time(Id::new(("mod_sw_anim", &p.id)), p.enabled, 0.14);
        let track_off = if locked { BG_DISABLED } else { BG_RAISED };
        let track_on = if locked { ACCENT_SOFT } else { ACCENT };
        let track_fill = lerp_color(track_off, track_on, sw_t);
        ui.painter().rect(
            switch_rect,
            CornerRadius::same(9),
            track_fill,
            Stroke::new(1.0_f32, if p.enabled { ACCENT } else { BORDER_STRONG }),
            StrokeKind::Inside,
        );
        let knob_x = switch_rect.left() + 9.0 + sw_t * (switch_rect.width() - 18.0);
        ui.painter().circle_filled(
            Pos2::new(knob_x, switch_rect.center().y),
            6.5,
            if locked { TEXT_DISABLED } else { TEXT_PRIMARY },
        );

        if del_w > 0.0 {
            let del_rect = Rect::from_center_size(
                Pos2::new(card_rect.right() - right_pad - del_w * 0.5, card_rect.center().y),
                Vec2::splat(22.0),
            );
            paint_svg_in_rect(
                ui,
                del_rect,
                IconKind::Close,
                12.0,
                if locked {
                    TEXT_DISABLED
                } else if del_hovered {
                    ERROR
                } else {
                    TEXT_MUTED
                },
            );
        }

        if idx + 1 < count {
            ui.add_space(6.0);
        }
    }

    if let Some(s_idx) = started_drag_idx {
        *dragging_idx = Some(s_idx);
    }

    if let Some(d_idx) = *dragging_idx {
        let primary_down = ui.input(|i| i.pointer.primary_down());
        if stopped_drag || !primary_down || locked {
            *dragging_idx = None;
        } else if let Some(pointer_pos) = ui.input(|i| i.pointer.interact_pos()) {
            let py = pointer_pos.y;
            let mut swap_target: Option<usize> = None;
            for &(cand_idx, rect) in &block_rects {
                if cand_idx < d_idx && py < rect.center().y {
                    swap_target = Some(cand_idx);
                    break;
                }
                if cand_idx > d_idx && py > rect.center().y {
                    swap_target = Some(cand_idx);
                }
            }
            if let Some(target_idx) = swap_target {
                if target_idx < cfg.model_items.len() && d_idx < cfg.model_items.len() {
                    cfg.model_items.swap(d_idx, target_idx);
                    *dragging_idx = Some(target_idx);
                    cfg.models_custom_override = true;
                    *changed = true;
                }
            }
        }
    }

    if let Some(idx) = toggle_flip_idx {
        if let Some(p) = cfg.model_items.get_mut(idx) {
            p.enabled = !p.enabled;
            cfg.models_custom_override = true;
            *changed = true;
        }
    }

    if let Some(idx) = remove_idx {
        if idx < cfg.model_items.len() && cfg.model_items.len() > 1 {
            cfg.model_items.remove(idx);
            cfg.models_custom_override = true;
            *changed = true;
        }
    }

    ui.add_space(8.0);
    ui.horizontal(|ui| {
        let add_w = 72.0_f32;
        let inp_w = (ui.available_width() - add_w - 8.0).max(140.0);
        let resp = singleline_input(
            ui,
            !locked,
            custom_input,
            "모델 ID 직접 추가 (예: gemini-3.5-flash-lite)",
            inp_w,
        );
        let submit_enter =
            resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) && !locked;
        let can_add = !locked && !custom_input.trim().is_empty();
        let clicked_add = action_button_icon(
            ui,
            "set_add_custom_model",
            can_add,
            ButtonVariant::Secondary,
            IconKind::Plus,
            "추가",
        )
        .clicked();
        if (submit_enter || clicked_add) && !custom_input.trim().is_empty() {
            let trimmed = custom_input.trim().to_string();
            if let Some(pos) = cfg.model_items.iter().position(|m| m.id == trimmed) {
                cfg.model_items[pos].enabled = true;
            } else {
                cfg.model_items.push(ModelItem::custom_default(&trimmed));
            }
            custom_input.clear();
            cfg.models_custom_override = true;
            *changed = true;
        }
    });
}

fn render_calibre_tab(
    ui: &mut Ui,
    state: SettingsViewState<'_>,
    actions: &mut Vec<SettingsAction>,
    changed: &mut bool,
) {
    let locked = state.busy_extracting;

    // 1. Calibre engine status & format selection (button in header row)
    section_surface(ui, "", |ui| {
        ui.horizontal(|ui| {
            ui.set_height(CONTROL_HEIGHT);
            ui.label(
                RichText::new("Calibre 엔진 & 기본 변환 포맷")
                    .font(font_medium(13.5))
                    .color(TEXT_PRIMARY),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if action_button_icon(
                    ui,
                    "cal_redetect",
                    true,
                    ButtonVariant::Secondary,
                    IconKind::Refresh,
                    "다시 탐색",
                )
                .clicked()
                {
                    actions.push(SettingsAction::RedetectCalibre);
                }
            });
        });

        ui.add_space(6.0);
        match state.calibre_detected_path {
            Some((path, src)) => {
                let raw = format!("감지됨 ({src}): {}", path.display());
                let disp = truncate_text_to_width(
                    ui.painter(),
                    &raw,
                    egui::FontId::proportional(12.0),
                    (ui.available_width() - 20.0).max(160.0),
                );
                status_dot_label(ui, &disp, SUCCESS, TEXT_SECONDARY);
            }
            None => {
                status_dot_label(
                    ui,
                    "Calibre(ebook-convert.exe)를 찾지 못했습니다",
                    WARNING,
                    TEXT_SECONDARY,
                );
            }
        }

        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("추출 후 자동 변환할 파일 형식:")
                    .size(12.5)
                    .color(TEXT_PRIMARY),
            );
            ui.add_space(8.0);
            let formats = ["변환X", "epub", "pdf", "docx", "kepub", "txt", "azw3", "mobi"];
            egui::ComboBox::from_id_salt("cal_format_combo")
                .selected_text(&state.config.calibre.format)
                .width(140.0)
                .show_ui(ui, |ui| {
                    for fmt in formats {
                        if ui
                            .selectable_value(
                                &mut state.config.calibre.format,
                                fmt.to_string(),
                                fmt,
                            )
                            .changed()
                        {
                            *changed = true;
                        }
                    }
                });
        });
    });

    ui.add_space(12.0);

    // 2. Structure & Text Style 2-column row
    let total_w = ui.available_width();
    if total_w >= 600.0 {
        let (eq_prev_h, mut eq_max_h) = begin_equal_height_row(ui, "cal_mid_row_eq");
        let gap = 12.0_f32;
        let left_w = ((total_w - gap) * 0.52).floor().max(240.0);
        let right_w = (total_w - gap - left_w).max(220.0);

        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.allocate_ui_with_layout(
                Vec2::new(left_w, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(left_w);
                    equal_height_card(ui, eq_prev_h, &mut eq_max_h, |ui| {
                        render_calibre_structure_card(ui, state.config, locked, changed);
                    });
                },
            );
            ui.add_space(gap);
            ui.allocate_ui_with_layout(
                Vec2::new(right_w, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(right_w);
                    equal_height_card(ui, eq_prev_h, &mut eq_max_h, |ui| {
                        render_calibre_style_card(ui, state.config, locked, changed);
                    });
                },
            );
        });
        end_equal_height_row(ui, "cal_mid_row_eq", eq_prev_h, eq_max_h);
    } else {
        section_surface(ui, "", |ui| {
            render_calibre_structure_card(ui, state.config, locked, changed);
        });
        ui.add_space(12.0);
        section_surface(ui, "", |ui| {
            render_calibre_style_card(ui, state.config, locked, changed);
        });
    }

    ui.add_space(12.0);

    // 3. Custom CSS
    section_surface(ui, "추가 CSS 적용", |ui| {
        ui.label(
            RichText::new("예: p { text-indent: 1em; text-align: justify; }")
                .size(11.5)
                .color(TEXT_MUTED),
        );
        ui.add_space(6.0);
        Frame::new()
            .fill(BG_INPUT)
            .stroke(Stroke::new(1.0_f32, HAIRLINE_SOLID))
            .corner_radius(CornerRadius::same(RADIUS_CONTROL))
            .inner_margin(Margin::same(8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let resp = ui.add_enabled(
                    !locked,
                    egui::TextEdit::multiline(&mut state.config.calibre.custom_css)
                        .desired_rows(4)
                        .desired_width(f32::INFINITY)
                        .frame(false)
                        .hint_text("여기에 사용자 정의 CSS 코드를 입력하세요"),
                );
                if resp.changed() {
                    *changed = true;
                }
            });
    });
}

fn render_calibre_structure_card(
    ui: &mut Ui,
    cfg: &mut AppConfig,
    locked: bool,
    changed: &mut bool,
) {
    ui.label(
        RichText::new("문단 및 텍스트 구조 설정")
            .font(font_medium(13.5))
            .color(TEXT_PRIMARY),
    );
    ui.add_space(10.0);
    if toggle_switch(
        ui,
        "cal_rm_spacing",
        !locked,
        &mut cfg.calibre.remove_spacing,
        "문단 여백 제거 (--remove-paragraph-spacing)",
    ) {
        *changed = true;
    }
    ui.add_space(6.0);
    if toggle_switch(
        ui,
        "cal_rm_margins",
        !locked,
        &mut cfg.calibre.remove_margins,
        "페이지 여백 제거 (상/하/좌/우 0)",
    ) {
        *changed = true;
    }
    ui.add_space(6.0);
    if toggle_switch(
        ui,
        "cal_horiz",
        !locked,
        &mut cfg.calibre.force_horizontal,
        "가로 쓰기로 강제 변환 (horizontal-tb)",
    ) {
        *changed = true;
    }
    ui.add_space(6.0);
    if toggle_switch(
        ui,
        "cal_rm_ruby",
        !locked,
        &mut cfg.calibre.remove_ruby,
        "루비(후리가나) 숨김 처리",
    ) {
        *changed = true;
    }
}

fn render_calibre_style_card(
    ui: &mut Ui,
    cfg: &mut AppConfig,
    locked: bool,
    changed: &mut bool,
) {
    ui.label(
        RichText::new("텍스트 스타일 설정 (기본값: 100%)")
            .font(font_medium(13.5))
            .color(TEXT_PRIMARY),
    );
    ui.add_space(10.0);

    egui::Grid::new("cal_style_grid")
        .num_columns(2)
        .spacing([16.0, 10.0])
        .show(ui, |ui| {
            ui.label(RichText::new("글자 크기:").color(TEXT_SECONDARY));
            let mut fs = cfg.calibre.font_size_pct;
            if ui
                .add_enabled(
                    !locked,
                    egui::DragValue::new(&mut fs).range(10..=500).suffix("%"),
                )
                .changed()
            {
                cfg.calibre.font_size_pct = fs;
                *changed = true;
            }
            ui.end_row();

            ui.label(RichText::new("줄 간격:").color(TEXT_SECONDARY));
            let mut ls = cfg.calibre.line_spacing_pct;
            if ui
                .add_enabled(
                    !locked,
                    egui::DragValue::new(&mut ls).range(10..=500).suffix("%"),
                )
                .changed()
            {
                cfg.calibre.line_spacing_pct = ls;
                *changed = true;
            }
            ui.end_row();

            ui.label(RichText::new("문단 간격:").color(TEXT_SECONDARY));
            let mut ps = cfg.calibre.paragraph_spacing_pct;
            if ui
                .add_enabled(
                    !locked,
                    egui::DragValue::new(&mut ps).range(0..=500).suffix("%"),
                )
                .changed()
            {
                cfg.calibre.paragraph_spacing_pct = ps;
                *changed = true;
            }
            ui.end_row();
        });
}
