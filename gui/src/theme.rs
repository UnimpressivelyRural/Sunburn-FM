// New in VI OpenWorld Radio, written by an AI (Claude).

//! The look of Sunburn FM's setup app: soft mast greens, paper-white text, signal pink only for what is picked or pressed
//! next, beacon yellow for Apply. The tabs sit on a radio dial whose needle sweeps from one to the next.
use eframe::egui::{self, vec2, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Mesh, Pos2, Rect, Response, RichText, Sense, Shape, Stroke, StrokeKind, TextStyle, Ui, Vec2};
use eframe::egui::text::{CCursor, CCursorRange};
use std::sync::Arc;

const fn rgb(c: u32) -> Color32 { Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8) }
const MAST: Color32 = rgb(0x0b2b26);
const SIGNAL: Color32 = rgb(0xff5d8f);
const MID: Color32 = rgb(0xff86aa);

pub const BG: Color32 = rgb(0x0c2621);
pub const PANEL: Color32 = rgb(0x0f2e28);
const DIAL: Color32 = rgb(0x0b2420);
const LINE: Color32 = rgb(0x1c4239);
const CARD: Color32 = rgb(0x11332c);
const FIELD: Color32 = rgb(0x081d19);
const EDGE: Color32 = rgb(0x2a5747);
const LEAF: Color32 = rgb(0x184338);
const TILE: Color32 = rgb(0x143a32);
const PICKED: Color32 = rgb(0x432339);
const SCALE: Color32 = rgb(0x6a9585);
const FINE: Color32 = rgb(0x36604f);
pub const YELLOW: Color32 = rgb(0xffe14d);
pub const TEXT: Color32 = rgb(0xfffdf2);
pub const DIM: Color32 = rgb(0x98bbad);
pub const GOOD: Color32 = rgb(0x8fe8b8);
pub const BAD: Color32 = MID;

pub const PICK: Color32 = SIGNAL;
/// The space left and right of everything.
pub const SIDE: f32 = 28.0;
pub const HEAD: f32 = 64.0;
pub const DIAL_HIGH: f32 = 62.0;
const ROUND: f32 = 4.0;

/// The narrow type of titles, tabs and Apply.
pub fn narrow(size: f32) -> FontId { FontId::new(size, FontFamily::Name("narrow".into())) }
pub fn strong(size: f32) -> FontId { FontId::new(size, FontFamily::Name("strong".into())) }
fn plain(size: f32) -> FontId { FontId::proportional(size) }

/// For pictures shown much smaller than they are.
pub const SMOOTH: egui::TextureOptions = egui::TextureOptions { mipmap_mode: Some(egui::TextureFilter::Linear), ..egui::TextureOptions::LINEAR };
/// The name, and the mast with its flamingo and palm. Three times the size they are shown at.
pub struct Art { name: egui::TextureHandle, tower: egui::TextureHandle }

impl Art {
    pub fn load(ctx: &egui::Context) -> Option<Art> {
        let texture = |name: &str, png: &[u8]| {
            let p = image::load_from_memory(png).ok()?.to_rgba8();
            let size = [p.width() as usize, p.height() as usize];
            Some(ctx.load_texture(name, egui::ColorImage::from_rgba_unmultiplied(size, p.as_raw()), SMOOTH))
        };
        Some(Art { name: texture("name", include_bytes!("../assets/name.png"))?, tower: texture("tower", include_bytes!("../assets/tower.png"))? })
    }
}

