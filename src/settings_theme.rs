//! Look and feel of the settings window: a deep wine dashboard with coral accents.
//! Colours, fonts and the custom widgets (cards, toggles, segment bars, rings and
//! the mouse drawings) live here so the pages stay readable.

use eframe::egui::{
    self, pos2, vec2, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily,
    FontId, Mesh, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui,
};
use std::sync::Arc;

// ---------------------------------------------------------------- palette

pub const BG: Color32 = Color32::from_rgb(40, 17, 24);
pub const RAIL: Color32 = Color32::from_rgb(30, 12, 18);
pub const CARD: Color32 = Color32::from_rgb(61, 27, 36);
pub const CARD_HI: Color32 = Color32::from_rgb(78, 35, 46);
pub const LINE: Color32 = Color32::from_rgb(98, 48, 60);
pub const ACCENT: Color32 = Color32::from_rgb(236, 78, 94);
pub const PEACH: Color32 = Color32::from_rgb(255, 150, 122);
pub const TEXT: Color32 = Color32::from_rgb(252, 238, 240);
pub const MUTED: Color32 = Color32::from_rgb(196, 156, 164);
pub const DIM: Color32 = Color32::from_rgb(146, 104, 114);
pub const GOOD: Color32 = Color32::from_rgb(112, 226, 166);

/// Hero gradient (left to right).
pub const HERO_A: Color32 = Color32::from_rgb(226, 82, 92);
pub const HERO_B: Color32 = Color32::from_rgb(120, 34, 56);

// ---------------------------------------------------------------- fonts

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}
pub fn black(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("black".into()))
}
pub fn semi(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semi".into()))
}
pub fn body(size: f32) -> FontId {
    FontId::proportional(size)
}

/// Use Segoe UI from Windows when it is there, egui's built-in font otherwise.
pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let fallback = fonts.families[&FontFamily::Proportional].clone();
    let read = |file: &str| std::fs::read(format!("C:\\Windows\\Fonts\\{file}")).ok();

    if let Some(bytes) = read("segoeui.ttf") {
        fonts
            .font_data
            .insert("ui".into(), Arc::new(FontData::from_owned(bytes)));
        fonts
            .families
            .get_mut(&FontFamily::Proportional)
            .unwrap()
            .insert(0, "ui".into());
    }
    for (name, file) in [
        ("semi", "seguisb.ttf"),
        ("bold", "segoeuib.ttf"),
        ("black", "seguibl.ttf"),
    ] {
        let mut family = fallback.clone();
        if let Some(bytes) = read(file) {
            fonts
                .font_data
                .insert(name.into(), Arc::new(FontData::from_owned(bytes)));
            family.insert(0, name.into());
        }
        fonts.families.insert(FontFamily::Name(name.into()), family);
    }
    ctx.set_fonts(fonts);
}

// ---------------------------------------------------------------- base style

pub fn install_style(ctx: &egui::Context) {
    ctx.all_styles_mut(|style| {
        let v = &mut style.visuals;
        *v = egui::Visuals::dark();
        v.panel_fill = BG;
        v.window_fill = CARD;
        v.window_stroke = Stroke::new(1.0, LINE);
        v.window_corner_radius = CornerRadius::same(14);
        v.menu_corner_radius = CornerRadius::same(12);
        v.extreme_bg_color = RAIL;
        v.faint_bg_color = CARD_HI;
        v.override_text_color = Some(TEXT);
        v.weak_text_color = Some(MUTED);
        v.hyperlink_color = PEACH;
        v.selection.bg_fill = ACCENT;
        v.selection.stroke = Stroke::new(1.0, TEXT);
        v.slider_trailing_fill = true;
        v.popup_shadow = egui::Shadow {
            offset: [0, 8],
            blur: 24,
            spread: 0,
            color: Color32::from_black_alpha(120),
        };

        let w = &mut v.widgets;
        for (state, fill) in [
            (&mut w.noninteractive, CARD),
            (&mut w.inactive, CARD_HI),
            (&mut w.hovered, Color32::from_rgb(96, 42, 55)),
            (&mut w.active, Color32::from_rgb(112, 48, 62)),
            (&mut w.open, Color32::from_rgb(96, 42, 55)),
        ] {
            state.bg_fill = fill;
            state.weak_bg_fill = fill;
            state.corner_radius = CornerRadius::same(10);
            state.bg_stroke = Stroke::NONE;
            state.fg_stroke = Stroke::new(1.5, TEXT);
            state.expansion = 0.0;
        }
        w.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
        w.noninteractive.fg_stroke = Stroke::new(1.0, MUTED);
        w.hovered.bg_stroke = Stroke::new(1.0, ACCENT.gamma_multiply(0.6));

        let s = &mut style.spacing;
        s.item_spacing = vec2(10.0, 10.0);
        s.button_padding = vec2(14.0, 7.0);
        s.interact_size.y = 30.0;
        s.slider_width = 240.0;
        s.slider_rail_height = 6.0;
        s.combo_height = 300.0;

        style.text_styles.insert(egui::TextStyle::Body, body(14.5));
        style.text_styles.insert(egui::TextStyle::Button, semi(14.0));
        style.text_styles.insert(egui::TextStyle::Small, body(12.0));
        style.text_styles.insert(egui::TextStyle::Heading, black(24.0));
    });
}

