use egui::text::{LayoutJob, TextFormat};
use egui::{
    Align2, Color32, CornerRadius, CursorIcon, FontData, FontDefinitions, FontFamily, FontId,
    Frame, Id, Margin, Pos2, Rect, Response, RichText, Sense, Stroke, StrokeKind, Ui, Vec2,
    Visuals,
};
use std::path::PathBuf;

// Palette
pub const BG_CHROME: Color32 = Color32::from_rgb(0x12, 0x11, 0x0F);
pub const BG_BASE: Color32 = Color32::from_rgb(0x16, 0x15, 0x13);
pub const BG_CARD: Color32 = Color32::from_rgb(0x1C, 0x1A, 0x18);
pub const BG_RAISED: Color32 = Color32::from_rgb(0x26, 0x24, 0x21);
pub const BG_HOVER: Color32 = Color32::from_rgb(0x2E, 0x2B, 0x27);
pub const BG_INPUT: Color32 = Color32::from_rgb(0x11, 0x10, 0x0E);
pub const BG_DISABLED: Color32 = Color32::from_rgb(0x19, 0x18, 0x16);

// Warm hairlines
pub const HAIRLINE_SOLID: Color32 = Color32::from_rgb(0x2B, 0x28, 0x24);
pub const BORDER_STRONG: Color32 = Color32::from_rgb(0x3D, 0x39, 0x33);

// Text roles
pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(0xEF, 0xE9, 0xDE);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(0xAA, 0xA3, 0x98);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(0x7E, 0x78, 0x6F);
pub const TEXT_DISABLED: Color32 = Color32::from_rgb(0x5E, 0x59, 0x52);

// Off-white Primary CTA on Dark + Warm Amber Accent
pub const BTN_PRIMARY_BG: Color32 = Color32::from_rgb(0xEF, 0xE9, 0xDE);
pub const BTN_PRIMARY_HOVER: Color32 = Color32::from_rgb(0xFF, 0xFC, 0xF7);
pub const BTN_PRIMARY_FG: Color32 = Color32::from_rgb(0x16, 0x15, 0x13);

pub const ACCENT: Color32 = Color32::from_rgb(0xD4, 0x9B, 0x54);
pub const ACCENT_LIGHT: Color32 = Color32::from_rgb(0xE6, 0xB5, 0x74);
pub const ACCENT_SOFT: Color32 = Color32::from_rgb(0x28, 0x21, 0x18);

// Toned semantic colors
pub const SUCCESS: Color32 = Color32::from_rgb(0x52, 0xB7, 0x88);
pub const WARNING: Color32 = Color32::from_rgb(0xD9, 0x9B, 0x43);
pub const ERROR: Color32 = Color32::from_rgb(0xDC, 0x5C, 0x5C);
pub const ERROR_TINT: Color32 = Color32::from_rgb(0x2C, 0x19, 0x19);

// Radii & sizing
pub const RADIUS_CARD: u8 = 12;
pub const RADIUS_CONTROL: u8 = 8;
pub const RADIUS_PILL: u8 = 6;
pub const RADIUS_KEYCAP: u8 = 4;
pub const CONTROL_HEIGHT: f32 = 32.0;

const PRETENDARD_JP_REGULAR: &[u8] =
    include_bytes!("../../assets/fonts/PretendardJP-Regular.ttf");
const PRETENDARD_JP_SEMIBOLD: &[u8] =
    include_bytes!("../../assets/fonts/PretendardJP-SemiBold.ttf");

pub fn font_medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("medium".into()))
}

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconKind {
    BookMark,
    Terminal,
    Minimize,
    Close,
    Search,
    Eye,
    EyeOff,
    ExternalLink,
    Refresh,
    Folder,
    Download,
    Image,
    Copy,
    Trash,
    Plus,
    ArrowUp,
    ArrowDown,
    Check,
    GripVertical,
}

