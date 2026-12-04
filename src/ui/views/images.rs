use crate::ui::theme::{
    action_button, action_button_icon, font_medium, icon_button, progress_track, section_surface,
    status_dot_label, truncate_text_to_width, ButtonVariant, IconKind, ACCENT, ACCENT_SOFT,
    BG_CARD, BG_INPUT, HAIRLINE_SOLID, RADIUS_CARD, RADIUS_CONTROL, RADIUS_PILL, SUCCESS,
    TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};
use egui::{
    CornerRadius, Frame, Key, Margin, Modifiers, RichText, ScrollArea, Sense, Stroke, Ui, Vec2,
};
use std::path::PathBuf;

pub struct ImagesViewState<'a> {
    pub file_queue: &'a mut Vec<PathBuf>,
    pub selected_idx: &'a mut Option<usize>,
    pub is_extracting: bool,
    pub progress: f32,
    pub is_dragging_file: bool,
}

pub enum ImagesAction {
    AddFilesDialog,
    PasteClipboardFiles,
    StartExtraction,
    CancelExtraction,
    OpenImagesFolder,
}

pub fn render_images_view(ui: &mut Ui, state: ImagesViewState<'_>) -> Vec<ImagesAction> {
    let mut actions = Vec::new();

    if !state.is_extracting && !ui.ctx().wants_keyboard_input() {
        let paste_pressed = ui.ctx().input(|i| {
            i.events.iter().any(|e| matches!(e, egui::Event::Paste(_)))
                || (i.modifiers.matches_logically(Modifiers::COMMAND) && i.key_pressed(Key::V))
        });
        if paste_pressed {
            actions.push(ImagesAction::PasteClipboardFiles);
        }

        let delete_pressed = ui.ctx().input(|i| i.key_pressed(Key::Delete));
        if delete_pressed {
            if let Some(idx) = *state.selected_idx {
                if idx < state.file_queue.len() {
                    state.file_queue.remove(idx);
                    if state.file_queue.is_empty() {
                        *state.selected_idx = None;
                    } else if idx >= state.file_queue.len() {
                        *state.selected_idx = Some(state.file_queue.len() - 1);
                    }
                }
            }
        }
    }

    ui.horizontal(|ui| {
        ui.label(
            RichText::new("이미지 추출")
                .font(font_medium(20.0))
                .color(TEXT_PRIMARY),
        );
        ui.add_space(10.0);
        if state.is_extracting {
            status_dot_label(ui, "이미지 추출 중...", ACCENT, TEXT_PRIMARY);
        } else if !state.file_queue.is_empty() {
            status_dot_label(
                ui,
                &format!("대기 목록 {}개", state.file_queue.len()),
                SUCCESS,
                TEXT_SECONDARY,
            );
        }
    });
    ui.add_space(12.0);

    // Dropzone & instructions card: allocate bounded left width so text wraps cleanly and NEVER collides with right buttons
    let drop_fill = if state.is_dragging_file {
        ACCENT_SOFT
    } else {
        BG_CARD
    };
    let drop_stroke = if state.is_dragging_file {
        Stroke::new(1.5_f32, ACCENT)
    } else {
        Stroke::new(1.0_f32, HAIRLINE_SOLID)
    };
    Frame::new()
        .fill(drop_fill)
        .stroke(drop_stroke)
        .corner_radius(CornerRadius::same(RADIUS_CARD))
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let total_w = ui.available_width();
            let btns_w = 224.0_f32;
            let gap = 12.0_f32;
            let text_w = (total_w - btns_w - gap).max(160.0);

            ui.horizontal(|ui| {
                ui.allocate_ui_with_layout(
                    Vec2::new(text_w, 0.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_width(text_w);
                        ui.label(
                            RichText::new("PDF 또는 DOCX 파일에서 내장 이미지를 일괄 추출합니다")
                                .font(font_medium(13.5))
                                .color(TEXT_PRIMARY),
                        );
                        ui.add_space(3.0);
                        ui.add(
                            egui::Label::new(
                                RichText::new(
                                    "여기로 파일을 드래그 앤 드롭하거나, Ctrl+V 붙여넣기 또는 [파일 추가] 버튼을 사용하세요.",
                                )
                                .size(12.0)
                                .color(TEXT_SECONDARY),
                            )
                            .wrap(),
                        );
                    },
                );

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if action_button_icon(
                        ui,
                        "img_open_dir",
                        true,
                        ButtonVariant::Secondary,
                        IconKind::Folder,
                        "images 폴더",
                    )
                    .clicked()
                    {
                        actions.push(ImagesAction::OpenImagesFolder);
                    }
                    if action_button_icon(
                        ui,
                        "img_add",
                        !state.is_extracting,
                        ButtonVariant::Secondary,
                        IconKind::Plus,
                        "파일 추가",
                    )
                    .clicked()
                    {
                        actions.push(ImagesAction::AddFilesDialog);
                    }
                });
            });
        });

    ui.add_space(10.0);

    // Reserve exact height for bottom action + progress bar card so it never gets clipped at bottom
    let bottom_card_reserve = 124.0_f32;
    let list_scroll_h = (ui.available_height() - bottom_card_reserve - 66.0).clamp(110.0, 380.0);

    section_surface(ui, "작업 대기 목록 (Delete 키로 선택 항목 삭제)", |ui| {
        Frame::new()
            .fill(BG_INPUT)
            .stroke(Stroke::new(1.0_f32, HAIRLINE_SOLID))
            .corner_radius(CornerRadius::same(RADIUS_CONTROL))
            .inner_margin(Margin::same(8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ScrollArea::vertical()
                    .id_salt("img_queue_scroll")
                    .max_height(list_scroll_h)
                    .min_scrolled_height(list_scroll_h)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if state.file_queue.is_empty() {
                            ui.add_space((list_scroll_h * 0.36).max(20.0));
                            ui.vertical_centered(|ui| {
                                ui.label(
                                    RichText::new("대기 중인 PDF / DOCX 파일이 없습니다")
                                        .size(12.5)
                                        .color(TEXT_MUTED),
                                );
                            });
                        } else {
                            let mut remove_idx = None;
                            for (idx, path) in state.file_queue.iter().enumerate() {
                                let is_sel = *state.selected_idx == Some(idx);
                                let row_bg = if is_sel { ACCENT_SOFT } else { BG_CARD };
                                let row_border = if is_sel { ACCENT } else { HAIRLINE_SOLID };
                                let resp = Frame::new()
                                    .fill(row_bg)
                                    .stroke(Stroke::new(1.0_f32, row_border))
                                    .corner_radius(CornerRadius::same(RADIUS_PILL))
                                    .inner_margin(Margin::symmetric(10, 6))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        let row_avail = ui.available_width();
                                        let name = path
                                            .file_name()
                                            .and_then(|s| s.to_str())
                                            .unwrap_or("file");
                                        let full_path_str = path.to_string_lossy();
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(name)
                                                    .font(font_medium(12.5))
                                                    .color(TEXT_PRIMARY),
                                            );
                                            ui.add_space(8.0);
                                            let path_max_w = (row_avail - 210.0).max(80.0);
                                            let path_disp = truncate_text_to_width(
                                                ui.painter(),
                                                &full_path_str,
                                                egui::FontId::proportional(11.5),
                                                path_max_w,
                                            );
                                            ui.label(
                                                RichText::new(path_disp)
                                                    .size(11.5)
                                                    .color(TEXT_MUTED),
                                            )
                                            .on_hover_text(full_path_str.as_ref());

                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    if icon_button(
                                                        ui,
                                                        &format!("img_rm_{idx}"),
                                                        !state.is_extracting,
                                                        IconKind::Trash,
                                                        Vec2::splat(24.0),
                                                        "목록에서 제거",
                                                    )
                                                    .clicked()
                                                    {
                                                        remove_idx = Some(idx);
                                                    }
                                                },
                                            );
                                        });
                                    })
                                    .response;

                                if resp.interact(Sense::click()).clicked() {
                                    *state.selected_idx = Some(idx);
                                }
                                ui.add_space(4.0);
                            }
                            if let Some(rm) = remove_idx {
                                state.file_queue.remove(rm);
                                *state.selected_idx = None;
                            }
                        }
                    });
            });
    });

    ui.add_space(10.0);

    // Bottom action & progress bar card (always cleanly visible)
    section_surface(ui, "", |ui| {
        ui.horizontal(|ui| {
            if action_button(
                ui,
                "img_clear",
                !state.is_extracting && !state.file_queue.is_empty(),
                ButtonVariant::Ghost,
                "목록 비우기",
            )
            .clicked()
            {
                state.file_queue.clear();
                *state.selected_idx = None;
            }

            if action_button(
                ui,
                "img_paste",
                !state.is_extracting,
                ButtonVariant::Secondary,
                "클립보드 붙여넣기 (Ctrl+V)",
            )
            .clicked()
            {
                actions.push(ImagesAction::PasteClipboardFiles);
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if state.is_extracting {
                    if action_button(
                        ui,
                        "img_cancel",
                        true,
                        ButtonVariant::Danger,
                        "추출 중단",
                    )
                    .clicked()
                    {
                        actions.push(ImagesAction::CancelExtraction);
                    }
                } else if action_button_icon(
                    ui,
                    "img_start",
                    !state.file_queue.is_empty(),
                    ButtonVariant::Primary,
                    IconKind::Image,
                    "이미지 추출 시작",
                )
                .clicked()
                {
                    actions.push(ImagesAction::StartExtraction);
                }
            });
        });

        ui.add_space(8.0);
        progress_track(
            ui,
            "img_extract_prog",
            state.progress,
            if state.is_extracting {
                "이미지 추출 진행률"
            } else if state.progress >= 0.999 {
                "추출 완료"
            } else {
                "대기 중"
            },
            &format!("{:.0}%", state.progress * 100.0),
        );
    });

    actions
}