// ---------------------------------------------------------------- helpers

pub fn rgba(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()), l(a.a(), b.a()))
}

/// Outline of a rounded rectangle, clockwise.
fn rounded_outline(rect: Rect, r: f32) -> Vec<Pos2> {
    let r = r.min(rect.width() / 2.0).min(rect.height() / 2.0);
    let corners = [
        (pos2(rect.right() - r, rect.top() + r), -90.0f32),
        (pos2(rect.right() - r, rect.bottom() - r), 0.0),
        (pos2(rect.left() + r, rect.bottom() - r), 90.0),
        (pos2(rect.left() + r, rect.top() + r), 180.0),
    ];
    let mut pts = Vec::with_capacity(4 * 9);
    for (c, start) in corners {
        for i in 0..=8 {
            let a = (start + 90.0 * i as f32 / 8.0).to_radians();
            pts.push(c + vec2(a.cos(), a.sin()) * r);
        }
    }
    pts
}

/// Rounded rectangle with a left-to-right gradient.
pub fn gradient_rect(painter: &egui::Painter, rect: Rect, radius: f32, left: Color32, right: Color32) {
    let color_at = |p: Pos2| mix(left, right, (p.x - rect.left()) / rect.width());
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.center(), color_at(rect.center()));
    let outline = rounded_outline(rect, radius);
    for p in &outline {
        mesh.colored_vertex(*p, color_at(*p));
    }
    let n = outline.len() as u32;
    for i in 0..n {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    painter.add(Shape::mesh(mesh));
}

/// Soft round glow (a few stacked translucent circles).
pub fn glow(painter: &egui::Painter, center: Pos2, radius: f32, color: Color32) {
    for i in 0..6 {
        let t = i as f32 / 6.0;
        painter.circle_filled(center, radius * (1.0 - t * 0.6), rgba(color, (10.0 + t * 14.0) as u8));
    }
}

// ---------------------------------------------------------------- containers

/// A rounded card with an optional title.
pub fn card<R>(ui: &mut Ui, title: Option<&str>, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::new()
        .fill(CARD)
        .corner_radius(CornerRadius::same(20))
        .inner_margin(egui::Margin::same(18))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
            if let Some(t) = title {
                ui.label(egui::RichText::new(t).font(bold(16.0)).color(TEXT));
                ui.add_space(4.0);
            }
            add(ui)
            })
            .inner
        })
        .inner
}

pub fn hint(ui: &mut Ui, text: &str) {
    ui.label(egui::RichText::new(text).font(body(12.5)).color(DIM));
}

pub fn label_muted(ui: &mut Ui, text: &str) {
    ui.label(egui::RichText::new(text).font(semi(13.0)).color(MUTED));
}

// ---------------------------------------------------------------- widgets

/// Pill button. Primary = coral fill, otherwise a quiet outline.
pub fn pill(ui: &mut Ui, text: &str, primary: bool, enabled: bool) -> Response {
    let (fill, color, stroke) = if primary {
        (ACCENT, Color32::WHITE, Stroke::NONE)
    } else {
        (CARD_HI, TEXT, Stroke::new(1.0, LINE))
    };
    let btn = egui::Button::new(egui::RichText::new(text).font(semi(14.0)).color(color))
        .fill(fill)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(255))
        .min_size(vec2(0.0, 34.0));
    ui.add_enabled(enabled, btn)
}

