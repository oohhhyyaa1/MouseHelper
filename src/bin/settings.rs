// MouseHelper settings window. Started on demand by the tray app, closed = memory freed.
#![cfg_attr(windows, windows_subsystem = "windows")]

use eframe::egui::{self, pos2, vec2, Align, Align2, Color32, Layout, RichText, Sense};
use mousehelper::config::{Action, ButtonMap, Config, Profile};
use mousehelper::device::{MouseId, MouseSettings, CLICK_FIX_MAX_MS};

#[path = "../settings_shot.rs"]
mod shot;
#[path = "../settings_theme.rs"]
mod theme;

use theme::*;

fn main() -> eframe::Result {
    #[cfg(windows)]
    {
        use windows::core::w;
        use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
        use windows::Win32::System::Threading::CreateMutexW;
        // Only one settings window at a time.
        let _guard = unsafe { CreateMutexW(None, true, w!("Local\\MouseHelperSettings")) };
        if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
            return Ok(());
        }
        run()
    }
    #[cfg(not(windows))]
    run()
}

fn run() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("MouseHelper")
            .with_inner_size(if std::env::var_os("MOUSEHELPER_TALL").is_some() {
                [1180.0, 1180.0]
            } else {
                [1180.0, 760.0]
            })
            .with_min_inner_size([980.0, 640.0]),
        ..Default::default()
    };
    eframe::run_native(
        "MouseHelper",
        options,
        Box::new(|cc| {
            install_fonts(&cc.egui_ctx);
            install_style(&cc.egui_ctx);
            if std::env::var_os("MOUSEHELPER_TALL").is_some() {
                cc.egui_ctx.set_zoom_factor(0.62);
            }
            Ok(Box::new(SettingsApp::new()))
        }),
    )
}

// ---------------------------------------------------------------- state

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Profile,
    Mouse,
    General,
}

struct SettingsApp {
    cfg: Config,
    saved: Config,
    selected: usize,
    page: Page,
    /// Connected external mice (USB id and product name).
    mice: Vec<(MouseId, String)>,
    status: String,
    /// Side button the pointer is over, so the mouse drawing can light it up.
    lit: Vec<MousePart>,
    shot: Option<shot::Shot>,
}