const SVG_BOOK_MARK: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M12 6v14" stroke="#D49B54"/><path d="M3 5a2 2 0 0 1 2-2h5a3 3 0 0 1 2 1v16a3 3 0 0 0-2-1H5a2 2 0 0 1-2-2V5Z" stroke="#EFE9DE"/><path d="M21 5a2 2 0 0 0-2-2h-5a3 3 0 0 0-2 1v16a3 3 0 0 1 2-1h5a2 2 0 0 0 2-2V5Z" stroke="#EFE9DE"/></svg>"##;
const SVG_TERMINAL: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><rect width="18" height="18" x="3" y="3" rx="2"/><path d="M15 3v18"/></svg>"##;
const SVG_MINIMIZE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M5 12h14"/></svg>"##;
const SVG_CLOSE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M18 6 6 18"/><path d="m6 6 12 12"/></svg>"##;
const SVG_SEARCH: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><circle cx="11" cy="11" r="7"/><path d="m20 20-3.5-3.5"/></svg>"##;
const SVG_EYE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M2.062 12.348a1 1 0 0 1 0-.696 10.75 10.75 0 0 1 19.876 0 1 1 0 0 1 0 .696 10.75 10.75 0 0 1-19.876 0"/><circle cx="12" cy="12" r="3"/></svg>"##;
const SVG_EYE_OFF: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M10.733 5.076a10.744 10.744 0 0 1 11.205 6.575 1 1 0 0 1 0 .696 10.747 10.747 0 0 1-1.444 2.49"/><path d="M14.084 14.158a3 3 0 0 1-4.242-4.242"/><path d="M17.479 17.499a10.75 10.75 0 0 1-15.417-5.151 1 1 0 0 1 0-.696 10.75 10.75 0 0 1 4.446-5.143"/><path d="m2 2 20 20"/></svg>"##;
const SVG_EXTERNAL_LINK: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M15 3h6v6"/><path d="M10 14 21 3"/><path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6"/></svg>"##;
const SVG_REFRESH: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8"/><path d="M21 3v5h-5"/><path d="M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16"/><path d="M8 16H3v5"/></svg>"##;
const SVG_FOLDER: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"/></svg>"##;
const SVG_DOWNLOAD: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><polyline points="7 10 12 15 17 10"/><line x1="12" x2="12" y1="15" y2="3"/></svg>"##;
const SVG_IMAGE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><rect width="18" height="18" x="3" y="3" rx="2" ry="2"/><circle cx="9" cy="9" r="2"/><path d="m21 15-3.086-3.086a2 2 0 0 0-2.828 0L6 21"/></svg>"##;
const SVG_COPY: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><rect width="14" height="14" x="8" y="8" rx="2" ry="2"/><path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2"/></svg>"##;
const SVG_TRASH: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M3 6h18"/><path d="M19 6v14c0 1-1 2-2 2H7c-1 0-2-1-2-2V6"/><path d="M8 6V4c0-1 1-2 2-2h4c1 0 2 1 2 2v2"/></svg>"##;
const SVG_PLUS: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M5 12h14"/><path d="M12 5v14"/></svg>"##;
const SVG_ARROW_UP: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="m18 15-6-6-6 6"/></svg>"##;
const SVG_ARROW_DOWN: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="m6 9 6 6 6-6"/></svg>"##;
const SVG_CHECK: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M20 6 9 17l-5-5"/></svg>"##;
const SVG_GRIP_VERTICAL: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="9" cy="5" r="1"/><circle cx="9" cy="12" r="1"/><circle cx="9" cy="19" r="1"/><circle cx="15" cy="5" r="1"/><circle cx="15" cy="12" r="1"/><circle cx="15" cy="19" r="1"/></svg>"##;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonVariant {
    Primary,
    Secondary,
    Danger,
    Ghost,
}

pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| -> u8 {
        ((x as f32) + ((y as f32) - (x as f32)) * t).round() as u8
    };
    Color32::from_rgba_unmultiplied(
        mix(a.r(), b.r()),
        mix(a.g(), b.g()),
        mix(a.b(), b.b()),
        mix(a.a(), b.a()),
    )
}

pub fn ease_out_cubic(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

pub fn install_fonts_and_theme(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    fonts.font_data.insert(
        "pretendard_jp".to_owned(),
        FontData::from_static(PRETENDARD_JP_REGULAR).into(),
    );
    fonts.font_data.insert(
        "pretendard_jp_semibold".to_owned(),
        FontData::from_static(PRETENDARD_JP_SEMIBOLD).into(),
    );

    let font_dirs = collect_windows_font_dirs();
    let mut fallbacks = Vec::new();
    for (name, filename) in [("meiryo", "meiryo.ttc"), ("yugothic", "YuGothR.ttc")] {
        if let Some(bytes) = find_font_bytes(&font_dirs, filename) {
            fonts
                .font_data
                .insert(name.to_owned(), FontData::from_owned(bytes).into());
            fallbacks.push(name.to_owned());
        }
    }

    if let Some(family) = fonts.families.get_mut(&FontFamily::Proportional) {
        family.insert(0, "pretendard_jp".to_owned());
        for (i, fb) in fallbacks.iter().enumerate() {
            family.insert(1 + i, fb.clone());
        }
    }

    let mut medium_list = vec![
        "pretendard_jp_semibold".to_owned(),
        "pretendard_jp".to_owned(),
    ];
    medium_list.extend(fallbacks.clone());
    fonts
        .families
        .insert(FontFamily::Name("medium".into()), medium_list);

    if let Some(family) = fonts.families.get_mut(&FontFamily::Monospace) {
        family.insert(0, "pretendard_jp".to_owned());
        for (i, fb) in fallbacks.iter().enumerate() {
            family.insert(1 + i, fb.clone());
        }
    }

    ctx.set_fonts(fonts);
    apply_visuals(ctx);
    egui_extras::install_image_loaders(ctx);
}

pub fn apply_visuals(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = Vec2::new(8.0, 8.0);
    style.spacing.button_padding = Vec2::new(12.0, 5.0);
    style.spacing.window_margin = Margin::same(16);
    style.spacing.interact_size.y = 20.0;
    style.spacing.combo_height = 280.0;
    style.spacing.scroll.bar_width = 6.0;
    style.spacing.scroll.floating = true;

    let mut visuals = Visuals::dark();
    visuals.panel_fill = BG_BASE;
    visuals.window_fill = BG_CARD;
    visuals.extreme_bg_color = BG_INPUT;
    visuals.faint_bg_color = BG_CHROME;
    visuals.code_bg_color = BG_RAISED;

    visuals.window_stroke = Stroke::new(1.0_f32, BORDER_STRONG);
    visuals.window_corner_radius = CornerRadius::same(RADIUS_CARD);

    visuals.widgets.noninteractive.bg_fill = BG_CARD;
    visuals.widgets.noninteractive.weak_bg_fill = BG_CHROME;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, HAIRLINE_SOLID);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(RADIUS_CONTROL);

    visuals.widgets.inactive.bg_fill = BG_RAISED;
    visuals.widgets.inactive.weak_bg_fill = BG_RAISED;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, HAIRLINE_SOLID);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(RADIUS_CONTROL);

    visuals.widgets.hovered.bg_fill = BG_HOVER;
    visuals.widgets.hovered.weak_bg_fill = BG_HOVER;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, BORDER_STRONG);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(RADIUS_CONTROL);

    visuals.widgets.active.bg_fill = ACCENT_SOFT;
    visuals.widgets.active.weak_bg_fill = ACCENT_SOFT;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.active.corner_radius = CornerRadius::same(RADIUS_CONTROL);

    visuals.selection.bg_fill = ACCENT_SOFT;
    visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.hyperlink_color = ACCENT_LIGHT;

    style.visuals = visuals;
    ctx.set_style(style);
}