/// Small rounded tag, e.g. "ACTIVE".
pub fn tag(ui: &mut Ui, text: &str, fill: Color32, color: Color32) {
    egui::Frame::new()
        .fill(fill)
        .corner_radius(CornerRadius::same(255))
        .inner_margin(egui::Margin::symmetric(10, 3))
        .show(ui, |ui| {
            ui.label(egui::RichText::new(text).font(bold(11.5)).color(color));
        });
}

/// Status pill with a coloured dot (painted, so it sizes to its text).
pub fn status_pill(ui: &mut Ui, text: &str, on: bool) {
    let galley = ui.painter().layout_no_wrap(text.to_string(), semi(13.0), TEXT);
    let size = vec2(galley.size().x + 44.0, 34.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(255), CARD);
    let dot = pos2(rect.left() + 18.0, rect.center().y);
    if on {
        p.circle_filled(dot, 8.0, rgba(GOOD, 45));
    }
    p.circle_filled(dot, 4.0, if on { GOOD } else { DIM });
    p.galley(pos2(dot.x + 12.0, rect.center().y - galley.size().y / 2.0), galley, TEXT);
}

/// iOS style switch with a label on the right. Returns true when changed.
pub fn toggle(ui: &mut Ui, on: &mut bool, text: &str) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        let size = vec2(44.0, 24.0);
        let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
        if resp.clicked() {
            *on = !*on;
            changed = true;
        }
        let t = ui.ctx().animate_bool(resp.id, *on);
        let p = ui.painter();
        let track = mix(LINE, ACCENT, t);
        p.rect_filled(rect, CornerRadius::same(255), track);
        if resp.hovered() {
            p.rect_stroke(rect, CornerRadius::same(255), Stroke::new(1.0, rgba(TEXT, 60)), StrokeKind::Outside);
        }
        let x = egui::lerp(rect.left() + 12.0..=rect.right() - 12.0, t);
        p.circle_filled(pos2(x, rect.center().y + 1.0), 9.0, Color32::from_black_alpha(60));
        p.circle_filled(pos2(x, rect.center().y), 9.0, Color32::WHITE);
        let label = ui.add(
            egui::Label::new(egui::RichText::new(text).font(semi(14.0)).color(TEXT))
                .sense(Sense::click()),
        );
        if label.clicked() {
            *on = !*on;
            changed = true;
        }
    });
    changed
}

/// A row of segments (1..=max) you can click or drag across, like a volume bar.
pub fn segments(ui: &mut Ui, value: &mut u8, max: u8, from: Color32, to: Color32) -> Response {
    let w = ui.available_width().min(420.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 26.0), Sense::click_and_drag());
    let gap = 4.0;
    let seg_w = (w - gap * (max as f32 - 1.0)) / max as f32;
    if let Some(pos) = resp.interact_pointer_pos() {
        let i = ((pos.x - rect.left()) / (seg_w + gap)).floor() as i32 + 1;
        *value = i.clamp(1, max as i32) as u8;
    }
    let hover_i = resp
        .hover_pos()
        .map(|p| ((p.x - rect.left()) / (seg_w + gap)).floor() as i32 + 1);
    let p = ui.painter();
    for i in 1..=max {
        let x = rect.left() + (i as f32 - 1.0) * (seg_w + gap);
        // Bars grow a little taller to the right.
        let h = 12.0 + 14.0 * (i as f32 / max as f32);
        let r = Rect::from_min_max(pos2(x, rect.bottom() - h), pos2(x + seg_w, rect.bottom()));
        let filled = i <= *value;
        let mut c = if filled {
            mix(from, to, i as f32 / max as f32)
        } else {
            LINE
        };
        if hover_i == Some(i as i32) {
            c = mix(c, Color32::WHITE, 0.25);
        }
        p.rect_filled(r, CornerRadius::same(3), c);
    }
    resp
}

/// Ring gauge (like a stats donut): `frac` of the ring filled with a gradient.
pub fn ring(painter: &egui::Painter, center: Pos2, radius: f32, width: f32, frac: f32, from: Color32, to: Color32) {
    painter.circle_stroke(center, radius, Stroke::new(width, LINE));
    let steps = 90;
    let filled = (steps as f32 * frac.clamp(0.0, 1.0)).round() as usize;
    let start = -90.0f32;
    for i in 0..filled {
        let a0 = (start + 360.0 * i as f32 / steps as f32).to_radians();
        let a1 = (start + 360.0 * (i as f32 + 1.05) / steps as f32).to_radians();
        let c = mix(from, to, i as f32 / steps as f32);
        painter.line_segment(
            [
                center + vec2(a0.cos(), a0.sin()) * radius,
                center + vec2(a1.cos(), a1.sin()) * radius,
            ],
            Stroke::new(width, c),
        );
    }
    if filled > 0 {
        // Round caps.
        let a = |i: f32| (start + 360.0 * i / steps as f32).to_radians();
        let s = center + vec2(a(0.0).cos(), a(0.0).sin()) * radius;
        let e = center + vec2(a(filled as f32).cos(), a(filled as f32).sin()) * radius;
        painter.circle_filled(s, width / 2.0, from);
        painter.circle_filled(e, width / 2.0, mix(from, to, filled as f32 / steps as f32));
    }
}