fn detect_mice() -> Vec<(MouseId, String)> {
    #[cfg(windows)]
    {
        mousehelper::win::external_mice()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

fn tray_running() -> bool {
    #[cfg(windows)]
    {
        mousehelper::win::tray_running()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

fn greeting() -> &'static str {
    #[cfg(windows)]
    let h = mousehelper::win::local_hour();
    #[cfg(not(windows))]
    let h = 12;
    match h {
        5..=11 => "Good morning",
        12..=17 => "Good afternoon",
        _ => "Good evening",
    }
}

impl SettingsApp {
    fn new() -> Self {
        let cfg = Config::load();
        let mut selected = cfg.active;
        let mut page = Page::Profile;
        match shot::Shot::page() {
            Some(Some(i)) => selected = i.min(cfg.profiles.len() - 1),
            Some(None) => page = Page::Mouse,
            None => {}
        }
        if std::env::var("MOUSEHELPER_PAGE").as_deref() == Ok("general") {
            page = Page::General;
        }
        SettingsApp {
            saved: cfg.clone(),
            cfg,
            selected,
            page,
            mice: detect_mice(),
            status: String::new(),
            lit: Vec::new(),
            shot: shot::Shot::from_env(),
        }
    }

    fn dirty(&self) -> bool {
        self.cfg != self.saved
    }

    fn save(&mut self) {
        self.cfg.sanitize();
        match self.cfg.save() {
            Ok(()) => {
                self.saved = self.cfg.clone();
                self.status = if tray_running() {
                    #[cfg(windows)]
                    mousehelper::win::notify_tray_reload();
                    "Saved and applied".to_string()
                } else {
                    "Saved. Start mousehelper.exe to use it".to_string()
                };
            }
            Err(e) => self.status = format!("Could not save: {e}"),
        }
    }
}

fn summary(p: &Profile) -> String {
    format!(
        "Speed {}  ·  Aim {}  ·  {}",
        p.pointer_speed,
        if p.ads_enabled {
            p.ads_speed.to_string()
        } else {
            "off".to_string()
        },
        if p.enhance_precision { "Accel on" } else { "Raw feel" }
    )
}

// ---------------------------------------------------------------- left rail

fn rail(app: &mut SettingsApp, ui: &mut egui::Ui) {
    ui.add_space(18.0);
    ui.vertical_centered(|ui| {
        // Logo tile.
        let (r, _) = ui.allocate_exact_size(vec2(42.0, 42.0), Sense::hover());
        gradient_rect(ui.painter(), r, 12.0, ACCENT, PEACH);
        ui.painter()
            .text(r.center(), Align2::CENTER_CENTER, "M", black(22.0), Color32::WHITE);
        ui.add_space(26.0);

        for (icon, page, tip) in [
            (Icon::Profiles, Page::Profile, "Profiles"),
            (Icon::Mouse, Page::Mouse, "Your mouse"),
            (Icon::General, Page::General, "General"),
        ] {
            if rail_button(ui, icon, app.page == page, tip).clicked() {
                app.page = page;
            }
            ui.add_space(8.0);
        }
    });
}

// ---------------------------------------------------------------- right column

fn profile_list(app: &mut SettingsApp, ui: &mut egui::Ui) {
    ui.add_space(20.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new("Profiles").font(bold(18.0)));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                RichText::new(format!("{}", app.cfg.profiles.len()))
                    .font(semi(13.0))
                    .color(DIM),
            );
        });
    });
    ui.add_space(6.0);

    let mut clicked = None;
    egui::ScrollArea::vertical()
        .max_height(ui.available_height() - 210.0)
        .show(ui, |ui| {
            for (i, p) in app.cfg.profiles.iter().enumerate() {
                let sel = app.page == Page::Profile && app.selected == i;
                let active = i == app.cfg.active;
                let w = ui.available_width();
                let (rect, resp) = ui.allocate_exact_size(vec2(w, 64.0), Sense::click());
                let painter = ui.painter();
                let fill = if sel {
                    CARD_HI
                } else if resp.hovered() {
                    Color32::from_rgb(70, 31, 41)
                } else {
                    CARD
                };
                painter.rect_filled(rect, 16, fill);
                if sel {
                    painter.rect_stroke(
                        rect,
                        16,
                        egui::Stroke::new(1.5, rgba(ACCENT, 160)),
                        egui::StrokeKind::Inside,
                    );
                }
                let tile = egui::Rect::from_min_size(rect.min + vec2(10.0, 10.0), vec2(44.0, 44.0));
                cover(painter, tile, &p.name);
                let tx = tile.right() + 12.0;
                let name: String = p.name.chars().take(20).collect();
                painter.text(
                    pos2(tx, rect.top() + 22.0),
                    Align2::LEFT_CENTER,
                    name,
                    bold(14.5),
                    TEXT,
                );
                painter.text(
                    pos2(tx, rect.top() + 43.0),
                    Align2::LEFT_CENTER,
                    if active {
                        "Active now".to_string()
                    } else {
                        format!("Speed {}", p.pointer_speed)
                    },
                    body(12.5),
                    if active { GOOD } else { DIM },
                );
                // Chevron / active dot on the right.
                let c = pos2(rect.right() - 24.0, rect.center().y);
                painter.circle_filled(c, 14.0, if sel { ACCENT } else { BG });
                if active && !sel {
                    painter.circle_filled(c, 4.0, GOOD);
                } else {
                    let s = egui::Stroke::new(1.8, if sel { Color32::WHITE } else { MUTED });
                    painter.line_segment([c + vec2(-2.0, -5.0), c + vec2(3.0, 0.0)], s);
                    painter.line_segment([c + vec2(3.0, 0.0), c + vec2(-2.0, 5.0)], s);
                }
                if resp.clicked() {
                    clicked = Some(i);
                }
                ui.add_space(2.0);
            }
        });
    if let Some(i) = clicked {
        app.selected = i;
        app.page = Page::Profile;
    }

    ui.add_space(8.0);
    let mut add = false;
    let mut duplicate = false;
    let mut delete = false;
    ui.horizontal(|ui| {
        add = pill(ui, "+ New", false, true).clicked();
        duplicate = pill(ui, "Duplicate", false, true).clicked();
        delete = pill(
            ui,
            "Delete",
            false,
            app.page == Page::Profile && app.cfg.profiles.len() > 1,
        )
        .clicked();
    });

    if add {
        app.cfg.profiles.push(Profile::default());
        app.selected = app.cfg.profiles.len() - 1;
        app.page = Page::Profile;
    }
    if duplicate {
        let mut copy = app.cfg.profiles[app.selected].clone();
        copy.name = format!("{} copy", copy.name);
        app.cfg.profiles.insert(app.selected + 1, copy);
        if app.cfg.active > app.selected {
            app.cfg.active += 1;
        }
        app.selected += 1;
        app.page = Page::Profile;
    }
    if delete && app.cfg.profiles.len() > 1 {
        app.cfg.profiles.remove(app.selected);
        if app.cfg.active > app.selected {
            app.cfg.active -= 1;
        } else if app.cfg.active == app.selected {
            app.cfg.active = 0;
        }
        app.selected = app.selected.min(app.cfg.profiles.len() - 1);
    }

    // Mouse mini card at the bottom.
    ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
        ui.add_space(16.0);
        let w = ui.available_width();
        let (rect, resp) = ui.allocate_exact_size(vec2(w, 120.0), Sense::click());
        let p = ui.painter();
        gradient_rect(p, rect, 20.0, Color32::from_rgb(88, 34, 50), CARD);
        mouse_top(p, pos2(rect.right() - 46.0, rect.center().y), 70.0, &[]);
        let (name, id) = match app.mice.first() {
            Some((id, name)) => (name.clone(), id.to_string()),
            None => ("No mouse found".to_string(), "Plug in the dongle".to_string()),
        };
        p.text(rect.min + vec2(16.0, 22.0), Align2::LEFT_CENTER, "YOUR MOUSE", bold(11.0), MUTED);
        p.text(rect.min + vec2(16.0, 50.0), Align2::LEFT_CENTER, name, bold(17.0), TEXT);
        p.text(rect.min + vec2(16.0, 74.0), Align2::LEFT_CENTER, id, body(12.5), DIM);
        let on = !app.mice.is_empty();
        let dot = rect.min + vec2(20.0, 98.0);
        p.circle_filled(dot, 4.0, if on { GOOD } else { DIM });
        p.text(
            dot + vec2(10.0, 0.0),
            Align2::LEFT_CENTER,
            if on { "Connected" } else { "Not connected" },
            semi(12.5),
            if on { GOOD } else { DIM },
        );
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            app.page = Page::Mouse;
        }
    });
}