/// The name on the left, the mast and its flamingo in front of the sun on the right. Where the sun begins.
pub fn masthead(ui: &Ui, rect: Rect, art: Option<&Art>) -> f32 {
    let wide = 87.0;
    let sun = Rect::from_min_max(egui::pos2(rect.right() - SIDE - wide, rect.top()), egui::pos2(rect.right() - SIDE, rect.bottom()));
    let Some(art) = art else { return sun.left() };
    let size = art.name.resolution_vec2();
    let high = 32.0;
    egui::Image::new(&art.name).paint_at(ui, Rect::from_min_size(egui::pos2(rect.left() + SIDE, rect.center().y - high / 2.0), vec2(size.x * high / size.y, high)));
    ui.painter().with_clip_rect(sun).circle_filled(egui::pos2(sun.center().x, rect.top() + 47.5), 39.5, MID);
    // of the drawing (1260 x 288), only the mast and the flamingo
    let part = Rect::from_min_max(egui::pos2(0.475, 0.0), egui::pos2(0.475 + wide / (HEAD * 4.375), 1.0));
    egui::Image::new(&art.tower).uv(part).paint_at(ui, sun);
    sun.left()
}

/// Colour in the middle of `rect`, nothing at its edge.
fn glow(painter: &egui::Painter, rect: Rect, color: Color32) {
    let mut m = Mesh::default();
    const RING: u32 = 48;
    // three steps: a straight fade to nothing shows its edge
    m.colored_vertex(rect.center(), color);
    for (r, k) in [(0.35, 0.62), (0.7, 0.2), (1.0, 0.0)] {
        for i in 0..RING {
            let a = i as f32 / RING as f32 * std::f32::consts::TAU;
            m.colored_vertex(rect.center() + vec2(a.cos(), a.sin()) * rect.size() / 2.0 * r, color.gamma_multiply(k));
        }
    }
    for i in 0..RING {
        let j = (i + 1) % RING;
        m.add_triangle(0, 1 + i, 1 + j);
        for ring in 0..2 {
            let (a, b) = (1 + ring * RING, 1 + (ring + 1) * RING);
            m.add_triangle(a + i, b + i, b + j);
            m.add_triangle(a + i, b + j, a + j);
        }
    }
    painter.add(Shape::mesh(m));
}

/// Where the needle is, in tabs: it eases to the picked one and stops there, without passing it.
pub struct Needle { at: f32, speed: f32 }

impl Needle {
    pub fn new(at: usize) -> Needle { Needle { at: at as f32, speed: 0.0 } }
    /// `dt` seconds on. True while it moves.
    pub fn go(&mut self, to: usize, dt: f32) -> bool {
        // a spring damped just enough never to swing past
        const PULL: f32 = 8.5;
        let to = to as f32;
        let steps = 8;
        let h = dt.min(0.05) / steps as f32;
        for _ in 0..steps {
            self.speed += (PULL * PULL * (to - self.at) - 2.0 * PULL * self.speed) * h;
            self.at += self.speed * h;
        }
        let moving = (to - self.at).abs() > 0.0005 || self.speed.abs() > 0.005;
        if !moving { *self = Needle { at: to, speed: 0.0 }; }
        moving
    }
}