/// Rounded tile with initials, used as a profile "cover".
pub fn cover(painter: &egui::Painter, rect: Rect, name: &str) {
    const PAIRS: [(Color32, Color32); 5] = [
        (Color32::from_rgb(236, 78, 94), Color32::from_rgb(255, 160, 110)),
        (Color32::from_rgb(150, 70, 210), Color32::from_rgb(236, 90, 150)),
        (Color32::from_rgb(70, 120, 230), Color32::from_rgb(120, 210, 230)),
        (Color32::from_rgb(230, 130, 40), Color32::from_rgb(250, 210, 90)),
        (Color32::from_rgb(40, 170, 140), Color32::from_rgb(140, 230, 160)),
    ];
    let h = name.bytes().fold(7u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32));
    let (a, b) = PAIRS[(h % PAIRS.len() as u32) as usize];
    gradient_rect(painter, rect, 12.0, a, b);
    let initials: String = name
        .split_whitespace()
        .filter_map(|w| w.chars().next())
        .filter(|c| c.is_alphanumeric())
        .take(2)
        .collect::<String>()
        .to_uppercase();
    painter.text(rect.center(), Align2::CENTER_CENTER, initials, black(rect.height() * 0.36), Color32::WHITE);
}

/// Which part of the mouse drawing to light up.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MousePart {
    Back,
    Forward,
    Right,
    Wheel,
}

/// Top view of a 5-button mouse. `size` is the body height.
pub fn mouse_top(painter: &egui::Painter, center: Pos2, size: f32, lit: &[MousePart]) {
    let w = size * 0.6;
    let body = Rect::from_center_size(center, vec2(w, size));
    let r = w * 0.5;
    let on = |p: MousePart| lit.contains(&p);

    glow(painter, center, size * 0.55, ACCENT);
    // Shadow, then body.
    painter.rect_filled(body.translate(vec2(0.0, size * 0.04)), CornerRadius::same(r as u8), Color32::from_black_alpha(90));
    gradient_rect(painter, body, r, Color32::from_rgb(70, 30, 42), Color32::from_rgb(40, 16, 24));
    painter.rect_stroke(body, CornerRadius::same(r as u8), Stroke::new(1.5, rgba(PEACH, 90)), StrokeKind::Inside);

    // Button split.
    let split_y = body.top() + size * 0.42;
    let mid = body.center().x;
    painter.line_segment([pos2(mid, body.top() + 6.0), pos2(mid, split_y)], Stroke::new(1.5, rgba(TEXT, 60)));
    painter.line_segment(
        [pos2(body.left() + 8.0, split_y), pos2(body.right() - 8.0, split_y)],
        Stroke::new(1.5, rgba(TEXT, 40)),
    );
    if on(MousePart::Right) {
        let rb = Rect::from_min_max(pos2(mid + 2.0, body.top() + 4.0), pos2(body.right() - 4.0, split_y - 2.0));
        painter.rect_filled(rb, CornerRadius { nw: 2, ne: (r - 4.0) as u8, sw: 2, se: 2 }, rgba(ACCENT, 140));
    }

    // Wheel.
    let wheel = Rect::from_center_size(pos2(mid, body.top() + size * 0.2), vec2(w * 0.14, size * 0.16));
    painter.rect_filled(wheel, CornerRadius::same(255), if on(MousePart::Wheel) { ACCENT } else { Color32::from_rgb(30, 12, 18) });
    for i in 0..3 {
        let y = wheel.top() + wheel.height() * (0.3 + 0.2 * i as f32);
        painter.line_segment([pos2(wheel.left() + 2.0, y), pos2(wheel.right() - 2.0, y)], Stroke::new(1.0, rgba(TEXT, 50)));
    }

    // Side buttons on the left edge (forward is the one nearer the front).
    for (part, y) in [(MousePart::Forward, 0.46), (MousePart::Back, 0.62)] {
        let b = Rect::from_center_size(pos2(body.left() - 1.0, body.top() + size * y), vec2(size * 0.06, size * 0.12));
        let c = if on(part) { ACCENT } else { PEACH.gamma_multiply(0.55) };
        if on(part) {
            glow(painter, b.center(), size * 0.12, ACCENT);
        }
        painter.rect_filled(b, CornerRadius::same(255), c);
    }

    // Little status light.
    painter.circle_filled(pos2(mid, body.bottom() - size * 0.12), size * 0.018, PEACH);
}