fn collect_windows_font_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
        dirs.push(PathBuf::from(local_app).join("Microsoft").join("Windows").join("Fonts"));
    }
    if let Ok(win_dir) = std::env::var("WINDIR") {
        dirs.push(PathBuf::from(win_dir).join("Fonts"));
    } else {
        dirs.push(PathBuf::from("C:\\Windows\\Fonts"));
    }
    dirs
}

fn find_font_bytes(dirs: &[PathBuf], filename: &str) -> Option<Vec<u8>> {
    for dir in dirs {
        let p = dir.join(filename);
        if p.is_file() {
            if let Ok(bytes) = std::fs::read(&p) {
                if !bytes.is_empty() {
                    return Some(bytes);
                }
            }
        }
    }
    None
}

fn svg_icon_spec(kind: IconKind) -> (&'static str, &'static [u8], bool) {
    match kind {
        IconKind::BookMark => ("bytes://icon/bookmark.svg", SVG_BOOK_MARK, false),
        IconKind::Terminal => ("bytes://icon/terminal.svg", SVG_TERMINAL, true),
        IconKind::Minimize => ("bytes://icon/minimize.svg", SVG_MINIMIZE, true),
        IconKind::Close => ("bytes://icon/close.svg", SVG_CLOSE, true),
        IconKind::Search => ("bytes://icon/search.svg", SVG_SEARCH, true),
        IconKind::Eye => ("bytes://icon/eye.svg", SVG_EYE, true),
        IconKind::EyeOff => ("bytes://icon/eye_off.svg", SVG_EYE_OFF, true),
        IconKind::ExternalLink => ("bytes://icon/external_link.svg", SVG_EXTERNAL_LINK, true),
        IconKind::Refresh => ("bytes://icon/refresh.svg", SVG_REFRESH, true),
        IconKind::Folder => ("bytes://icon/folder.svg", SVG_FOLDER, true),
        IconKind::Download => ("bytes://icon/download.svg", SVG_DOWNLOAD, true),
        IconKind::Image => ("bytes://icon/image.svg", SVG_IMAGE, true),
        IconKind::Copy => ("bytes://icon/copy.svg", SVG_COPY, true),
        IconKind::Trash => ("bytes://icon/trash.svg", SVG_TRASH, true),
        IconKind::Plus => ("bytes://icon/plus.svg", SVG_PLUS, true),
        IconKind::ArrowUp => ("bytes://icon/arrow_up.svg", SVG_ARROW_UP, true),
        IconKind::ArrowDown => ("bytes://icon/arrow_down.svg", SVG_ARROW_DOWN, true),
        IconKind::Check => ("bytes://icon/check.svg", SVG_CHECK, true),
        IconKind::GripVertical => ("bytes://icon/grip_vertical.svg", SVG_GRIP_VERTICAL, true),
    }
}

