use crate::models::BookEntry;
use crate::ui::theme::{
    action_button, action_button_icon, custom_checkbox, font_medium, section_surface,
    singleline_input, status_dot_label, truncate_text_to_width, ButtonVariant, IconKind, ACCENT,
    ACCENT_SOFT, BG_CARD, BG_HOVER, BG_INPUT, BG_RAISED, BORDER_STRONG, BTN_PRIMARY_FG,
    CONTROL_HEIGHT, HAIRLINE_SOLID, RADIUS_CARD, RADIUS_CONTROL, RADIUS_PILL, SUCCESS, TEXT_MUTED,
    TEXT_PRIMARY, TEXT_SECONDARY, WARNING,
};
use chrono::{DateTime, Local, TimeZone};
use egui::{
    Align2, CornerRadius, CursorIcon, Frame, Id, Margin, Pos2, Rect, RichText, ScrollArea, Sense,
    Stroke, StrokeKind, Ui, Vec2,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortColumn {
    Translated,
    Original,
    Mtime,
}

pub struct ExtractViewState<'a> {
    pub books: &'a mut Vec<BookEntry>,
    pub search_query: &'a mut String,
    pub sort_col: &'a mut SortColumn,
    pub sort_asc: &'a mut bool,
    pub has_kindle_folder: bool,
    pub is_scanning: bool,
    pub is_extracting: bool,
    pub is_converting: bool,
    pub auto_translate: bool,
    pub has_api_key: bool,
}

pub enum ExtractAction {
    ScanBooks,
    StartExtraction,
    CancelExtraction,
    ToggleAutoTranslate,
    OpenManualEdit(String),
    OpenAmazon(String),
    RetranslateBook(String),
    CopyOriginalTitle(String),
}

fn format_mtime(ts: i64) -> String {
    if ts <= 0 {
        return "-".to_string();
    }
    if let Some(dt) = Local.timestamp_opt(ts, 0).single() {
        let dt: DateTime<Local> = dt;
        return dt.format("%Y-%m-%d %H:%M").to_string();
    }
    "-".to_string()
}