/// The tabs on a radio dial: the needle goes to the picked one, and the scale and the knob move the same way with it.
/// The one clicked.
pub fn dial(ui: &mut Ui, rect: Rect, names: &[&str], now: usize, needle: &Needle) -> Option<usize> {
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    painter.rect_filled(rect, 0.0, DIAL);
    for y in [rect.top() + 0.5, rect.bottom() - 0.5] { painter.hline(rect.x_range(), y, Stroke::new(1.0, LINE)); }
    let step = (rect.width() - 200.0) / 4.0;
    let first = rect.left() + step * 0.6;
    let end = rect.right() - 165.0;
    let x = first + needle.at * step;
    glow(&painter, Rect::from_center_size(egui::pos2(x, rect.center().y), vec2(260.0, 72.0)), SIGNAL.gamma_multiply(0.27));
    // the marks: ten to a tab. They roll half a tab for each, so they line up again wherever the needle stops
    let mark = step / 10.0;
    let roll = needle.at * step / 2.0;
    // small ones that move by near half their distance in a frame seem to run backwards: they fade out before that
    let calm = 1.0 - ((needle.speed.abs() * 5.0 / 60.0 - 0.2) / 0.2).clamp(0.0, 1.0);
    let mut k = ((rect.left() - first - roll) / mark).ceil() as i32;
    loop {
        let at = first + k as f32 * mark + roll;
        if at > end { break; }
        let big = k.rem_euclid(5) == 0;
        painter.vline(at, rect.bottom() - 14.0..=rect.bottom() - if big { 1.0 } else { 7.0 }, Stroke::new(1.0, if big { SCALE } else { FINE.gamma_multiply(calm) }));
        k += 1;
    }
    glow(&painter, Rect::from_center_size(egui::pos2(x, rect.bottom() - 9.0), vec2(20.0, 34.0)), SIGNAL.gamma_multiply(0.6));
    painter.rect_filled(Rect::from_min_max(egui::pos2(x - 1.5, rect.bottom() - 19.0), egui::pos2(x + 1.5, rect.bottom() - 1.0)), 1.5, SIGNAL);
    let mut hit = None;
    for (i, name) in names.iter().enumerate() {
        let place = Rect::from_center_size(egui::pos2(first + i as f32 * step, rect.top() + 25.0), vec2(170.0, 48.0));
        let r = ui.interact(place, ui.scope_id().with(("tab", i)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, i == now, *name));
        let near = 1.0 - (needle.at - i as f32).abs().min(1.0);
        let color = if r.hovered() || r.has_focus() { TEXT } else { DIM.lerp_to_gamma(TEXT, near) };
        let words = spaced(ui, name, 19.0, 1.5, color);
        painter.galley(place.center() - words.size() / 2.0, words, color);
        if r.has_focus() { painter.rect_stroke(place.shrink2(vec2(12.0, 8.0)), ROUND, Stroke::new(1.0, MID), StrokeKind::Inside); }
        if r.clicked() { hit = Some(i); }
    }
    knob(&painter, egui::pos2(rect.right() - 112.0, rect.center().y), needle.at * 60.0 - 90.0);
    hit
}

fn knob(painter: &egui::Painter, c: Pos2, degrees: f32) {
    let way = |d: f32| { let a = (d - 90.0).to_radians(); vec2(a.cos(), a.sin()) };
    painter.circle_filled(c, 23.0, rgb(0x0a201c));
    for i in 0..18 { let w = way(degrees + i as f32 * 20.0 + 10.0); painter.line_segment([c + w * 16.5, c + w * 20.5], Stroke::new(1.5, SCALE)); }
    painter.circle_filled(c, 14.5, rgb(0x22564a));
    let w = way(degrees);
    painter.line_segment([c + w * 5.0, c + w * 12.0], Stroke::new(3.0, SIGNAL));
}

/// Narrow capitals with some air between them.
fn spaced(ui: &Ui, text: &str, size: f32, air: f32, color: Color32) -> Arc<egui::Galley> {
    let format = egui::TextFormat { font_id: narrow(size), color, extra_letter_spacing: air, ..Default::default() };
    ui.painter().layout_job(egui::text::LayoutJob::single_section(text.to_uppercase(), format))
}

fn cross(painter: &egui::Painter, c: Pos2, d: f32, stroke: Stroke) {
    for s in [1.0, -1.0] { painter.line_segment([c + vec2(-d, -d * s), c + vec2(d, d * s)], stroke); }
}
fn check(painter: &egui::Painter, c: Pos2, size: f32, stroke: Stroke) {
    painter.add(Shape::line(vec![c + vec2(-0.32, 0.03) * size, c + vec2(-0.1, 0.25) * size, c + vec2(0.34, -0.22) * size], stroke));
}