// ---------------------------------------------------------------- header

fn header(ui: &mut egui::Ui, title: &str) {
    ui.add_space(18.0);
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.label(RichText::new(greeting()).font(semi(14.0)).color(MUTED));
            ui.label(RichText::new(title).font(black(28.0)).color(TEXT));
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let running = tray_running();
            status_pill(ui, if running { "Tray running" } else { "Tray not running" }, running);
        });
    });
    ui.add_space(12.0);
}

// ---------------------------------------------------------------- profile page

fn hero(ui: &mut egui::Ui, p: &mut Profile, active: bool, make_active: &mut bool) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(w, 210.0), Sense::hover());
    let painter = ui.painter_at(rect);
    gradient_rect(&painter, rect, 24.0, HERO_A, HERO_B);
    // Decorative rings.
    let deco = painter.with_clip_rect(rect.shrink(12.0));
    deco.circle_stroke(pos2(rect.right() - 150.0, rect.center().y), 120.0, egui::Stroke::new(26.0, rgba(Color32::WHITE, 10)));
    deco.circle_stroke(pos2(rect.right() - 150.0, rect.center().y), 70.0, egui::Stroke::new(1.0, rgba(Color32::WHITE, 30)));
    mouse_top(&painter, pos2(rect.right() - 150.0, rect.center().y + 4.0), 160.0, &[]);

    let inner = rect.shrink2(vec2(26.0, 22.0));
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(egui::Rect::from_min_max(inner.min, pos2(rect.right() - 300.0, inner.bottom())))
            .layout(Layout::top_down(Align::Min)),
    );
    let ui = &mut child;
    ui.horizontal(|ui| {
        if active {
            tag(ui, "● ACTIVE", Color32::WHITE, ACCENT);
        } else {
            tag(ui, "PROFILE", rgba(Color32::WHITE, 40), Color32::WHITE);
        }
        tag(ui, &format!("SPEED {}", p.pointer_speed), rgba(Color32::BLACK, 50), Color32::WHITE);
    });
    ui.add_space(4.0);
    ui.add(
        egui::TextEdit::singleline(&mut p.name)
            .font(black(36.0))
            .text_color(Color32::WHITE)
            .frame(egui::Frame::NONE)
            .desired_width(ui.available_width())
            .hint_text("Profile name"),
    )
    .on_hover_text("Click to rename");
    ui.label(
        RichText::new(summary(p))
            .font(semi(14.0))
            .color(rgba(Color32::WHITE, 210)),
    );
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        if active {
            ui.label(
                RichText::new("This profile is in use. Changes apply when you save.")
                    .font(body(13.0))
                    .color(rgba(Color32::WHITE, 200)),
            );
        } else {
            let b = egui::Button::new(RichText::new("Make active").font(bold(14.0)).color(HERO_B))
                .fill(Color32::WHITE)
                .corner_radius(255)
                .min_size(vec2(130.0, 36.0));
            if ui.add(b).clicked() {
                *make_active = true;
            }
        }
    });
}

