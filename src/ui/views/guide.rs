use crate::config::target_folder_dir;
use crate::models::DEDRM_SOURCE_URL;
use crate::ui::theme::{
    action_button_icon, begin_equal_height_row, column_pair_widths, end_equal_height_row,
    equal_height_card, font_medium, section_surface, truncate_text_to_width, ButtonVariant,
    IconKind, ACCENT_LIGHT, BG_RAISED, CONTROL_HEIGHT, ERROR_TINT, HAIRLINE_SOLID, RADIUS_CARD,
    RADIUS_KEYCAP, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY, WARNING,
};
use egui::{CornerRadius, Frame, Margin, RichText, Stroke, Ui, Vec2};

pub enum GuideAction {
    OpenTargetFolder,
}

pub fn render_guide_view(ui: &mut Ui) -> Vec<GuideAction> {
    let mut actions = Vec::new();

    ui.label(
        RichText::new("사용 가이드")
            .font(font_medium(20.0))
            .color(TEXT_PRIMARY),
    );
    ui.add_space(12.0);

    // 1. Notice & Attribution Card
    Frame::new()
        .fill(ERROR_TINT)
        .stroke(Stroke::new(1.0_f32, WARNING))
        .corner_radius(CornerRadius::same(RADIUS_CARD))
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new("실행 전 주의사항 및 출처")
                    .font(font_medium(13.5))
                    .color(WARNING),
            );
            ui.add_space(6.0);
            ui.label(
                RichText::new(
                    "• Windows 사용자 이름이나 프로그램 경로에 한글이 포함된 환경에서는 오류가 발생할 수 있습니다. 영문 사용자 계정 또는 한글이 없는 경로에서 실행하는 것을 권장합니다.\n\
                     • Microsoft Store에서 설치한 Kindle PC 앱 기준이며 Python 설치는 필요하지 않습니다.",
                )
                .size(12.0)
                .color(TEXT_SECONDARY),
            );
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(
                    RichText::new("• 추출 엔진(.exe) 출처:")
                        .font(font_medium(12.0))
                        .color(TEXT_PRIMARY),
                );
                ui.hyperlink_to(
                    RichText::new(DEDRM_SOURCE_URL)
                        .size(12.0)
                        .color(ACCENT_LIGHT),
                    DEDRM_SOURCE_URL,
                );
                ui.label(
                    RichText::new("에서 가져온 도구를 사용합니다.")
                        .size(12.0)
                        .color(TEXT_SECONDARY),
                );
            });
        });

    ui.add_space(12.0);

    // 2. Output Folder Card
    let target = target_folder_dir();
    let target_str = target.to_string_lossy().to_string();
    section_surface(ui, "", |ui| {
        ui.horizontal(|ui| {
            ui.set_height(CONTROL_HEIGHT);
            ui.label(
                RichText::new("추출 책 저장 위치 (target_folder)")
                    .font(font_medium(13.5))
                    .color(TEXT_PRIMARY),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if action_button_icon(
                    ui,
                    "guide_open_target",
                    true,
                    ButtonVariant::Secondary,
                    IconKind::Folder,
                    "폴더 열기",
                )
                .clicked()
                {
                    actions.push(GuideAction::OpenTargetFolder);
                }
            });
        });
        ui.add_space(8.0);
        Frame::new()
            .fill(BG_RAISED)
            .stroke(Stroke::new(1.0_f32, HAIRLINE_SOLID))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::symmetric(10, 6))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let max_w = (ui.available_width() - 4.0).max(120.0);
                let disp = truncate_text_to_width(
                    ui.painter(),
                    &target_str,
                    egui::FontId::monospace(12.0),
                    max_w,
                );
                ui.label(
                    RichText::new(disp)
                        .monospace()
                        .size(12.0)
                        .color(TEXT_PRIMARY),
                )
                .on_hover_text(&target_str);
            });
    });

    ui.add_space(12.0);

    // 3. Equal-height 2-column Guide Cards
    let (eq_prev_h, mut eq_max_h) = begin_equal_height_row(ui, "guide_cols_eq");
    let gap = 12.0_f32;
    let (left_w, right_w) = column_pair_widths(ui.available_width(), gap, 0.5);

    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.allocate_ui_with_layout(
            Vec2::new(left_w, 0.0),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_width(left_w);
                equal_height_card(ui, eq_prev_h, &mut eq_max_h, |ui| {
                    ui.label(
                        RichText::new("사용 순서")
                            .font(font_medium(13.5))
                            .color(TEXT_PRIMARY),
                    );
                    ui.add_space(8.0);

                    let steps = [
                        (
                            "1. Kindle 및 Calibre 설치",
                            "Microsoft Store에서 Kindle을 설치하고 추출할 책을 내려받아 한 번씩 열어둡니다. 자동 변환을 쓰려면 Calibre도 설치합니다.",
                        ),
                        (
                            "2. Calibre 수동 변환 시",
                            "Satsuoni/DeDRM_tools의 DeDRM_plugin.zip과 KFX Input 플러그인을 Calibre에 설치하면 .kfx-zip 파일을 직접 변환할 수 있습니다.",
                        ),
                        (
                            "3. API 키 및 제목 번역",
                            "[환경 설정]에서 Google AI Studio API 키를 등록하면 원제를 묶어서 배치 번역합니다.",
                        ),
                        (
                            "4. 스캔 및 추출",
                            "[킨들 추출]에서 도서를 체크한 뒤 [선택 항목 추출]을 누릅니다. Calibre 포맷이 지정되어 있으면 추출 후 이어서 변환됩니다.",
                        ),
                    ];
                    for (i, (title, desc)) in steps.iter().enumerate() {
                        ui.label(
                            RichText::new(*title)
                                .font(font_medium(12.5))
                                .color(TEXT_PRIMARY),
                        );
                        ui.label(RichText::new(*desc).size(12.0).color(TEXT_SECONDARY));
                        if i + 1 < steps.len() {
                            ui.add_space(8.0);
                        }
                    }

                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("API 키 발급:").size(12.0).color(TEXT_MUTED));
                        ui.hyperlink_to(
                            RichText::new("https://aistudio.google.com/app/apikey")
                                .size(12.0)
                                .color(ACCENT_LIGHT),
                            "https://aistudio.google.com/app/apikey",
                        );
                    });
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
                    ui.label(
                        RichText::new("기능 및 단축키")
                            .font(font_medium(13.5))
                            .color(TEXT_PRIMARY),
                    );
                    ui.add_space(8.0);

                    ui.label(
                        RichText::new("도서 목록 우클릭 메뉴")
                            .font(font_medium(12.5))
                            .color(TEXT_PRIMARY),
                    );
                    ui.label(
                        RichText::new(
                            "• 제목 직접 수정: 번역 제목 수정, 원제 복사, 파파고 열기\n\
                             • Amazon 열기: amazon.co.jp 상품 페이지 열기\n\
                             • Gemini로 재번역: 선택한 항목만 다시 번역",
                        )
                        .size(12.0)
                        .color(TEXT_SECONDARY),
                    );

                    ui.add_space(10.0);
                    ui.label(
                        RichText::new("PDF / DOCX 이미지 추출")
                            .font(font_medium(12.5))
                            .color(TEXT_PRIMARY),
                    );
                    ui.label(
                        RichText::new(
                            "PDF와 DOCX 안의 이미지를 꺼내 images/<파일명>/ 폴더에 저장합니다.",
                        )
                        .size(12.0)
                        .color(TEXT_SECONDARY),
                    );

                    ui.add_space(10.0);
                    ui.label(
                        RichText::new("단축키")
                            .font(font_medium(12.5))
                            .color(TEXT_PRIMARY),
                    );
                    ui.add_space(4.0);
                    shortcut_row(ui, "Ctrl + V", "이미지 추출 목록에 파일 붙여넣기");
                    shortcut_row(ui, "Delete", "이미지 추출 목록 선택 항목 삭제");
                    shortcut_row(ui, "Ctrl + C", "로그 창 선택 텍스트 복사");
                });
            },
        );
    });
    end_equal_height_row(ui, "guide_cols_eq", eq_prev_h, eq_max_h);

    actions
}

fn shortcut_row(ui: &mut Ui, keys: &str, desc: &str) {
    ui.horizontal(|ui| {
        Frame::new()
            .fill(BG_RAISED)
            .stroke(Stroke::new(1.0_f32, HAIRLINE_SOLID))
            .corner_radius(CornerRadius::same(RADIUS_KEYCAP))
            .inner_margin(Margin::symmetric(6, 2))
            .show(ui, |ui| {
                ui.label(
                    RichText::new(keys)
                        .monospace()
                        .size(11.0)
                        .color(TEXT_PRIMARY),
                );
            });
        ui.label(RichText::new(desc).size(12.0).color(TEXT_SECONDARY));
    });
    ui.add_space(3.0);
}
