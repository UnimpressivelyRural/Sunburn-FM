// New in VI OpenWorld Radio, written by an AI (Claude).

//! The look of Sunburn FM: dark mast green with paper-white text, signal pink for what you can press and beacon yellow
//! for what matters most. The header is the poster: signal rings around a transmitter.
use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Pos2, Rect, Response, RichText, Sense, Stroke, StrokeKind, TextStyle};
use std::sync::Arc;

const MAST: Color32 = Color32::from_rgb(0x0b, 0x2b, 0x26);
const SIGNAL: Color32 = Color32::from_rgb(0xff, 0x5d, 0x8f);
const MID: Color32 = Color32::from_rgb(0xff, 0x86, 0xaa);
const PALE: Color32 = Color32::from_rgb(0xff, 0xc3, 0xcf);
const SKYLINE: Color32 = Color32::from_rgb(0xd6, 0x3d, 0x70);
const SHADOW: Color32 = Color32::from_rgb(0x04, 0x15, 0x12);

pub const BG: Color32 = MAST;
pub const PANEL: Color32 = Color32::from_rgb(0x08, 0x21, 0x1d);
const STRIPE: Color32 = Color32::from_rgb(0x10, 0x37, 0x30);
const EDGE: Color32 = Color32::from_rgb(0x2a, 0x5e, 0x53);
pub const LEAF: Color32 = Color32::from_rgb(0x1a, 0x4a, 0x40);
pub const YELLOW: Color32 = Color32::from_rgb(0xff, 0xe1, 0x4d);
pub const TEXT: Color32 = Color32::from_rgb(0xff, 0xfd, 0xf2);
pub const DIM: Color32 = Color32::from_rgb(0xa6, 0xcb, 0xba);
pub const GOOD: Color32 = Color32::from_rgb(0x8f, 0xe8, 0xb8);
pub const BAD: Color32 = MID;

/// How high the poster at the top is.
pub const HEAD: f32 = 96.0;

/// The narrow type of titles, tabs and buttons.
pub fn narrow(size: f32) -> FontId { FontId::new(size, FontFamily::Name("narrow".into())) }

/// The poster's two drawings: the name, and the mast with its flamingo and palm. Three times the size they are shown at.
pub struct Art { name: egui::TextureHandle, tower: egui::TextureHandle }

impl Art {
    pub fn load(ctx: &egui::Context) -> Option<Art> {
        let texture = |name: &str, png: &[u8]| {
            let p = image::load_from_memory(png).ok()?.to_rgba8();
            let size = [p.width() as usize, p.height() as usize];
            let options = egui::TextureOptions { mipmap_mode: Some(egui::TextureFilter::Linear), ..egui::TextureOptions::LINEAR };
            Some(ctx.load_texture(name, egui::ColorImage::from_rgba_unmultiplied(size, p.as_raw()), options))
        };
        Some(Art { name: texture("name", include_bytes!("../assets/name.png"))?, tower: texture("tower", include_bytes!("../assets/tower.png"))? })
    }
}

/// The poster, over `rect`.
pub fn poster(ui: &egui::Ui, rect: Rect, art: Option<&Art>) {
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    // the drawing is 420 wide, with the beacon at (250, 20)
    let tower = Rect::from_min_size(Pos2::new(rect.right() - 420.0, rect.top()), egui::vec2(420.0, HEAD));
    let beacon = tower.min + egui::vec2(250.0, 20.0);
    const STEP: f32 = 34.0;
    let rings = ((beacon.x - rect.left()).hypot(HEAD) / STEP).ceil() as usize;
    for i in (0..=rings).rev() {
        painter.circle_filled(beacon, 22.0 + i as f32 * STEP, [SIGNAL, MID, PALE, MID][i % 4]);
    }
    // the skyline: the same blocks each time, however wide the window is
    for (color, base, vary, width, seed) in [(SKYLINE, 9.0, 14, 34.0, 7usize), (LEAF, 5.0, 8, 27.0, 3)] {
        let mut x = rect.right();
        let mut i = seed;
        while x > rect.left() {
            let w = width + (i * 13 % 23) as f32;
            let h = base + (i * i * 5 % vary) as f32;
            painter.rect_filled(Rect::from_min_max(Pos2::new(x - w, rect.bottom() - h), Pos2::new(x + 0.5, rect.bottom())), 0.0, color);
            x -= w;
            i += 1;
        }
    }
    if let Some(art) = art {
        egui::Image::new(&art.tower).paint_at(ui, tower);
        let size = art.name.resolution_vec2();
        let high = 54.0;
        let name = Rect::from_min_size(Pos2::new(rect.left() + 14.0, rect.center().y - high / 2.0 - 4.0), egui::vec2(size.x * high / size.y, high));
        egui::Image::new(&art.name).paint_at(ui, name);
    }
}

/// A radio dial under the tabs, with its needle at `at`.
pub fn dial(ui: &egui::Ui, rect: Rect, at: f32) {
    let painter = ui.painter();
    let mut x = rect.left() + 18.0;
    let mut i = 0;
    while x < rect.right() - 12.0 {
        let h = if i % 10 == 0 { 9.0 } else if i % 5 == 0 { 6.5 } else { 4.0 };
        painter.vline(x.round() + 0.5, rect.bottom() - h..=rect.bottom(), Stroke::new(1.0, if i % 10 == 0 { DIM } else { EDGE }));
        x += 10.0;
        i += 1;
    }
    let needle = Rect::from_center_size(Pos2::new(at, rect.center().y), egui::vec2(4.0, rect.height()));
    painter.rect_filled(needle.expand(2.0), 3.0, PANEL);
    painter.rect_filled(needle, 2.0, YELLOW);
}