pub fn truncate_text_to_width(
    painter: &egui::Painter,
    text: &str,
    font: FontId,
    max_w: f32,
) -> String {
    if max_w <= 12.0 {
        return "…".to_string();
    }
    let full = painter.layout_no_wrap(text.to_string(), font.clone(), TEXT_PRIMARY);
    if full.size().x <= max_w {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut lo = 0usize;
    let mut hi = chars.len();
    let mut best = String::from("…");
    while lo <= hi {
        let mid = (lo + hi) / 2;
        let cand: String = chars[..mid].iter().collect::<String>() + "…";
        let g = painter.layout_no_wrap(cand.clone(), font.clone(), TEXT_PRIMARY);
        if g.size().x <= max_w {
            best = cand;
            lo = mid + 1;
        } else if mid == 0 {
            break;
        } else {
            hi = mid - 1;
        }
    }
    best
}

pub fn metric_tile(
    ui: &mut Ui,
    title: &str,
    subtitle: &str,
    add_control: impl FnOnce(&mut Ui),
) {
    Frame::new()
        .fill(BG_INPUT)
        .stroke(Stroke::new(1.0_f32, HAIRLINE_SOLID))
        .corner_radius(CornerRadius::same(RADIUS_CONTROL))
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new(title).font(font_medium(12.5)).color(TEXT_PRIMARY));
                    if !subtitle.is_empty() {
                        ui.label(RichText::new(subtitle).size(11.0).color(TEXT_MUTED));
                    }
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    add_control(ui);
                });
            });
        });
}

pub fn paint_svg_in_rect(ui: &mut Ui, rect: Rect, kind: IconKind, size: f32, color: Color32) {
    let (uri, bytes, apply_tint) = svg_icon_spec(kind);
    let mut img = egui::Image::from_bytes(uri, bytes).fit_to_exact_size(Vec2::splat(size));
    if apply_tint {
        img = img.tint(color);
    }
    let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(size));
    img.paint_at(ui, icon_rect);
}

pub fn icon_button(
    ui: &mut Ui,
    id_salt: &str,
    enabled: bool,
    kind: IconKind,
    btn_size: Vec2,
    tooltip: &str,
) -> Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, mut resp) = ui.allocate_exact_size(btn_size, sense);
    if enabled && resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let hover_t = ui.ctx().animate_bool_with_time(
        Id::new(("ib_h", id_salt)),
        enabled && resp.hovered(),
        0.10,
    );
    let bg = if !enabled {
        Color32::TRANSPARENT
    } else {
        lerp_color(Color32::TRANSPARENT, BG_RAISED, hover_t)
    };
    let fg = if !enabled {
        TEXT_DISABLED
    } else if resp.hovered() {
        TEXT_PRIMARY
    } else {
        TEXT_SECONDARY
    };
    let border = if enabled && resp.hovered() {
        HAIRLINE_SOLID
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect(
        rect,
        CornerRadius::same(RADIUS_PILL),
        bg,
        Stroke::new(1.0_f32, border),
        StrokeKind::Inside,
    );
    paint_svg_in_rect(ui, rect, kind, 14.0, fg);
    if !tooltip.is_empty() {
        resp = resp.on_hover_text(tooltip);
    }
    resp
}

pub fn custom_checkbox(
    ui: &mut Ui,
    id_salt: &str,
    enabled: bool,
    checked: &mut bool,
) -> Response {
    let size = Vec2::splat(16.0);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(size, sense);
    if enabled && resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    if resp.clicked() && enabled {
        *checked = !*checked;
    }

    let anim = ui
        .ctx()
        .animate_bool_with_time(Id::new(("chk", id_salt)), *checked, 0.12);
    let bg = if !enabled {
        BG_DISABLED
    } else {
        lerp_color(BG_INPUT, ACCENT, anim)
    };
    let border = if *checked {
        ACCENT
    } else if resp.hovered() && enabled {
        BORDER_STRONG
    } else {
        HAIRLINE_SOLID
    };
    ui.painter().rect(
        rect,
        CornerRadius::same(4),
        bg,
        Stroke::new(1.0_f32, border),
        StrokeKind::Inside,
    );
    if *checked {
        paint_svg_in_rect(ui, rect, IconKind::Check, 11.0, BTN_PRIMARY_FG);
    }
    resp
}

pub fn singleline_input(
    ui: &mut Ui,
    enabled: bool,
    text: &mut String,
    hint: &str,
    width: f32,
) -> Response {
    singleline_input_password(ui, enabled, text, hint, width, false)
}

pub fn singleline_input_password(
    ui: &mut Ui,
    enabled: bool,
    text: &mut String,
    hint: &str,
    width: f32,
    masked: bool,
) -> Response {
    let mut inner_resp: Option<Response> = None;
    Frame::new()
        .fill(if enabled { BG_INPUT } else { BG_DISABLED })
        .stroke(Stroke::new(1.0_f32, HAIRLINE_SOLID))
        .corner_radius(CornerRadius::same(RADIUS_CONTROL))
        .inner_margin(Margin::symmetric(10, 0))
        .show(ui, |ui| {
            ui.set_min_size(Vec2::new((width - 20.0).max(40.0), CONTROL_HEIGHT));
            ui.set_max_size(Vec2::new((width - 20.0).max(40.0), CONTROL_HEIGHT));
            ui.centered_and_justified(|ui| {
                let r = ui.add_enabled(
                    enabled,
                    egui::TextEdit::singleline(text)
                        .password(masked)
                        .frame(false)
                        .hint_text(hint)
                        .desired_width(f32::INFINITY)
                        .vertical_align(egui::Align::Center),
                );
                inner_resp = Some(r);
            });
        });
    inner_resp.expect("singleline_input rendered")
}