fn speed_card(ui: &mut egui::Ui, p: &mut Profile) {
    card(ui, Some("Pointer speed"), |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new(p.pointer_speed.to_string()).font(black(44.0)).color(TEXT));
            ui.vertical(|ui| {
                ui.add_space(12.0);
                ui.label(RichText::new("of 20").font(semi(14.0)).color(MUTED));
                let note = match p.pointer_speed {
                    10 => "Windows default",
                    1..=9 => "Slower, more precise",
                    _ => "Faster",
                };
                ui.label(RichText::new(note).font(body(12.5)).color(DIM));
            });
        });
        segments(ui, &mut p.pointer_speed, 20, ACCENT, PEACH);
        ui.add_space(8.0);
        toggle(ui, &mut p.enhance_precision, "Mouse acceleration");
        hint(ui, "Off feels the same at any hand speed. Best for aiming.");
    });
}

fn aim_card(ui: &mut egui::Ui, p: &mut Profile) {
    card(ui, Some("Aim slowdown"), |ui| {
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(132.0, 132.0), Sense::hover());
            let c = rect.center();
            let painter = ui.painter();
            let frac = if p.ads_enabled {
                p.ads_speed as f32 / p.pointer_speed.max(p.ads_speed) as f32
            } else {
                0.0
            };
            ring(painter, c, 56.0, 12.0, frac, ACCENT, Color32::from_rgb(170, 110, 255));
            let (big, small) = if p.ads_enabled {
                (format!("{}%", (frac * 100.0).round() as u32), "of normal")
            } else {
                ("Off".to_string(), "no slowdown")
            };
            painter.text(c + vec2(0.0, -7.0), Align2::CENTER_CENTER, big, black(24.0), TEXT);
            painter.text(c + vec2(0.0, 16.0), Align2::CENTER_CENTER, small, semi(11.5), MUTED);
            ui.vertical(|ui| {
                ui.add_space(18.0);
                ui.label(RichText::new("Hold right click").font(bold(15.0)).color(TEXT));
                hint(ui, "The pointer slows down while you aim.");
                ui.add_space(4.0);
                let label = if p.ads_enabled { "On" } else { "Off" };
                toggle(ui, &mut p.ads_enabled, label);
            });
        });
        label_muted(ui, &format!("Speed while aiming: {}", p.ads_speed));
        ui.add_enabled_ui(p.ads_enabled, |ui| {
            segments(ui, &mut p.ads_speed, 20, Color32::from_rgb(170, 110, 255), ACCENT);
        });
    });
}

/// One row of the side button table, with hover detection for the drawing.
fn button_row(ui: &mut egui::Ui, id: &str, label: &str, map: &mut ButtonMap, part: MousePart, lit: &mut Vec<MousePart>) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(110.0, 30.0), Sense::hover());
        ui.painter().circle_filled(pos2(r.left() + 6.0, r.center().y), 4.0, ACCENT);
        ui.painter().text(pos2(r.left() + 18.0, r.center().y), Align2::LEFT_CENTER, label, bold(14.0), TEXT);
        let a = action_combo(ui, &format!("{id}_press"), &mut map.press);
        let b = action_combo(ui, &format!("{id}_double"), &mut map.double_press);
        if a.hovered() || b.hovered() || ui.rect_contains_pointer(r) {
            lit.push(part);
        }
    });
}