/// A button that stands out, in dark type on `fill`.
fn filled(ui: &mut Ui, text: &str, font: FontId, fill: Color32, pad: Vec2, high: f32, enabled: bool) -> Response {
    let ink = if enabled { MAST } else { DIM };
    let words = ui.painter().layout_no_wrap(text.to_string(), font, ink);
    let (rect, r) = ui.allocate_exact_size(vec2(words.size().x + pad.x * 2.0, high), if enabled { Sense::click() } else { Sense::hover() });
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, text));
    let fill = if !enabled { LEAF } else if r.is_pointer_button_down_on() { fill.lerp_to_gamma(MAST, 0.15) } else if r.hovered() { fill.lerp_to_gamma(Color32::WHITE, 0.25) } else { fill };
    ui.painter().rect_filled(rect, ROUND, fill);
    if r.has_focus() { ui.painter().rect_stroke(rect, ROUND, Stroke::new(2.0, TEXT), StrokeKind::Inside); }
    ui.painter().galley(rect.center() - words.size() / 2.0, words, ink);
    r
}
/// The one button that saves.
pub fn main_button(ui: &mut Ui, text: &str) -> Response { filled(ui, text, narrow(20.0), YELLOW, vec2(35.0, 0.0), 40.0, true) }
/// The next step on a tab.
pub fn step_button(ui: &mut Ui, text: &str, enabled: bool) -> Response { filled(ui, text, strong(14.5), SIGNAL, vec2(16.0, 0.0), 34.0, enabled) }

/// A tick box that turns pink when it is ticked. With `dim`, its label is quiet while it is not.
pub fn tick(ui: &mut Ui, on: &mut bool, label: &str, dim: bool) -> Response {
    let font = plain(15.0);
    let words = ui.painter().layout_no_wrap(label.to_string(), font, TEXT);
    let (rect, mut r) = ui.allocate_exact_size(vec2(36.0 + words.size().x, 26.0), Sense::click());
    if r.clicked() { *on = !*on; r.mark_changed(); }
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, *on, label));
    let near = r.hovered() || r.has_focus();
    let square = Rect::from_center_size(rect.left_center() + vec2(10.0, 0.0), Vec2::splat(20.0));
    if *on {
        ui.painter().rect_filled(square, ROUND, if near { MID } else { SIGNAL });
        check(ui.painter(), square.center(), 15.0, Stroke::new(2.2, MAST));
    } else { ui.painter().rect_stroke(square, ROUND, Stroke::new(1.5, if near { TEXT } else { DIM }), StrokeKind::Inside); }
    let color = if *on || near || !dim { TEXT } else { DIM };
    ui.painter().galley_with_override_text_color(egui::pos2(rect.left() + 36.0, rect.center().y - words.size().y / 2.0), words, color);
    r
}

/// A rocker with a lamp in it.
pub fn switch(ui: &mut Ui, on: &mut bool, name: &str) -> Response {
    let (rect, mut r) = ui.allocate_exact_size(vec2(46.0, 24.0), Sense::click());
    if r.clicked() { *on = !*on; r.mark_changed(); }
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, *on, name));
    let at = ui.ctx().animate_bool_responsive(r.id, *on);
    ui.painter().rect(rect, ROUND, FIELD, Stroke::new(1.0, if r.hovered() || r.has_focus() { TEXT } else { EDGE }), StrokeKind::Inside);
    let key = Rect::from_min_size(rect.min + vec2(3.0 + at * 18.0, 3.0), vec2(22.0, 18.0));
    if at > 0.0 { glow(ui.painter(), key.expand(11.0), SIGNAL.gamma_multiply(0.35 * at)); }
    ui.painter().rect_filled(key, 2.0, SCALE.lerp_to_gamma(SIGNAL, at));
    r
}

pub fn slider(ui: &mut Ui, value: &mut u32, range: std::ops::RangeInclusive<u32>) {
    // egui paints rail and handle in one colour: a handle of our own goes over its
    ui.visuals_mut().widgets.inactive.bg_fill = FIELD;
    ui.spacing_mut().slider_rail_height = 4.0;
    let (low, high) = (*range.start() as f32, *range.end() as f32);
    let r = ui.add(egui::Slider::new(value, range).show_value(false).trailing_fill(true).handle_shape(egui::style::HandleShape::Rect { aspect_ratio: 0.45 }));
    let edge = r.rect.height() / 2.5 * 0.45;
    let x = egui::lerp(r.rect.left() + edge..=r.rect.right() - edge, (*value as f32 - low) / (high - low));
    ui.painter().rect_filled(Rect::from_center_size(egui::pos2(x, r.rect.center().y), vec2(9.0, 20.0)), 2.0, if r.hovered() || r.dragged() || r.has_focus() { Color32::WHITE } else { TEXT });
}