pub fn section_surface(ui: &mut Ui, title: &str, add_contents: impl FnOnce(&mut Ui)) {
    Frame::new()
        .fill(BG_CARD)
        .stroke(Stroke::new(1.0_f32, HAIRLINE_SOLID))
        .corner_radius(CornerRadius::same(RADIUS_CARD))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if !title.is_empty() {
                ui.label(
                    RichText::new(title)
                        .font(font_medium(13.5))
                        .color(TEXT_PRIMARY),
                );
                ui.add_space(8.0);
            }
            add_contents(ui);
        });
}

pub fn column_pair_widths(total_w: f32, gap: f32, left_ratio: f32) -> (f32, f32) {
    let usable_w = (total_w - gap).max(240.0);
    let left_w = (usable_w * left_ratio).floor().max(120.0);
    let right_w = (usable_w - left_w).max(120.0);
    (left_w, right_w)
}

pub fn begin_equal_height_row(ui: &Ui, id_salt: &str) -> (f32, f32) {
    let mem_id = Id::new(("eq_col2_h", id_salt));
    let prev_h = ui.ctx().data(|d| d.get_temp::<f32>(mem_id)).unwrap_or(0.0);
    (prev_h, 0.0)
}

pub fn equal_height_card(
    ui: &mut Ui,
    prev_h: f32,
    max_nat_h: &mut f32,
    add_contents: impl FnOnce(&mut Ui),
) {
    Frame::new()
        .fill(BG_CARD)
        .stroke(Stroke::new(1.0_f32, HAIRLINE_SOLID))
        .corner_radius(CornerRadius::same(RADIUS_CARD))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if prev_h > 0.0 {
                ui.set_min_height(prev_h);
            }
            let inner = ui.vertical(|ui| {
                ui.set_width(ui.available_width());
                add_contents(ui);
            });
            let nat_h = inner.response.rect.height();
            *max_nat_h = (*max_nat_h).max(nat_h);
        });
}

pub fn end_equal_height_row(ui: &Ui, id_salt: &str, prev_h: f32, target_h: f32) {
    if (target_h - prev_h).abs() > 0.5 {
        let mem_id = Id::new(("eq_col2_h", id_salt));
        ui.ctx().data_mut(|d| d.insert_temp(mem_id, target_h));
        ui.ctx().request_repaint();
    }
}

pub fn action_button_icon(
    ui: &mut Ui,
    id_salt: &str,
    enabled: bool,
    variant: ButtonVariant,
    icon: IconKind,
    label: &str,
) -> Response {
    let font_id = match variant {
        ButtonVariant::Primary => font_medium(13.0),
        _ => FontId::proportional(13.0),
    };
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font_id.clone(), TEXT_PRIMARY);
    let icon_sz = 13.0_f32;
    let gap = 6.0_f32;
    let desired_w = (galley.size().x + icon_sz + gap + 24.0).max(58.0);
    let desired_h = CONTROL_HEIGHT;

    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(desired_w, desired_h), sense);
    if enabled && response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let hover_t = ui.ctx().animate_bool_with_time(
        Id::new(("abi_h", id_salt, label)),
        enabled && response.hovered(),
        0.11,
    );
    let (base_fill, hover_fill, base_border, hover_border, base_fg, hover_fg) =
        button_palette(enabled, variant);
    let fill = lerp_color(base_fill, hover_fill, hover_t);
    let border = lerp_color(base_border, hover_border, hover_t);
    let fg = lerp_color(base_fg, hover_fg, hover_t);

    if ui.is_rect_visible(rect) {
        ui.painter().rect(
            rect,
            CornerRadius::same(RADIUS_CONTROL),
            fill,
            Stroke::new(1.0_f32, border),
            StrokeKind::Inside,
        );
        let icon_rect = Rect::from_center_size(
            Pos2::new(rect.left() + 12.0 + icon_sz * 0.5, rect.center().y),
            Vec2::splat(icon_sz),
        );
        paint_svg_in_rect(ui, icon_rect, icon, icon_sz, fg);
        ui.painter().text(
            Pos2::new(icon_rect.right() + gap, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            font_id,
            fg,
        );
    }
    response
}