/// Where the side buttons sit on `mouse_top`, for leader lines.
pub fn side_button_pos(center: Pos2, size: f32, part: MousePart) -> Pos2 {
    let body = Rect::from_center_size(center, vec2(size * 0.6, size));
    let y = if part == MousePart::Forward { 0.46 } else { 0.62 };
    pos2(body.left() - size * 0.03, body.top() + size * y)
}

// ---------------------------------------------------------------- rail icons

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Profiles,
    Mouse,
    General,
}

pub fn rail_button(ui: &mut Ui, icon: Icon, selected: bool, tip: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::click());
    let p = ui.painter();
    let c = rect.center();
    if selected {
        p.circle_filled(c, 21.0, ACCENT);
        glow(p, c, 30.0, ACCENT);
    } else if resp.hovered() {
        p.circle_filled(c, 21.0, CARD_HI);
    }
    let col = if selected { Color32::WHITE } else { MUTED };
    let st = Stroke::new(1.8, col);
    match icon {
        Icon::Profiles => {
            for (dx, dy) in [(-5.0, -5.0), (5.0, -5.0), (-5.0, 5.0), (5.0, 5.0)] {
                let r = Rect::from_center_size(c + vec2(dx, dy), vec2(7.0, 7.0));
                p.rect_stroke(r, CornerRadius::same(2), st, StrokeKind::Middle);
            }
        }
        Icon::Mouse => {
            let r = Rect::from_center_size(c, vec2(12.0, 18.0));
            p.rect_stroke(r, CornerRadius::same(6), st, StrokeKind::Middle);
            p.line_segment([c + vec2(0.0, -9.0), c + vec2(0.0, -3.0)], st);
        }
        Icon::General => {
            p.circle_stroke(c, 7.5, st);
            p.circle_filled(c, 2.5, col);
            for i in 0..6 {
                let a = (i as f32 * 60.0).to_radians();
                let d = vec2(a.cos(), a.sin());
                p.line_segment([c + d * 7.5, c + d * 10.5], st);
            }
        }
    }
    resp.on_hover_text(tip)
}

/// Coral slider with a white knob. `step` snaps the value.
pub fn slider(ui: &mut Ui, value: &mut u32, min: u32, max: u32, step: u32) -> Response {
    let w = ui.available_width().min(420.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 26.0), Sense::click_and_drag());
    let track = Rect::from_min_max(
        pos2(rect.left() + 10.0, rect.center().y - 3.0),
        pos2(rect.right() - 10.0, rect.center().y + 3.0),
    );
    if let Some(pos) = resp.interact_pointer_pos() {
        let t = ((pos.x - track.left()) / track.width()).clamp(0.0, 1.0);
        let raw = min as f32 + t * (max - min) as f32;
        let snapped = ((raw / step as f32).round() as u32 * step).clamp(min, max);
        *value = snapped;
    }
    let t = (*value - min) as f32 / (max - min) as f32;
    let x = egui::lerp(track.left()..=track.right(), t);
    let p = ui.painter();
    p.rect_filled(track, CornerRadius::same(255), LINE);
    if x > track.left() + 1.0 {
        let filled = Rect::from_min_max(track.min, pos2(x, track.max.y));
        gradient_rect(p, filled, 3.0, ACCENT, PEACH);
    }
    let k = pos2(x, rect.center().y);
    let hot = resp.hovered() || resp.dragged();
    if hot {
        p.circle_filled(k, 15.0, rgba(ACCENT, 50));
    }
    p.circle_filled(k + vec2(0.0, 1.5), 9.0, Color32::from_black_alpha(80));
    p.circle_filled(k, 9.0, Color32::WHITE);
    p.circle_filled(k, 3.5, ACCENT);
    resp
}