/// A line under a row of a list; a picked or near one is lit from the left instead.
pub fn list_row(ui: &Ui, rect: Rect, picked: bool, near: bool) {
    if !picked { ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, LINE)); }
    if near && !picked { ui.painter().rect_filled(rect.with_max_y(rect.bottom() - 1.0), 0.0, LEAF.gamma_multiply(0.45)); }
    if picked { lit(ui, rect); }
}
pub fn lit(ui: &Ui, rect: Rect) {
    let mut m = Mesh::default();
    let (from, to) = (rgb(0x40223a), Color32::TRANSPARENT);
    let end = rect.left() + rect.width() * 0.85;
    for (x, y, c) in [(rect.left(), rect.top(), from), (end, rect.top(), to), (end, rect.bottom(), to), (rect.left(), rect.bottom(), from)] { m.colored_vertex(egui::pos2(x, y), c); }
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    ui.painter().add(Shape::mesh(m));
    ui.painter().rect_filled(rect.with_max_x(rect.left() + 3.0), 0.0, SIGNAL);
}

/// A station's logo, or a small mast for one that keeps the game's.
pub fn thumb(ui: &Ui, rect: Rect, picture: Option<&egui::TextureHandle>) {
    if let Some(t) = picture { egui::Image::new(egui::load::SizedTexture::from_handle(t)).corner_radius(ROUND).paint_at(ui, rect); return; }
    ui.painter().rect_filled(rect, ROUND, LEAF);
    let (c, u) = (rect.center() - vec2(0.0, rect.height() * 0.03), rect.width() / 30.0);
    let line = Stroke::new((1.2 * u).max(1.2), DIM);
    ui.painter().line_segment([c + vec2(0.0, 1.0 * u), c + vec2(0.0, 7.5 * u)], line);
    ui.painter().circle_filled(c, 1.6 * u, DIM);
    for r in [4.4, 7.8] {
        ui.painter().add(Shape::line((0..=24).map(|i| { let a = (140.0 + i as f32 * 260.0 / 24.0_f32).to_radians(); c + vec2(a.cos(), a.sin()) * r * u }).collect(), line));
    }
}

/// The small cross at the end of a row.
pub fn remove(ui: &mut Ui, rect: Rect, what: &str) -> bool {
    let r = ui.interact(rect, ui.scope_id().with("remove"), Sense::click()).on_hover_text(what);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, what));
    let near = r.hovered() || r.has_focus();
    if near { ui.painter().rect_filled(rect, ROUND, LEAF); }
    cross(ui.painter(), rect.center(), 4.0, Stroke::new(1.6, if near { TEXT } else { DIM }));
    r.clicked()
}

/// A text box filling `rect`, with the usual menu on a right click.
pub fn field(ui: &mut Ui, rect: Rect, text: &mut String, hint: &str, most: usize) -> Response {
    let id = ui.next_auto_id().with("box");
    let (focused, before) = (ui.memory(|m| m.has_focus(id)), selected(ui, id));
    let r = ui.put(rect, egui::TextEdit::singleline(text).hint_text(hint).char_limit(most).id(id).margin(egui::Margin::symmetric(11, 6)).align(Align2::LEFT_CENTER).min_size(rect.size()).desired_width(rect.width()));
    let everything = CCursorRange::two(CCursor::new(0), CCursor::new(text.chars().count()));
    // egui drops the selection on any press: a right click keeps it, or selects all in a box not in use yet
    if r.secondary_clicked() || r.is_pointer_button_down_on() && ui.input(|i| i.pointer.secondary_down()) {
        select(ui, id, if focused { before } else { Some(everything) });
        ui.ctx().request_repaint();
    }
    r.context_menu(|ui| {
        ui.set_min_width(130.0);
        let marked = before.is_some_and(|s| !s.is_empty());
        for (name, on, ask) in [
            ("Cut", marked, Some(egui::ViewportCommand::RequestCut)),
            ("Copy", marked, Some(egui::ViewportCommand::RequestCopy)),
            ("Paste", true, Some(egui::ViewportCommand::RequestPaste)),
            ("Select all", true, None),
        ] {
            if !ui.add_enabled(on, egui::Button::new(name)).clicked() { continue; }
            // the click took focus and selection from the box; what is asked for comes with the next frame
            ui.memory_mut(|m| m.request_focus(id));
            select(ui, id, if ask.is_some() { before } else { Some(everything) });
            if let Some(ask) = ask { ui.ctx().send_viewport_cmd(ask); }
            ui.close();
        }
    });
    r
}
fn selected(ui: &Ui, id: egui::Id) -> Option<CCursorRange> { egui::TextEdit::load_state(ui.ctx(), id)?.cursor.char_range() }
fn select(ui: &Ui, id: egui::Id, range: Option<CCursorRange>) {
    let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), id) else { return };
    state.cursor.set_char_range(range);
    state.store(ui.ctx(), id);
}