fn button_palette(
    enabled: bool,
    variant: ButtonVariant,
) -> (Color32, Color32, Color32, Color32, Color32, Color32) {
    if !enabled {
        (
            BG_DISABLED,
            BG_DISABLED,
            HAIRLINE_SOLID,
            HAIRLINE_SOLID,
            TEXT_DISABLED,
            TEXT_DISABLED,
        )
    } else {
        match variant {
            ButtonVariant::Primary => (
                BTN_PRIMARY_BG,
                BTN_PRIMARY_HOVER,
                BTN_PRIMARY_BG,
                BTN_PRIMARY_HOVER,
                BTN_PRIMARY_FG,
                BTN_PRIMARY_FG,
            ),
            ButtonVariant::Secondary => (
                BG_RAISED,
                BG_HOVER,
                HAIRLINE_SOLID,
                BORDER_STRONG,
                TEXT_PRIMARY,
                TEXT_PRIMARY,
            ),
            ButtonVariant::Danger => (
                Color32::from_rgb(0x2B, 0x1A, 0x1A),
                Color32::from_rgb(0xA8, 0x38, 0x38),
                Color32::from_rgb(0x5B, 0x2B, 0x2B),
                ERROR,
                Color32::from_rgb(0xF0, 0xB8, 0xB8),
                Color32::WHITE,
            ),
            ButtonVariant::Ghost => (
                Color32::TRANSPARENT,
                BG_RAISED,
                Color32::TRANSPARENT,
                HAIRLINE_SOLID,
                TEXT_SECONDARY,
                TEXT_PRIMARY,
            ),
        }
    }
}

pub fn action_button(
    ui: &mut Ui,
    id_salt: &str,
    enabled: bool,
    variant: ButtonVariant,
    label: &str,
) -> Response {
    action_button_sized(ui, id_salt, enabled, variant, label, 58.0)
}

pub fn action_button_sized(
    ui: &mut Ui,
    id_salt: &str,
    enabled: bool,
    variant: ButtonVariant,
    label: &str,
    min_width: f32,
) -> Response {
    let font_id = match variant {
        ButtonVariant::Primary => font_medium(13.0),
        _ => FontId::proportional(13.0),
    };
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font_id.clone(), TEXT_PRIMARY);
    let desired_w = (galley.size().x + 28.0).max(min_width);
    let desired_h = CONTROL_HEIGHT;

    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(desired_w, desired_h), sense);
    if enabled && response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let hover_t = ui.ctx().animate_bool_with_time(
        Id::new(("ab_h", id_salt, label)),
        enabled && response.hovered(),
        0.11,
    );
    let press_t = ui.ctx().animate_bool_with_time(
        Id::new(("ab_p", id_salt, label)),
        enabled && response.is_pointer_button_down_on(),
        0.06,
    );

    if ui.is_rect_visible(rect) {
        let (base_fill, hover_fill, base_border, hover_border, base_fg, hover_fg) =
            button_palette(enabled, variant);
        let mut fill = lerp_color(base_fill, hover_fill, hover_t);
        if press_t > 0.01 && enabled {
            fill = lerp_color(fill, BG_BASE, press_t * 0.18);
        }
        let border = lerp_color(base_border, hover_border, hover_t);
        let fg = lerp_color(base_fg, hover_fg, hover_t);

        ui.painter().rect(
            rect,
            CornerRadius::same(RADIUS_CONTROL),
            fill,
            Stroke::new(1.0_f32, border),
            StrokeKind::Inside,
        );

        ui.painter()
            .text(rect.center(), Align2::CENTER_CENTER, label, font_id, fg);
    }

    response
}

pub fn status_dot_label(ui: &mut Ui, text: &str, dot_color: Color32, text_color: Color32) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let (dot_rect, _) = ui.allocate_exact_size(Vec2::new(8.0, 14.0), Sense::hover());
        ui.painter()
            .circle_filled(dot_rect.center(), 3.0, dot_color);
        ui.label(RichText::new(text).size(12.0).color(text_color));
    });
}

pub fn segmented_control(
    ui: &mut Ui,
    id_salt: &str,
    enabled: bool,
    selected_idx: usize,
    options: &[&str],
) -> Option<usize> {
    if options.is_empty() {
        return None;
    }
    let count = options.len();
    let total_w = ui.available_width();
    let height = CONTROL_HEIGHT;
    let (rail_rect, _) = ui.allocate_exact_size(Vec2::new(total_w, height), Sense::hover());

    ui.painter().rect(
        rail_rect,
        CornerRadius::same(RADIUS_CONTROL),
        BG_INPUT,
        Stroke::new(1.0_f32, HAIRLINE_SOLID),
        StrokeKind::Inside,
    );

    let inner = rail_rect.shrink(3.0);
    let seg_w = inner.width() / (count as f32);

    let anim_idx = ui.ctx().animate_value_with_time(
        Id::new(("w_seg_slide", id_salt)),
        selected_idx as f32,
        0.15,
    );

    let pill_rect = Rect::from_min_size(
        Pos2::new(inner.left() + anim_idx * seg_w, inner.top()),
        Vec2::new(seg_w, inner.height()),
    );
    ui.painter().rect(
        pill_rect,
        CornerRadius::same(RADIUS_PILL),
        if enabled { BG_RAISED } else { BG_DISABLED },
        Stroke::new(1.0_f32, BORDER_STRONG),
        StrokeKind::Inside,
    );

    let mut clicked = None;
    for (idx, opt) in options.iter().enumerate() {
        let seg_rect = Rect::from_min_size(
            Pos2::new(inner.left() + (idx as f32) * seg_w, inner.top()),
            Vec2::new(seg_w, inner.height()),
        );
        let resp = ui.interact(
            seg_rect,
            Id::new(("w_seg_opt", id_salt, idx)),
            if enabled { Sense::click() } else { Sense::hover() },
        );
        if enabled && resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        if resp.clicked() && enabled {
            clicked = Some(idx);
        }
        let text_color = if !enabled {
            TEXT_DISABLED
        } else if idx == selected_idx || resp.hovered() {
            TEXT_PRIMARY
        } else {
            TEXT_SECONDARY
        };
        ui.painter().text(
            seg_rect.center(),
            Align2::CENTER_CENTER,
            *opt,
            FontId::proportional(12.5),
            text_color,
        );
    }
    clicked
}