fn action_combo(ui: &mut egui::Ui, id: &str, value: &mut Action) -> egui::Response {
    egui::ComboBox::from_id_salt(id)
        .width(190.0)
        .selected_text(RichText::new(value.label()).font(semi(13.5)))
        .show_ui(ui, |ui| {
            for a in Action::ALL {
                ui.selectable_value(value, a, a.label());
            }
        })
        .response
}

fn side_buttons_card(ui: &mut egui::Ui, p: &mut Profile, lit_prev: &[MousePart], lit_next: &mut Vec<MousePart>) {
    card(ui, Some("Side buttons"), |ui| {
        ui.horizontal(|ui| {
            // Drawing with leader lines.
            let (rect, _) = ui.allocate_exact_size(vec2(170.0, 190.0), Sense::hover());
            let center = pos2(rect.center().x + 22.0, rect.center().y);
            let size = 150.0;
            mouse_top(ui.painter(), center, size, lit_prev);
            for (part, text, dy) in [(MousePart::Forward, "FWD", -14.0), (MousePart::Back, "BACK", 14.0)] {
                let from = side_button_pos(center, size, part);
                let to = pos2(rect.left() + 8.0, from.y + dy);
                let on = lit_prev.contains(&part);
                let col = if on { ACCENT } else { DIM };
                ui.painter().line_segment([from, pos2(to.x + 30.0, to.y)], egui::Stroke::new(1.2, col));
                ui.painter().text(to, Align2::LEFT_CENTER, text, bold(11.0), if on { TEXT } else { MUTED });
            }

            ui.vertical(|ui| {
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    ui.add_space(118.0);
                    ui.add_sized(vec2(190.0, 18.0), egui::Label::new(RichText::new("SINGLE PRESS").font(bold(11.0)).color(DIM)));
                    ui.add_sized(vec2(190.0, 18.0), egui::Label::new(RichText::new("DOUBLE PRESS").font(bold(11.0)).color(DIM)));
                });
                button_row(ui, "fwd", "Forward", &mut p.side_forward, MousePart::Forward, lit_next);
                button_row(ui, "back", "Back", &mut p.side_back, MousePart::Back, lit_next);
                ui.add_space(6.0);
                hint(ui, "Set both to \"Do nothing\" and the game gets the button instead.");
                hint(ui, "Hold right click is the aim slowdown above.");
            });
        });
    });
}

fn clicks_card(ui: &mut egui::Ui, p: &mut Profile) {
    card(ui, Some("Clicks and scrolling"), |ui| {
        label_muted(ui, &format!("Scroll: {} lines per notch", p.scroll_lines));
        let mut lines = p.scroll_lines as u8;
        segments(ui, &mut lines, 20, Color32::from_rgb(90, 160, 255), Color32::from_rgb(170, 110, 255));
        p.scroll_lines = lines as u32;
        ui.add_space(6.0);
        label_muted(ui, &format!("Double-click speed: {} ms", p.double_click_ms));
        slider(ui, &mut p.double_click_ms, 200, 900, 10);
        ui.add_space(4.0);
        toggle(ui, &mut p.swap_buttons, "Swap left and right buttons");
    });
}

fn profile_page(app: &mut SettingsApp, ui: &mut egui::Ui) {
    let sel = app.selected.min(app.cfg.profiles.len() - 1);
    let active = sel == app.cfg.active;
    let mut make_active = false;
    let lit_prev = std::mem::take(&mut app.lit);
    let mut lit_next = Vec::new();
    {
        let p = &mut app.cfg.profiles[sel];
        hero(ui, p, active, &mut make_active);
        ui.add_space(14.0);
        ui.columns(2, |cols| {
            speed_card(&mut cols[0], p);
            aim_card(&mut cols[1], p);
        });
        ui.add_space(4.0);
        side_buttons_card(ui, p, &lit_prev, &mut lit_next);
        ui.add_space(4.0);
        clicks_card(ui, p);
    }
    app.lit = lit_next;
    if make_active {
        app.cfg.active = sel;
    }
}