/// A tick and a line of good news, cut to `rect`.
pub fn found(ui: &mut Ui, rect: Rect, text: &str) {
    check(ui.painter(), rect.left_center() + vec2(6.0, 0.0), 12.0, Stroke::new(1.8, GOOD));
    note(ui, rect.with_min_x(rect.left() + 19.0), text, GOOD);
}
/// A line cut to `rect`; the pointer over it shows all of it.
pub fn note(ui: &mut Ui, rect: Rect, text: &str, color: Color32) {
    let mut at = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::left_to_right(egui::Align::Center)));
    at.add(egui::Label::new(RichText::new(text).size(13.5).color(color)).truncate());
}
/// Two lines beside a picture or a switch.
pub fn two_lines(ui: &Ui, at: Pos2, name: &str, small: &str, wide: f32) {
    let painter = ui.painter().with_clip_rect(Rect::from_min_size(at - vec2(0.0, 20.0), vec2(wide, 40.0)).intersect(ui.clip_rect()));
    painter.text(at - vec2(0.0, 8.5), Align2::LEFT_CENTER, name, strong(15.0), TEXT);
    painter.text(at + vec2(0.0, 10.0), Align2::LEFT_CENTER, small, plain(13.0), DIM);
}
/// Two sheets and "Copy link", ending at `at`.
pub fn copy_mark(ui: &Ui, at: Pos2) {
    let words = ui.painter().text(at, Align2::RIGHT_CENTER, "Copy link", strong(13.0), TEXT);
    let c = egui::pos2(words.left() - 13.0, at.y);
    for d in [vec2(-1.5, -1.5), vec2(1.5, 1.5)] { ui.painter().rect(Rect::from_center_size(c + d, Vec2::splat(8.0)), 1.0, rgb(0x2a2a30), Stroke::new(1.2, TEXT), StrokeKind::Middle); }
}

/// A raised box over the whole width.
pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::new().fill(CARD).stroke(Stroke::new(1.0, LINE)).corner_radius(ROUND).inner_margin(egui::Margin::symmetric(20, 17)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        add(ui)
    }).inner
}

const TAG_CROSS: f32 = 17.0;
pub fn tag_width(ui: &Ui, text: &str) -> f32 { ui.painter().layout_no_wrap(text.to_string(), plain(13.5), TEXT).size().x + 22.0 + TAG_CROSS }
/// A tag whose left end is at `at`, with a cross to take it off. Its right end, and whether it was clicked.
pub fn tag(ui: &Ui, at: Pos2, text: &str, id: egui::Id) -> (f32, bool) {
    let rect = Rect::from_min_size(at - vec2(0.0, 13.0), vec2(tag_width(ui, text), 26.0));
    let r = ui.interact(rect, id, Sense::click()).on_hover_text(format!("Take {text} off"));
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Take {text} off")));
    let near = r.hovered() || r.has_focus();
    ui.painter().rect(rect, 3.0, if near { LEAF } else { Color32::TRANSPARENT }, Stroke::new(1.0, if near { MID } else { rgb(0x35614f) }), StrokeKind::Inside);
    ui.painter().text(rect.left_center() + vec2(11.0, 0.0), Align2::LEFT_CENTER, text, plain(13.5), TEXT);
    cross(ui.painter(), rect.right_center() - vec2(14.0, 0.0), 3.3, Stroke::new(1.4, if near { TEXT } else { DIM }));
    (rect.right(), r.clicked())
}