pub fn toggle_switch(
    ui: &mut Ui,
    id_salt: &str,
    enabled: bool,
    value: &mut bool,
    label: &str,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.set_height(22.0);
        ui.spacing_mut().item_spacing.x = 8.0;
        let sw_size = Vec2::new(34.0, 18.0);
        let (rect, resp) = ui.allocate_exact_size(
            sw_size,
            if enabled { Sense::click() } else { Sense::hover() },
        );
        if enabled && resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        if resp.clicked() && enabled {
            *value = !*value;
            changed = true;
        }

        let anim_t = ui.ctx().animate_bool_with_time(
            Id::new(("w_toggle", id_salt)),
            *value,
            0.14,
        );

        let track_off = if enabled { BG_RAISED } else { BG_DISABLED };
        let track_on = if enabled { ACCENT } else { ACCENT_SOFT };
        let track_fill = lerp_color(track_off, track_on, anim_t);
        let track_stroke = if *value { ACCENT } else { BORDER_STRONG };

        ui.painter().rect(
            rect,
            CornerRadius::same(9),
            track_fill,
            Stroke::new(1.0_f32, track_stroke),
            StrokeKind::Inside,
        );

        let knob_x = rect.left() + 9.0 + anim_t * (rect.width() - 18.0);
        let knob_color = if enabled { TEXT_PRIMARY } else { TEXT_DISABLED };
        ui.painter()
            .circle_filled(Pos2::new(knob_x, rect.center().y), 6.5, knob_color);

        if !label.is_empty() {
            let lbl_resp = ui.add(
                egui::Label::new(
                    RichText::new(label)
                        .size(12.5)
                        .color(if enabled { TEXT_PRIMARY } else { TEXT_DISABLED }),
                )
                .sense(if enabled { Sense::click() } else { Sense::hover() }),
            );
            if lbl_resp.clicked() && enabled {
                *value = !*value;
                changed = true;
            }
        }
    });
    changed
}

pub fn progress_track(
    ui: &mut Ui,
    id_salt: &str,
    progress: f32,
    left_label: &str,
    right_label: &str,
) {
    let clamped = progress.clamp(0.0, 1.0);
    let anim_p = ui.ctx().animate_value_with_time(
        Id::new(("w_prog", id_salt)),
        clamped,
        0.20,
    );

    ui.horizontal(|ui| {
        ui.label(RichText::new(left_label).size(12.0).color(TEXT_SECONDARY));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                RichText::new(right_label)
                    .monospace()
                    .size(12.0)
                    .color(if clamped > 0.0 { TEXT_PRIMARY } else { TEXT_MUTED }),
            );
        });
    });
    ui.add_space(4.0);

    let track_w = ui.available_width();
    let (track_rect, _) = ui.allocate_exact_size(Vec2::new(track_w, 4.0), Sense::hover());

    ui.painter()
        .rect_filled(track_rect, CornerRadius::same(2), BG_RAISED);

    if anim_p > 0.002 {
        let fill_w = (track_rect.width() * anim_p).max(4.0).min(track_rect.width());
        let fill_rect = Rect::from_min_size(track_rect.min, Vec2::new(fill_w, track_rect.height()));
        let fill_color = if clamped >= 0.999 { SUCCESS } else { ACCENT };
        ui.painter()
            .rect_filled(fill_rect, CornerRadius::same(2), fill_color);
    }
}