// ---------------------------------------------------------------- mouse page

fn mouse_page(ui: &mut egui::Ui, m: &mut MouseSettings, mice: &mut Vec<(MouseId, String)>) {
    // Hero for the mouse.
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(w, 200.0), Sense::hover());
    let painter = ui.painter_at(rect);
    gradient_rect(&painter, rect, 24.0, Color32::from_rgb(150, 60, 200), HERO_A);
    mouse_top(&painter, pos2(rect.right() - 140.0, rect.center().y), 150.0, &[MousePart::Back, MousePart::Forward]);
    let (name, sub) = match (m.pinned, mice.first()) {
        (Some(id), _) => (
            if m.pinned_name.is_empty() { "Pinned mouse".to_string() } else { m.pinned_name.clone() },
            format!("Only this mouse  ·  {id}"),
        ),
        (None, Some((id, n))) => (n.clone(), format!("Any USB or Bluetooth mouse  ·  now: {id}")),
        (None, None) => ("No mouse found".to_string(), "Plug in your dongle or pair your mouse".to_string()),
    };
    painter.text(rect.min + vec2(28.0, 40.0), Align2::LEFT_CENTER, "YOUR MOUSE", bold(12.0), rgba(Color32::WHITE, 200));
    painter.text(rect.min + vec2(28.0, 84.0), Align2::LEFT_CENTER, name, black(36.0), Color32::WHITE);
    painter.text(rect.min + vec2(28.0, 124.0), Align2::LEFT_CENTER, sub, semi(14.0), rgba(Color32::WHITE, 210));
    let on = !mice.is_empty();
    let dot = rect.min + vec2(34.0, 160.0);
    painter.circle_filled(dot, 10.0, rgba(Color32::WHITE, 40));
    painter.circle_filled(dot, 5.0, if on { GOOD } else { DIM });
    painter.text(dot + vec2(16.0, 0.0), Align2::LEFT_CENTER, if on { "Connected" } else { "Not connected" }, bold(13.0), Color32::WHITE);
    ui.add_space(14.0);

    ui.columns(2, |cols| {
        card(&mut cols[0], Some("Which mouse the profiles are for"), |ui| {
            let choice = |ui: &mut egui::Ui, selected: bool, title: &str, sub: &str| -> bool {
                let w = ui.available_width();
                let (r, resp) = ui.allocate_exact_size(vec2(w, 54.0), Sense::click());
                let p = ui.painter();
                p.rect_filled(r, 14, if selected { CARD_HI } else if resp.hovered() { Color32::from_rgb(70, 31, 41) } else { BG });
                if selected {
                    p.rect_stroke(r, 14, egui::Stroke::new(1.5, ACCENT), egui::StrokeKind::Inside);
                }
                let c = pos2(r.left() + 22.0, r.center().y);
                p.circle_stroke(c, 8.0, egui::Stroke::new(2.0, if selected { ACCENT } else { DIM }));
                if selected {
                    p.circle_filled(c, 4.5, ACCENT);
                }
                p.text(pos2(r.left() + 42.0, r.top() + 19.0), Align2::LEFT_CENTER, title, bold(14.0), TEXT);
                p.text(pos2(r.left() + 42.0, r.top() + 37.0), Align2::LEFT_CENTER, sub, body(12.0), DIM);
                resp.clicked()
            };
            if choice(ui, m.pinned.is_none(), "Any external mouse", "USB dongle or Bluetooth. Not the touchpad.") {
                m.pinned = None;
                m.pinned_name.clear();
            }
            for (id, name) in mice.iter() {
                if choice(ui, m.pinned == Some(*id), &format!("Only {name}"), &id.to_string()) {
                    m.pinned = Some(*id);
                    m.pinned_name = name.clone();
                }
            }
            if let Some(id) = m.pinned {
                if !mice.iter().any(|(i, _)| *i == id) {
                    choice(ui, true, &format!("Only {}", m.pinned_name), &format!("{id}  ·  not connected right now"));
                }
            }
            ui.add_space(4.0);
            if pill(ui, "Refresh", false, true).clicked() {
                *mice = detect_mice();
            }
        });

        let ui = &mut cols[1];
        card(ui, Some("Touchpad stays normal"), |ui| {
            toggle(ui, &mut m.follow_mouse, "Use profiles only while this mouse is in use");
            hint(ui, "Touch the touchpad or unplug the dongle and your normal Windows settings come back. Move the mouse and the profile is back instantly.");
        });
        ui.add_space(4.0);
        card(ui, Some("Click fix"), |ui| {
            ui.horizontal(|ui| {
                let txt = if m.click_fix_ms == 0 { "Off".to_string() } else { format!("{} ms", m.click_fix_ms) };
                ui.label(RichText::new(txt).font(black(30.0)).color(if m.click_fix_ms == 0 { MUTED } else { TEXT }));
            });
            slider(ui, &mut m.click_fix_ms, 0, CLICK_FIX_MAX_MS, 1);
            hint(ui, "Worn switches on cheap mice double click by themselves or drop drags. Try 20 to 30 ms if that happens. Button releases are delayed by this much.");
        });
    });
}