/// One of a few, side by side; the one clicked.
pub fn choices(ui: &mut Ui, names: &[&str], now: usize) -> Option<usize> {
    let (all, _) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::hover());
    ui.painter().rect_filled(all, ROUND, FIELD);
    let all = all.shrink(3.0);
    let w = all.width() / names.len() as f32;
    let mut hit = None;
    for (k, name) in names.iter().enumerate() {
        let rect = Rect::from_min_size(all.min + vec2(k as f32 * w, 0.0), vec2(w, all.height()));
        let r = ui.interact(rect, ui.scope_id().with(("choice", k)), Sense::click());
        r.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, k == now, *name));
        let near = r.hovered() || r.has_focus();
        if k == now { ui.painter().rect_filled(rect, 2.0, SIGNAL); } else if near { ui.painter().rect_filled(rect, 2.0, LEAF); }
        if r.has_focus() { ui.painter().rect_stroke(rect, 2.0, Stroke::new(1.0, TEXT), StrokeKind::Inside); }
        ui.painter().text(rect.center(), Align2::CENTER_CENTER, name, if k == now { strong(14.0) } else { plain(14.0) }, if k == now { MAST } else { TEXT });
        if r.clicked() { hit = Some(k); }
    }
    hit
}

/// What was clicked in a tile.
pub enum Hit { None, All, One(usize) }
/// A genre with its stations in small print: lit and ticked when all of it is `on`, outlined with a dash when a part is.
pub fn tile(ui: &mut Ui, size: Vec2, name: &str, stations: &[&str], on: &[bool]) -> Hit {
    let (rect, r) = ui.allocate_exact_size(size, Sense::click());
    let (all, some) = (on.iter().all(|x| *x), on.contains(&true));
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, all, name));
    let line = if r.hovered() || r.has_focus() { TEXT } else if some { SIGNAL } else { LINE };
    ui.painter().rect(rect, ROUND, if all { PICKED } else { TILE }, Stroke::new(if some { 1.5 } else { 1.0 }, line), StrokeKind::Inside);
    if all {
        ui.painter().rect_filled(rect.with_max_y(rect.top() + 3.5), CornerRadius { nw: 4, ne: 4, sw: 0, se: 0 }, SIGNAL);
        check(ui.painter(), egui::pos2(rect.right() - 17.0, rect.top() + 17.0), 13.0, Stroke::new(2.0, SIGNAL));
    } else if some { ui.painter().rect_filled(Rect::from_center_size(egui::pos2(rect.right() - 16.0, rect.top() + 17.0), vec2(10.0, 2.5)), 1.0, SIGNAL); }
    ui.painter().text(egui::pos2(rect.left() + 11.0, rect.top() + 16.5), Align2::LEFT_CENTER, name, strong(14.0), TEXT);
    let mut hit = if r.clicked() { Hit::All } else { Hit::None };
    let mut x = rect.left() + 11.0;
    for (k, s) in stations.iter().enumerate() {
        // the short names are the ones on the dial; two have to fit side by side
        let s = if stations.len() > 1 { s.trim_start_matches("Radio ").trim_end_matches(" Classics").trim_end_matches(" FM") } else { s };
        let words = ui.painter().layout_no_wrap(s.to_string(), plain(12.0), TEXT);
        let at = Rect::from_min_size(egui::pos2(x, rect.top() + 27.0), words.size());
        let mut color = if on[k] { TEXT } else { DIM };
        if stations.len() > 1 {
            let one = ui.interact(at.expand2(vec2(3.0, 3.0)), r.id.with(k), Sense::click()).on_hover_text(format!("Only {}", stations[k]));
            one.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on[k], stations[k]));
            if one.hovered() || one.has_focus() { color = YELLOW; }
            if one.hovered() || one.has_focus() || (on[k] && !all) { ui.painter().hline(at.x_range(), at.bottom(), Stroke::new(1.0, color)); }
            if one.clicked() { hit = Hit::One(k); }
        }
        ui.painter().galley_with_override_text_color(at.min, words, color);
        x = at.right() + 9.0;
    }
    hit
}