/// A button that stands out: dark type on `fill`, on a hard shadow like the name's outline.
fn stamped(ui: &mut egui::Ui, text: &str, size: f32, fill: Color32, pad: egui::Vec2, enabled: bool) -> Response {
    let ink = if enabled { MAST } else { DIM };
    let words = ui.painter().layout_no_wrap(text.to_string(), narrow(size), ink);
    let (all, r) = ui.allocate_exact_size(words.size() + pad * 2.0 + egui::vec2(0.0, 3.0), if enabled { Sense::click() } else { Sense::hover() });
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, text));
    let down = r.is_pointer_button_down_on();
    let face = Rect::from_min_size(all.min + egui::vec2(0.0, if down { 3.0 } else { 0.0 }), all.size() - egui::vec2(0.0, 3.0));
    if enabled {
        ui.painter().rect_filled(face.translate(egui::vec2(0.0, if down { 0.0 } else { 3.0 })), 9.0, SHADOW);
        ui.painter().rect_filled(face, 9.0, fill);
        if r.hovered() || r.has_focus() { ui.painter().rect_stroke(face, 9.0, Stroke::new(2.0, TEXT), StrokeKind::Inside); }
    } else {
        ui.painter().rect(face, 9.0, STRIPE, Stroke::new(1.0, EDGE), StrokeKind::Inside);
    }
    ui.painter().galley(face.center() - words.size() / 2.0, words, ink);
    r
}

/// The one button that saves.
pub fn main_button(ui: &mut egui::Ui, text: &str) -> Response { stamped(ui, text, 23.0, YELLOW, egui::vec2(46.0, 5.0), true) }
/// The next step on a tab.
pub fn step_button(ui: &mut egui::Ui, text: &str, enabled: bool) -> Response { stamped(ui, text, 17.0, SIGNAL, egui::vec2(14.0, 3.0), enabled) }

/// A tick box that turns pink when it is ticked.
pub fn tick(ui: &mut egui::Ui, on: &mut bool, label: &str) -> Response {
    ui.scope(|ui| {
        if *on {
            let w = &mut ui.visuals_mut().widgets;
            for state in [&mut w.inactive, &mut w.hovered, &mut w.active] {
                state.bg_fill = SIGNAL;
                state.fg_stroke = Stroke::new(2.5, MAST);
            }
        }
        ui.checkbox(on, RichText::new(label).color(TEXT))
    }).inner
}

pub fn title(text: &str) -> RichText { RichText::new(text).font(narrow(23.0)).color(MID) }

/// The picture on the window and the taskbar.
pub fn window_icon() -> egui::IconData { eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")).unwrap_or_default() }

pub fn apply(ctx: &egui::Context) {
    // egui's own fonts stay behind these, for letters they do not have
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert("barlow".into(), Arc::new(FontData::from_static(include_bytes!("../assets/Barlow-Medium.ttf"))));
    fonts.font_data.insert("saira".into(), Arc::new(FontData::from_static(include_bytes!("../assets/SairaCondensed-SemiBold.ttf"))));
    let mut body = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    body.insert(0, "barlow".into());
    let mut thin = body.clone();
    thin.insert(0, "saira".into());
    fonts.families.insert(FontFamily::Proportional, body);
    fonts.families.insert(FontFamily::Name("narrow".into()), thin);
    ctx.set_fonts(fonts);

    let mut v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = BG;
    v.window_stroke = Stroke::new(1.0, EDGE);
    v.extreme_bg_color = SHADOW;
    v.faint_bg_color = STRIPE;
    v.weak_text_color = Some(DIM);
    v.hyperlink_color = YELLOW;
    v.selection.bg_fill = SKYLINE;
    v.selection.stroke = Stroke::new(1.5, SIGNAL);
    let w = &mut v.widgets;
    for (state, fill, line) in [(&mut w.inactive, LEAF, EDGE), (&mut w.hovered, SKYLINE, MID), (&mut w.active, SKYLINE, YELLOW), (&mut w.open, LEAF, MID)] {
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
        state.bg_stroke = Stroke::new(1.0, line);
        state.fg_stroke = Stroke::new(1.5, TEXT);
        state.corner_radius = CornerRadius::same(7);
        state.expansion = 0.0;
    }
    w.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
    w.noninteractive.bg_stroke = Stroke::new(1.0, EDGE);
    ctx.set_theme(egui::Theme::Dark);
    ctx.set_visuals_of(egui::Theme::Dark, v);
    ctx.all_styles_mut(|s| {
        s.spacing.item_spacing = egui::vec2(10.0, 8.0);
        s.spacing.interact_size.y = 26.0;
        s.spacing.button_padding = egui::vec2(11.0, 4.0);
        s.text_styles.insert(TextStyle::Body, FontId::proportional(14.5));
        s.text_styles.insert(TextStyle::Button, FontId::proportional(14.5));
        s.text_styles.insert(TextStyle::Small, FontId::proportional(12.0));
    });
}