pub fn render_extract_view(ui: &mut Ui, state: ExtractViewState<'_>) -> Vec<ExtractAction> {
    let mut actions = Vec::new();
    let busy = state.is_extracting || state.is_converting;

    ui.horizontal(|ui| {
        ui.label(
            RichText::new("킨들 추출")
                .font(font_medium(20.0))
                .color(TEXT_PRIMARY),
        );
        ui.add_space(10.0);
        if state.is_extracting {
            status_dot_label(ui, "DeDRM 추출 진행 중...", ACCENT, TEXT_PRIMARY);
        } else if state.is_converting {
            status_dot_label(ui, "Calibre 백그라운드 변환 중...", ACCENT, TEXT_PRIMARY);
        } else if state.is_scanning {
            status_dot_label(ui, "도서 목록 스캔 중...", ACCENT, TEXT_SECONDARY);
        } else {
            let total = state.books.len();
            let trans_done = state.books.iter().filter(|b| b.is_translated).count();
            if total > 0 {
                status_dot_label(
                    ui,
                    &format!("총 {total}권 · 제목 번역 {trans_done}/{total}"),
                    SUCCESS,
                    TEXT_SECONDARY,
                );
            }
        }
    });
    ui.add_space(12.0);

    // Top control bar card
    section_surface(ui, "", |ui| {
        ui.horizontal(|ui| {
            let can_scan = state.has_kindle_folder && !busy && !state.is_scanning;
            if action_button_icon(
                ui,
                "ext_scan",
                can_scan,
                ButtonVariant::Secondary,
                IconKind::Refresh,
                "도서 목록 스캔",
            )
            .clicked()
            {
                actions.push(ExtractAction::ScanBooks);
            }

            let selected_count = state.books.iter().filter(|b| b.selected).count();
            if state.is_extracting || state.is_converting {
                let cancel_label = if state.is_converting {
                    "변환 중단"
                } else {
                    "추출 중단"
                };
                if action_button(
                    ui,
                    "ext_cancel",
                    true,
                    ButtonVariant::Danger,
                    cancel_label,
                )
                .clicked()
                {
                    actions.push(ExtractAction::CancelExtraction);
                }
            } else {
                let extract_label = if selected_count > 0 {
                    format!("선택 항목 추출 ({selected_count}권)")
                } else {
                    "선택 항목 추출".to_string()
                };
                if action_button_icon(
                    ui,
                    "ext_start",
                    !busy && selected_count > 0,
                    ButtonVariant::Primary,
                    IconKind::Download,
                    &extract_label,
                )
                .clicked()
                {
                    actions.push(ExtractAction::StartExtraction);
                }
            }

            // Right-side auto-translate toggle pill + search input filling remaining space cleanly
            let pill_label = if state.auto_translate {
                if state.has_api_key {
                    "자동 번역: ON"
                } else {
                    "자동 번역: 키 필요"
                }
            } else {
                "자동 번역: OFF"
            };
            let pill_w = 128.0_f32;
            let search_w = (ui.available_width() - pill_w - 16.0).max(150.0);
            singleline_input(
                ui,
                true,
                state.search_query,
                "제목 · 원제 · ASIN 검색",
                search_w,
            );

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let variant = if state.auto_translate {
                    ButtonVariant::Secondary
                } else {
                    ButtonVariant::Ghost
                };
                if action_button(ui, "ext_auto_trans", !busy, variant, pill_label).clicked() {
                    actions.push(ExtractAction::ToggleAutoTranslate);
                }
            });
        });
    });

    ui.add_space(10.0);

    // Filter indices
    let query = state.search_query.trim().to_ascii_lowercase();
    let mut visible_indices: Vec<usize> = state
        .books
        .iter()
        .enumerate()
        .filter(|(_, b)| {
            if query.is_empty() {
                return true;
            }
            let asin_hit = b.asin.to_ascii_lowercase().contains(&query);
            let orig_hit = b
                .original_title
                .as_deref()
                .unwrap_or("")
                .to_ascii_lowercase()
                .contains(&query);
            let trans_hit = b
                .translated_title
                .as_deref()
                .unwrap_or("")
                .to_ascii_lowercase()
                .contains(&query);
            asin_hit || orig_hit || trans_hit
        })
        .map(|(idx, _)| idx)
        .collect();

    // Sort visible indices
    let sort_col = *state.sort_col;
    let sort_asc = *state.sort_asc;
    visible_indices.sort_by(|&a_idx, &b_idx| {
        let a = &state.books[a_idx];
        let b = &state.books[b_idx];
        let ord = match sort_col {
            SortColumn::Translated => {
                let at = a.translated_title.as_deref().unwrap_or("");
                let bt = b.translated_title.as_deref().unwrap_or("");
                at.cmp(bt)
            }
            SortColumn::Original => {
                let ao = a.original_title.as_deref().unwrap_or(&a.asin);
                let bo = b.original_title.as_deref().unwrap_or(&b.asin);
                ao.cmp(bo)
            }
            SortColumn::Mtime => a.mtime_secs.cmp(&b.mtime_secs),
        };
        if sort_asc { ord } else { ord.reverse() }
    });

    // Book Table Card
    let avail_h = ui.available_height().max(200.0);
    Frame::new()
        .fill(BG_CARD)
        .stroke(Stroke::new(1.0_f32, HAIRLINE_SOLID))
        .corner_radius(CornerRadius::same(RADIUS_CARD))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height((avail_h - 4.0).max(180.0));

            let all_visible_selected = !visible_indices.is_empty()
                && visible_indices.iter().all(|&idx| state.books[idx].selected);

            // Unified column geometry shared by header and rows (aligned to exact pixel)
            let table_w = ui.available_width();
            let col_chk_w = 34.0_f32;
            let col_date_w = 126.0_f32;
            let gutter = 10.0_f32;
            let flex_w = (table_w - col_chk_w - col_date_w - gutter * 3.0 - 12.0).max(200.0);
            let col_trans_w = (flex_w * 0.44).floor();
            let col_orig_w = (flex_w - col_trans_w).max(100.0);

            // Header row
            let (hdr_rect, _) = ui.allocate_exact_size(Vec2::new(table_w, 32.0), Sense::hover());
            ui.painter().rect(
                hdr_rect,
                CornerRadius::same(RADIUS_CONTROL),
                BG_RAISED,
                Stroke::new(1.0_f32, HAIRLINE_SOLID),
                StrokeKind::Inside,
            );

            let chk_center_x = hdr_rect.left() + 18.0;
            let x_trans = hdr_rect.left() + col_chk_w + gutter;
            let x_orig = x_trans + col_trans_w + gutter;
            let x_date = x_orig + col_orig_w + gutter;

            // Master checkbox positioned at exact chk_center_x
            let master_box = Rect::from_center_size(
                Pos2::new(chk_center_x, hdr_rect.center().y),
                Vec2::splat(16.0),
            );
            let mut master_ui = ui.new_child(egui::UiBuilder::new().max_rect(master_box));
            let mut master_chk = all_visible_selected;
            if custom_checkbox(
                &mut master_ui,
                "ext_chk_all",
                !busy && !visible_indices.is_empty(),
                &mut master_chk,
            )
            .on_hover_text("표시된 목록 전체 선택 / 해제")
            .changed()
                || (master_chk != all_visible_selected)
            {
                for &idx in &visible_indices {
                    state.books[idx].selected = master_chk;
                }
            }

            paint_header_sort_cell(
                ui,
                "hdr_trans",
                Rect::from_min_size(
                    Pos2::new(x_trans, hdr_rect.top()),
                    Vec2::new(col_trans_w, hdr_rect.height()),
                ),
                "제목 (번역)",
                *state.sort_col == SortColumn::Translated,
                *state.sort_asc,
                || {
                    if *state.sort_col == SortColumn::Translated {
                        *state.sort_asc = !*state.sort_asc;
                    } else {
                        *state.sort_col = SortColumn::Translated;
                        *state.sort_asc = true;
                    }
                },
            );

            paint_header_sort_cell(
                ui,
                "hdr_orig",
                Rect::from_min_size(
                    Pos2::new(x_orig, hdr_rect.top()),
                    Vec2::new(col_orig_w, hdr_rect.height()),
                ),
                "원제 / ASIN",
                *state.sort_col == SortColumn::Original,
                *state.sort_asc,
                || {
                    if *state.sort_col == SortColumn::Original {
                        *state.sort_asc = !*state.sort_asc;
                    } else {
                        *state.sort_col = SortColumn::Original;
                        *state.sort_asc = true;
                    }
                },
            );

            paint_header_sort_cell(
                ui,
                "hdr_mtime",
                Rect::from_min_size(
                    Pos2::new(x_date, hdr_rect.top()),
                    Vec2::new(col_date_w, hdr_rect.height()),
                ),
                "수정 시각",
                *state.sort_col == SortColumn::Mtime,
                *state.sort_asc,
                || {
                    if *state.sort_col == SortColumn::Mtime {
                        *state.sort_asc = !*state.sort_asc;
                    } else {
                        *state.sort_col = SortColumn::Mtime;
                        *state.sort_asc = false;
                    }
                },
            );

            ui.add_space(6.0);

            if !state.has_kindle_folder {
                ui.add_space(40.0);
                ui.vertical_centered(|ui| {
                    ui.label(
                        RichText::new("Kindle Content 폴더가 설정되지 않았습니다")
                            .font(font_medium(14.0))
                            .color(WARNING),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new("[환경 설정] 탭에서 Kindle 폴더 경로를 지정해 주세요.")
                            .size(12.5)
                            .color(TEXT_SECONDARY),
                    );
                });
                return;
            }

            if visible_indices.is_empty() {
                ui.add_space(40.0);
                ui.vertical_centered(|ui| {
                    let msg = if state.books.is_empty() {
                        "스캔된 도서가 없습니다. [도서 목록 스캔]을 눌러주세요."
                    } else {
                        "검색어와 일치하는 도서가 없습니다."
                    };
                    ui.label(RichText::new(msg).size(13.0).color(TEXT_MUTED));
                });
                return;
            }

            let list_h = (ui.available_height() - 4.0).max(120.0);
            ScrollArea::vertical()
                .id_salt("ext_books_scroll")
                .max_height(list_h)
                .auto_shrink([false, false])
                .show_rows(ui, 34.0, visible_indices.len(), |ui, row_range| {
                    for vis_pos in row_range {
                        let idx = visible_indices[vis_pos];
                        let asin = state.books[idx].asin.clone();
                        let orig = state.books[idx].original_title.clone();
                        let trans = state.books[idx].translated_title.clone();
                        let mtime = state.books[idx].mtime_secs;
                        let is_selected = state.books[idx].selected;

                        let row_w = ui.available_width();
                        let (row_rect, row_resp) = ui.allocate_exact_size(
                            Vec2::new(row_w, 32.0),
                            if busy { Sense::hover() } else { Sense::click() },
                        );
                        if !busy && row_resp.hovered() {
                            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                        }

                        let row_bg = if is_selected {
                            ACCENT_SOFT
                        } else if row_resp.hovered() {
                            BG_HOVER
                        } else if vis_pos % 2 == 1 {
                            BG_INPUT
                        } else {
                            BG_CARD
                        };
                        let row_stroke = if is_selected {
                            Stroke::new(1.0_f32, ACCENT)
                        } else {
                            Stroke::NONE
                        };
                        ui.painter().rect(
                            row_rect,
                            CornerRadius::same(RADIUS_PILL),
                            row_bg,
                            row_stroke,
                            StrokeKind::Inside,
                        );

                        // Checkbox aligned with header checkbox (offset relative to hdr_rect.left())
                        let rel_chk = chk_center_x - hdr_rect.left();
                        let rel_trans = x_trans - hdr_rect.left();
                        let rel_orig = x_orig - hdr_rect.left();
                        let rel_date = x_date - hdr_rect.left();

                        let chk_center = Pos2::new(row_rect.left() + rel_chk, row_rect.center().y);
                        let chk_rect = Rect::from_center_size(chk_center, Vec2::splat(15.0));
                        ui.painter().rect(
                            chk_rect,
                            CornerRadius::same(4),
                            if is_selected { ACCENT } else { BG_INPUT },
                            Stroke::new(
                                1.0_f32,
                                if is_selected { ACCENT } else { BORDER_STRONG },
                            ),
                            StrokeKind::Inside,
                        );
                        if is_selected {
                            crate::ui::theme::paint_svg_in_rect(
                                ui,
                                chk_rect,
                                IconKind::Check,
                                10.5,
                                BTN_PRIMARY_FG,
                            );
                        }

                        if row_resp.clicked() && !busy {
                            state.books[idx].selected = !state.books[idx].selected;
                        }

                        let trans_text = trans.as_deref().unwrap_or("대기 중...");
                        let trans_color = if trans.is_some() {
                            TEXT_PRIMARY
                        } else {
                            TEXT_MUTED
                        };
                        let orig_display = match orig.as_deref() {
                            Some(o) if !o.is_empty() => format!("{o} ({asin})"),
                            _ => format!("탐색 예정 ({asin})"),
                        };

                        let trans_font = egui::FontId::proportional(12.5);
                        let trans_trunc = truncate_text_to_width(
                            ui.painter(),
                            trans_text,
                            trans_font.clone(),
                            (col_trans_w - 6.0).max(20.0),
                        );
                        ui.painter().text(
                            Pos2::new(row_rect.left() + rel_trans, row_rect.center().y),
                            Align2::LEFT_CENTER,
                            trans_trunc,
                            trans_font,
                            trans_color,
                        );

                        let orig_font = egui::FontId::proportional(12.0);
                        let orig_trunc = truncate_text_to_width(
                            ui.painter(),
                            &orig_display,
                            orig_font.clone(),
                            (col_orig_w - 6.0).max(20.0),
                        );
                        ui.painter().text(
                            Pos2::new(row_rect.left() + rel_orig, row_rect.center().y),
                            Align2::LEFT_CENTER,
                            orig_trunc,
                            orig_font,
                            TEXT_SECONDARY,
                        );

                        ui.painter().text(
                            Pos2::new(row_rect.left() + rel_date, row_rect.center().y),
                            Align2::LEFT_CENTER,
                            format_mtime(mtime),
                            egui::FontId::monospace(11.5),
                            TEXT_MUTED,
                        );

                        if row_resp.hovered() {
                            let tip = format!(
                                "번역 제목: {trans_text}\n원제 / ASIN: {orig_display}\n(우클릭으로 수정 · 재번역 · Amazon 열기)"
                            );
                            row_resp.clone().on_hover_text(tip);
                        }

                        row_resp.context_menu(|ui| {
                            ui.set_min_width(160.0);
                            if ui.button("제목 직접 수정").clicked() {
                                actions.push(ExtractAction::OpenManualEdit(asin.clone()));
                                ui.close_menu();
                            }
                            if ui.button("Amazon 열기").clicked() {
                                actions.push(ExtractAction::OpenAmazon(asin.clone()));
                                ui.close_menu();
                            }
                            if ui.button("Gemini로 재번역").clicked() {
                                actions.push(ExtractAction::RetranslateBook(asin.clone()));
                                ui.close_menu();
                            }
                            if let Some(o) = orig.as_deref() {
                                if !o.is_empty() && ui.button("원제 복사").clicked() {
                                    actions.push(ExtractAction::CopyOriginalTitle(o.to_string()));
                                    ui.close_menu();
                                }
                            }
                        });
                    }
                });
        });

    let _ = CONTROL_HEIGHT;
    actions
}

fn paint_header_sort_cell(
    ui: &mut Ui,
    id_salt: &str,
    rect: Rect,
    label: &str,
    active: bool,
    asc: bool,
    on_click: impl FnOnce(),
) {
    let resp = ui.interact(rect, Id::new(id_salt), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    if resp.clicked() {
        on_click();
    }
    let text = if active {
        format!("{label} {}", if asc { "▲" } else { "▼" })
    } else {
        label.to_string()
    };
    let color = if active {
        ACCENT
    } else if resp.hovered() {
        TEXT_PRIMARY
    } else {
        TEXT_SECONDARY
    };
    ui.painter().text(
        Pos2::new(rect.left(), rect.center().y),
        Align2::LEFT_CENTER,
        text,
        font_medium(12.0),
        color,
    );
}