pub fn title(text: &str) -> RichText { RichText::new(text.to_uppercase()).font(narrow(21.0)).extra_letter_spacing(1.2).color(TEXT) }
pub fn small(text: &str) -> RichText { RichText::new(text).size(13.5).color(DIM) }

/// The picture on the window and the taskbar.
pub fn window_icon() -> egui::IconData { eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")).unwrap_or_default() }

pub fn apply(ctx: &egui::Context) {
    // egui's own fonts stay behind these, for letters they do not have
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert("barlow".into(), Arc::new(FontData::from_static(include_bytes!("../assets/Barlow-Medium.ttf"))));
    fonts.font_data.insert("saira".into(), Arc::new(FontData::from_static(include_bytes!("../assets/SairaCondensed-SemiBold.ttf"))));
    fonts.font_data.insert("semibold".into(), Arc::new(FontData::from_static(include_bytes!("../assets/Barlow-SemiBold.ttf"))));
    let mut body = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    body.insert(0, "barlow".into());
    let mut thin = body.clone();
    thin.insert(0, "saira".into());
    fonts.families.insert(FontFamily::Proportional, body);
    fonts.families.insert(FontFamily::Name("narrow".into()), thin);
    let mut bold = fonts.families[&FontFamily::Proportional].clone();
    bold.insert(0, "semibold".into());
    fonts.families.insert(FontFamily::Name("strong".into()), bold);
    ctx.set_fonts(fonts);

    let mut v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = PANEL;
    v.window_stroke = Stroke::new(1.0, EDGE);
    v.extreme_bg_color = FIELD;
    v.faint_bg_color = CARD;
    v.weak_text_color = Some(DIM);
    v.hyperlink_color = YELLOW;
    v.selection.bg_fill = rgb(0x8a3558);
    v.selection.stroke = Stroke::new(1.5, SIGNAL);
    let w = &mut v.widgets;
    for (state, fill, line) in [(&mut w.inactive, LEAF, EDGE), (&mut w.hovered, rgb(0x20564a), MID), (&mut w.active, rgb(0x143a32), SIGNAL), (&mut w.open, LEAF, MID)] {
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
        state.bg_stroke = Stroke::new(1.0, line);
        state.fg_stroke = Stroke::new(1.5, TEXT);
        state.corner_radius = CornerRadius::same(ROUND as u8);
        state.expansion = 0.0;
    }
    w.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
    w.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
    ctx.set_theme(egui::Theme::Dark);
    ctx.set_visuals_of(egui::Theme::Dark, v);
    ctx.all_styles_mut(|s| {
        s.spacing.item_spacing = egui::vec2(10.0, 8.0);
        s.spacing.interact_size.y = 32.0;
        s.spacing.button_padding = egui::vec2(14.0, 6.0);
        s.text_styles.insert(TextStyle::Body, FontId::proportional(14.0));
        s.text_styles.insert(TextStyle::Button, FontId::proportional(14.0));
        s.text_styles.insert(TextStyle::Small, FontId::proportional(12.0));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_needle_settles_on_the_tab_without_passing_it() {
        for (from, to) in [(0usize, 1usize), (0, 3), (3, 0)] {
            let mut n = Needle::new(from);
            let (mut past, mut frames) = (0.0f32, 0);
            while n.go(to, 1.0 / 60.0) {
                past = past.max((n.at - to as f32) * (to as f32 - from as f32).signum());
                frames += 1;
                assert!(frames < 90, "still moving after 1.5 s");
            }
            assert_eq!(n.at, to as f32);
            assert!(past < 0.001, "{past}");
        }
    }
}