pub fn nav_item(
    ui: &mut Ui,
    id_salt: &str,
    label: &str,
    selected: bool,
    enabled: bool,
    show_dot: bool,
) -> (Response, Rect) {
    let desired = Vec2::new(ui.available_width(), 34.0);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(desired, sense);
    if enabled && response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let hover_t = ui.ctx().animate_bool_with_time(
        Id::new(("w_nav_h", id_salt)),
        enabled && response.hovered() && !selected,
        0.10,
    );
    let sel_t = ui
        .ctx()
        .animate_bool_with_time(Id::new(("w_nav_s", id_salt)), selected, 0.14);

    if ui.is_rect_visible(rect) {
        let bg = if sel_t > 0.01 {
            lerp_color(Color32::TRANSPARENT, BG_RAISED, sel_t)
        } else {
            lerp_color(Color32::TRANSPARENT, BG_CARD, hover_t)
        };
        ui.painter().rect_filled(rect, CornerRadius::same(RADIUS_PILL), bg);

        let fg = if !enabled {
            TEXT_DISABLED
        } else {
            lerp_color(TEXT_SECONDARY, TEXT_PRIMARY, sel_t.max(hover_t * 0.7))
        };
        let font = if selected {
            font_medium(13.5)
        } else {
            FontId::proportional(13.5)
        };
        ui.painter().text(
            Pos2::new(rect.left() + 16.0, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            font,
            fg,
        );

        if show_dot {
            ui.painter()
                .circle_filled(Pos2::new(rect.right() - 12.0, rect.center().y), 3.0, ACCENT);
        }
    }

    (response, rect)
}

pub fn render_markdown_changelog(ui: &mut Ui, markdown: &str) {
    let mut first_section = true;
    for raw_line in markdown.lines() {
        let trimmed = raw_line.trim_end().trim();
        if trimmed.is_empty() || trimmed.starts_with("# ") {
            if trimmed.is_empty() {
                ui.add_space(4.0);
            }
            continue;
        }
        if let Some(heading) = trimmed.strip_prefix("## ") {
            if !first_section {
                ui.add_space(12.0);
                ui.separator();
                ui.add_space(10.0);
            }
            first_section = false;
            ui.horizontal(|ui| {
                if let Some((ver, rest)) = heading.split_once(' ') {
                    Frame::new()
                        .fill(BG_RAISED)
                        .stroke(Stroke::new(1.0_f32, HAIRLINE_SOLID))
                        .corner_radius(CornerRadius::same(RADIUS_PILL))
                        .inner_margin(Margin::symmetric(7, 2))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(ver)
                                    .monospace()
                                    .size(11.5)
                                    .color(ACCENT_LIGHT),
                            );
                        });
                    ui.label(
                        RichText::new(rest.trim_matches(|c| c == '(' || c == ')'))
                            .font(font_medium(13.5))
                            .color(TEXT_PRIMARY),
                    );
                } else {
                    ui.label(
                        RichText::new(heading)
                            .font(font_medium(13.5))
                            .color(TEXT_PRIMARY),
                    );
                }
            });
            ui.add_space(6.0);
            continue;
        }
        if let Some(sub) = trimmed.strip_prefix("### ") {
            ui.add_space(4.0);
            ui.label(RichText::new(sub).font(font_medium(12.5)).color(TEXT_PRIMARY));
            continue;
        }

        let is_nested = raw_line.starts_with("  -") || raw_line.starts_with("    -");
        if let Some(bullet_body) = trimmed.strip_prefix("- ") {
            let indent = if is_nested { 18.0 } else { 4.0 };
            ui.horizontal_top(|ui| {
                ui.add_space(indent);
                ui.label(
                    RichText::new(if is_nested { "–" } else { "•" })
                        .size(12.5)
                        .color(if is_nested { TEXT_MUTED } else { ACCENT }),
                );
                let job = build_inline_markdown_job(bullet_body);
                ui.add(egui::Label::new(job).wrap());
            });
        } else {
            let job = build_inline_markdown_job(trimmed);
            ui.add(egui::Label::new(job).wrap());
        }
    }
}

fn build_inline_markdown_job(text: &str) -> LayoutJob {
    let mut job = LayoutJob::default();
    let normal_fmt = TextFormat {
        font_id: FontId::proportional(12.5),
        color: TEXT_SECONDARY,
        ..Default::default()
    };
    let bold_fmt = TextFormat {
        font_id: font_medium(12.5),
        color: TEXT_PRIMARY,
        ..Default::default()
    };
    let code_fmt = TextFormat {
        font_id: FontId::proportional(12.0),
        color: TEXT_PRIMARY,
        background: BG_RAISED,
        ..Default::default()
    };

    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    let mut buf = String::new();
    let mut in_bold = false;
    let mut in_code = false;

    while i < chars.len() {
        if !in_code && i + 1 < chars.len() && chars[i] == '*' && chars[i + 1] == '*' {
            if !buf.is_empty() {
                job.append(
                    &buf,
                    0.0,
                    if in_bold {
                        bold_fmt.clone()
                    } else {
                        normal_fmt.clone()
                    },
                );
                buf.clear();
            }
            in_bold = !in_bold;
            i += 2;
            continue;
        }
        if chars[i] == '`' {
            if !buf.is_empty() {
                job.append(
                    &buf,
                    0.0,
                    if in_code {
                        code_fmt.clone()
                    } else if in_bold {
                        bold_fmt.clone()
                    } else {
                        normal_fmt.clone()
                    },
                );
                buf.clear();
            }
            in_code = !in_code;
            i += 1;
            continue;
        }
        buf.push(chars[i]);
        i += 1;
    }
    if !buf.is_empty() {
        job.append(
            &buf,
            0.0,
            if in_code {
                code_fmt
            } else if in_bold {
                bold_fmt
            } else {
                normal_fmt
            },
        );
    }
    job
}