// ---------------------------------------------------------------- general page

fn general_page(ui: &mut egui::Ui, cfg: &mut Config) {
    ui.columns(2, |cols| {
        card(&mut cols[0], Some("Double press"), |ui| {
            ui.label(RichText::new(format!("{} ms", cfg.double_press_ms)).font(black(30.0)));
            slider(ui, &mut cfg.double_press_ms, 120, 600, 10);
            hint(ui, "How fast two side button presses must be to count as a double press. Shorter makes single presses react sooner.");
        });
        card(&mut cols[1], Some("Feedback"), |ui| {
            toggle(ui, &mut cfg.sound_feedback, "Beep when sensitivity or profile changes");
            hint(ui, "Handy in fullscreen games where you can't see the tray. Higher beep means up, lower means down.");
        });
    });
    ui.add_space(4.0);
    card(ui, Some("Good to know"), |ui| {
        for line in [
            "Games that read the mouse directly (raw input) may ignore Windows pointer speed. Test each game.",
            "Everything is undone when the tray app closes, you log off or restart.",
            "To start with Windows: Win+R, type shell:startup, and put a shortcut to mousehelper.exe there.",
        ] {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(10.0, 18.0), Sense::hover());
                ui.painter().circle_filled(r.center(), 3.0, ACCENT);
                ui.label(RichText::new(line).font(body(13.5)).color(MUTED));
            });
        }
    });
}

// ---------------------------------------------------------------- frame

impl eframe::App for SettingsApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if let Some(shot) = &mut self.shot {
            shot.tick(ui.ctx());
        }

        egui::Panel::left("rail")
            .exact_size(76.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(RAIL))
            .show(ui, |ui| rail(self, ui));

        egui::Panel::right("profiles")
            .exact_size(300.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(BG).inner_margin(egui::Margin { left: 6, right: 20, top: 0, bottom: 0 }))
            .show(ui, |ui| profile_list(self, ui));

        // Save bar.
        egui::Panel::bottom("save_bar")
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(BG).inner_margin(egui::Margin { left: 24, right: 12, top: 10, bottom: 14 }))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let dirty = self.dirty();
                    if pill(ui, "Save and apply", true, dirty).clicked() {
                        self.save();
                    }
                    if pill(ui, "Revert", false, dirty).clicked() {
                        self.cfg = self.saved.clone();
                        self.selected = self.selected.min(self.cfg.profiles.len() - 1);
                        self.status = "Reverted".to_string();
                    }
                    ui.add_space(6.0);
                    if dirty {
                        ui.label(RichText::new("● Unsaved changes").font(semi(13.5)).color(PEACH));
                    } else if !self.status.is_empty() {
                        ui.label(RichText::new(&self.status).font(semi(13.5)).color(MUTED));
                    }
                });
            });

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BG).inner_margin(egui::Margin { left: 24, right: 14, top: 0, bottom: 0 }))
            .show(ui, |ui| {
                let title = match self.page {
                    Page::Profile => "Mouse profiles",
                    Page::Mouse => "Your mouse",
                    Page::General => "General",
                };
                header(ui, title);
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 12.0;
                    match self.page {
                        Page::Profile => profile_page(self, ui),
                        Page::Mouse => mouse_page(ui, &mut self.cfg.mouse, &mut self.mice),
                        Page::General => general_page(ui, &mut self.cfg),
                    }
                    ui.add_space(12.0);
                });
            });
    }
}
