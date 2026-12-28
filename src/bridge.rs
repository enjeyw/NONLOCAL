use crate::{
    GREEN, MUTED, RED,
    editor::Editor,
    loadout, ship_viewer,
    sim::{self, Channel, Combat},
    tactical,
};
use bevy_egui::egui::{self, Align, Color32, Layout, Rect, RichText, Ui, pos2, vec2};
pub const MINT: Color32 = Color32::from_rgb(101, 234, 183);
pub const AMBER: Color32 = Color32::from_rgb(255, 187, 95);
pub const VIOLET: Color32 = Color32::from_rgb(209, 159, 255);
pub const INK: Color32 = Color32::from_rgb(228, 235, 239);
pub const BAR: Color32 = Color32::from_rgb(16, 25, 30);
pub const LINE: Color32 = Color32::from_rgb(52, 67, 73);
const DARK: Color32 = Color32::from_rgb(8, 14, 17);
const STRIP: Color32 = Color32::from_rgb(14, 23, 27);

#[derive(PartialEq, Clone, Copy)]
enum Inspect {
    Contact,
    Variables,
    Commands,
    Cursor,
}
pub enum Mode<'a, 'b> {
    Live(&'a mut Editor),
    Replay(&'a mut crate::replay::Recorded<'b>),
}
pub struct Bridge {
    ship: bool,
    cad: Option<ship_viewer::ShipView>,
    inspector: Inspect,
    filter: Option<Channel>,
}
impl Default for Bridge {
    fn default() -> Self {
        Self {
            ship: true,
            cad: None,
            inspector: Inspect::Variables,
            filter: None,
        }
    }
}
fn pane(ui: &mut Ui, id: &str, rect: Rect, color: Color32, pad: f32) -> Ui {
    ui.painter().rect_filled(rect, 0., color);
    ui.painter()
        .hline(rect.x_range(), rect.bottom(), (1., LINE));
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .id_salt(id)
            .max_rect(rect.shrink2(vec2(pad, 0.)))
            .layout(Layout::top_down(Align::Min)),
    );
    child.set_clip_rect(rect.intersect(ui.clip_rect()));
    child
}
fn bar(ui: &mut Ui, rect: Rect, f: impl FnOnce(&mut Ui)) {
    let mut child = pane(ui, "bar", rect, BAR, 12.);
    child.horizontal_centered(f);
}
fn split(r: Rect, h: f32) -> (Rect, Rect) {
    (
        Rect::from_min_max(r.min, pos2(r.right(), r.top() + h)),
        Rect::from_min_max(pos2(r.left(), r.top() + h), r.max),
    )
}
fn tab(ui: &mut Ui, label: &str, selected: bool) -> bool {
    ui.add(
        egui::Button::new(
            RichText::new(label)
                .monospace()
                .size(12.)
                .color(if selected { DARK } else { INK }),
        )
        .stroke((1., if selected { GREEN } else { LINE }))
        .fill(if selected { GREEN } else { BAR })
        .corner_radius(0.)
        .min_size(vec2(0., 24.)),
    )
    .clicked()
}
fn title(ui: &mut Ui, s: &str) {
    ui.label(RichText::new(s).monospace().size(14.).strong().color(INK));
}
fn small(ui: &mut Ui, s: &str) {
    ui.label(RichText::new(s).monospace().size(11.).color(MUTED));
}
fn row(ui: &mut Ui, key: &str, value: impl Into<String>) {
    ui.horizontal(|ui| {
        ui.colored_label(MUTED, key);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.monospace(value.into());
        });
    });
    ui.separator();
}
fn elapsed(us: u64) -> String {
    format!("{:02}:{:02}", us / 60_000_000, us / 1_000_000 % 60)
}
fn bearing(sim: &Combat, a: f32) -> f32 {
    (sim.ship_heading - a).to_degrees().rem_euclid(360.)
}
pub(crate) fn bays(
    sim: &Combat,
) -> impl Iterator<Item = (&'static str, f32, f32, &'static str)> + '_ {
    std::iter::once((sim.turret, sim.controls.heading, sim.beam))
        .chain(
            sim.extra_bays
                .iter()
                .map(|b| (b.heading, b.desired_heading, b.beam)),
        )
        .enumerate()
        .map(|(i, (actual, desired, beam))| {
            let state = if beam.is_some_and(|(_, t, _)| sim.tick.saturating_sub(t) < 3) {
                "Firing"
            } else if sim.energy < sim::SHOT_MJ {
                "Charging"
            } else if (actual - desired).cos() < 0.9999 {
                "Slewing"
            } else {
                "Ready"
            };
            let name = if sim.ship == loadout::ShipClass::Kestrel {
                ["VENTRAL", "DORSAL"][i]
            } else {
                ["LASER 1", "LASER 2", "LASER 3"][i]
            };
            (name, bearing(sim, actual), bearing(sim, desired), state)
        })
}
fn mission(ui: &mut Ui, sim: &Combat) {
    let jump = sim.level == sim::Level::Interdiction;
    title(
        ui,
        if jump {
            "SURVIVE TO JUMP"
        } else {
            "INTERCEPT MISSILES"
        },
    );
    ui.colored_label(
        MUTED,
        if jump {
            format!("{} / 4 coils online", sim::jump_coils(sim.now_us))
        } else {
            format!("{} destroyed", sim.kills)
        },
    );
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        if jump {
            let remaining = sim::JUMP_US.saturating_sub(sim.now_us);
            ui.label(
                RichText::new(format!(
                    "Jump {:.0}% · {} s",
                    100. * (1. - remaining as f64 / sim::JUMP_US as f64),
                    remaining.div_ceil(1_000_000)
                ))
                .monospace()
                .color(MINT),
            );
        } else {
            ui.monospace(format!("{} tracks", sim.contacts.len()));
        }
        ui.colored_label(MUTED, format!("+{}", elapsed(sim.now_us)));
    });
}
pub(crate) fn weapon_color(state: &str) -> Color32 {
    match state {
        "Ready" => MINT,
        "Slewing" | "Charging" => AMBER,
        "Firing" => Color32::WHITE,
        _ => INK,
    }
}
pub(crate) fn hull_color(sim: &Combat) -> Color32 {
    if sim.hull <= 20. {
        RED
    } else if sim.hull < 100. {
        AMBER
    } else {
        MINT
    }
}
fn instruments(ui: &mut Ui, sim: &Combat, recorded: bool) {
    let spec = sim.ship.spec();
    ui.add_space(9.);
    ui.columns(5 + spec.bays, |cols| {
        title(&mut cols[0], spec.name);
        let state = if recorded {
            "Replay"
        } else if sim.complete {
            "Ended"
        } else if sim.paused {
            "Paused"
        } else if sim.is_running() {
            "Running"
        } else {
            "Stopped"
        };
        cols[0].colored_label(
            if sim.runtime_error.is_some() {
                RED
            } else if recorded || sim.paused {
                AMBER
            } else if state == "Running" {
                MINT
            } else {
                MUTED
            },
            state,
        );
        for (ui, (name, value, meter)) in cols[1..].iter_mut().zip(
            [
                ("HULL", format!("{:.0}%", sim.hull), Some(sim.hull / 100.)),
                (
                    "CAPACITOR",
                    format!("{:.0}%", sim.energy / sim::CAPACITY_MJ * 100.),
                    Some((sim.energy / sim::CAPACITY_MJ) as f32),
                ),
                ("REACTOR", format!("{:.1} MW", spec.power_mw), None),
            ]
            .into_iter()
            .chain(bays(sim).map(|(name, _, _, state)| (name, state.into(), None)))
            .chain([(
                "SHOTS",
                format!("{}", (sim.energy / sim::SHOT_MJ) as u32),
                None,
            )]),
        ) {
            small(ui, name);
            let ink = match name {
                "HULL" => hull_color(sim),
                "SHOTS" if sim.energy < sim::SHOT_MJ => AMBER,
                "CAPACITOR" | "SHOTS" => MINT,
                _ => weapon_color(&value),
            };
            ui.label(RichText::new(value).monospace().size(13.).color(ink));
            if let Some(x) = meter {
                let (r, _) = ui
                    .allocate_exact_size(vec2(ui.available_width() - 4., 4.), egui::Sense::hover());
                ui.painter().rect_filled(r, 0., LINE);
                ui.painter().rect_filled(
                    Rect::from_min_size(r.min, vec2(r.width() * x.clamp(0., 1.), 4.)),
                    0.,
                    ink,
                );
            }
        }
    });
}
fn processor(ui: &mut Ui, sim: &mut Combat, mode: &Mode<'_, '_>) {
    let (header, body) = split(ui.max_rect(), 35.);
    bar(ui, header, |ui| title(ui, "PROCESSOR"));
    let mut body = pane(ui, "cpu", body, DARK, 10.);
    body.add_space(6.);
    if let Mode::Replay(frame) = mode {
        body.monospace(format!(
            "{} Hz  ·  {:.3} rad",
            sim.clock_hz, sim.snapshot.heading
        ));
        if let Some(read) = frame.observed {
            body.colored_label(
                AMBER,
                format!(
                    "Read {:.1} ms ago",
                    sim.now_us.saturating_sub(read.now_us) as f64 / 1000.
                ),
            );
        }
    } else {
        egui::ComboBox::from_id_salt("clock")
            .selected_text(format!("{} Hz", sim.clock_hz))
            .show_ui(&mut body, |ui| {
                for hz in [250, 500, 1000, 2000] {
                    ui.selectable_value(&mut sim.clock_hz, hz, format!("{hz} Hz"));
                }
            });
    }
    body.add_space(4.);
    row(&mut body, "Line", sim.active_line.to_string());
    row(&mut body, "Cycles", sim.cycles.to_string());
    row(
        &mut body,
        "Kills / shots",
        format!("{} / {}", sim.kills, sim.shots),
    );
    if sim.runs > 0 {
        row(
            &mut body,
            "Last run",
            format!("{:.1} ms", sim.last_latency as f64 / 1000.),
        );
    }
}
fn feed(ui: &mut Ui, sim: &Combat, filter: &mut Option<Channel>) {
    use Channel::*;
    let channels = [
        (Combat, "Combat", "TAC"),
        (Comms, "Comms", "COM"),
        (Systems, "Systems", "SYS"),
        (Output, "Output", "OUT"),
        (Errors, "Errors", "ERR"),
    ];
    let (header, body) = split(ui.max_rect(), 35.);
    bar(ui, header, |ui| {
        title(ui, "FEED");
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let label = channels
                .iter()
                .find(|c| Some(c.0) == *filter)
                .map_or("All", |c| c.1);
            egui::ComboBox::from_id_salt("filter")
                .width(95.)
                .selected_text(label)
                .show_ui(ui, |ui| {
                    ui.selectable_value(filter, None, "All");
                    for (ch, name, _) in channels {
                        ui.selectable_value(filter, Some(ch), name);
                    }
                });
        });
    });
    let mut body = pane(ui, "messages", body, DARK, 0.);
    egui::ScrollArea::vertical()
        .id_salt(filter.map(|ch| ch as u8))
        .show(&mut body, |ui| {
            ui.spacing_mut().item_spacing.y = 0.;
            let mut any = false;
            for entry in sim
                .logs
                .iter()
                .filter(|e| filter.is_none_or(|ch| e.channel == ch))
            {
                any = true;
                let (_, _, tag) = channels.iter().find(|c| c.0 == entry.channel).unwrap();
                let tag_color = match entry.channel {
                    Combat => INK,
                    Systems => MINT,
                    Errors => RED,
                    Comms => GREEN,
                    Output => VIOLET,
                };
                let color = match entry.channel {
                    Errors => RED,
                    Comms => GREEN,
                    _ => INK,
                };
                egui::Frame::NONE
                    .fill(if entry.channel == Comms { STRIP } else { DARK })
                    .inner_margin(egui::Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.horizontal_top(|ui| {
                            ui.label(
                                RichText::new(elapsed(entry.time_us))
                                    .monospace()
                                    .size(12.)
                                    .color(MUTED),
                            )
                            .on_hover_text(format!("{:.3} s", entry.time_us as f64 / 1e6));
                            ui.label(RichText::new(*tag).monospace().size(12.).color(tag_color));
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&entry.message).color(color).size(14.),
                                )
                                .wrap(),
                            );
                        });
                    });
                ui.painter()
                    .hline(ui.max_rect().x_range(), ui.cursor().top(), (1., LINE));
            }
            if !any {
                ui.add_space(10.);
                ui.colored_label(MUTED, "No matching events.");
            }
        });
}
impl Bridge {
    pub fn recorded() -> Self {
        Self {
            ship: false,
            ..Self::default()
        }
    }
    pub fn commands(&mut self) {
        self.inspector = Inspect::Commands;
    }
    fn inspector(&mut self, ui: &mut Ui, sim: &Combat, tracks: &tactical::Tracks, mode: &mut Mode) {
        use Inspect::*;
        let (head, body) = split(ui.max_rect(), 35.);
        bar(ui, head, |ui| {
            title(ui, "INSPECTOR");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 0.;
                for (id, label) in [
                    (Commands, "Commands"),
                    (Variables, "Variables"),
                    (Contact, "Contact"),
                    (Cursor, "Cursor"),
                ] {
                    if (id == Commands && matches!(mode, Mode::Live(_)))
                        || (id == Cursor && (self.ship || matches!(mode, Mode::Replay(_))))
                    {
                        continue;
                    }
                    if tab(ui, label, self.inspector == id) {
                        self.inspector = id;
                    }
                }
            });
        });
        let mut body = pane(ui, "details", body, DARK, 14.);
        if self.inspector == Commands
            && let Mode::Replay(frame) = mode
        {
            body.add_space(8.);
            frame.history(&mut body);
            return;
        }
        egui::ScrollArea::vertical()
            .id_salt(self.inspector as u8)
            .auto_shrink([false, false])
            .show(&mut body, |ui| {
                ui.add_space(9.);
                match self.inspector {
                    Cursor => {
                        if let Mode::Live(editor) = mode {
                            editor.context(ui, sim);
                        }
                    }
                    Commands => {}
                    Contact => {
                        if let Some(c) = sim.contacts.iter().find(|c| Some(c.id) == tracks.selected)
                        {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!("M{:02}  ·  Missile", c.id))
                                        .monospace()
                                        .size(16.)
                                        .color(GREEN),
                                );
                                ui.colored_label(
                                    MUTED,
                                    if c.pos.length() > sim.ship.spec().optics {
                                        "Long range"
                                    } else {
                                        "Optical track"
                                    },
                                );
                            });
                            ui.add_space(15.);
                            ui.columns(4, |cols| {
                                for (col, (label, value)) in cols.iter_mut().zip([
                                    ("Distance", format!("{:.0} m", c.pos.length())),
                                    (
                                        "Relative bearing",
                                        format!("{:.1}°", bearing(sim, c.pos.to_angle())),
                                    ),
                                    (
                                        "Closing",
                                        format!("{:.1} m/s", -c.vel.dot(c.pos.normalize_or_zero())),
                                    ),
                                    ("To impact", format!("{:.2} s", tactical::impact(c))),
                                ]) {
                                    col.colored_label(MUTED, label);
                                    col.label(
                                        RichText::new(value).monospace().size(17.).color(INK),
                                    );
                                }
                            });
                        } else {
                            ui.colored_label(
                                MUTED,
                                "Select a track on the radar or impact scale to inspect it.",
                            );
                        }
                    }
                    Variables => {
                        ui.colored_label(
                            MUTED,
                            format!(
                                "{}  /  controller.{}   ·   Last observed values",
                                sim.ship.spec().name,
                                sim.program.language.extension()
                            ),
                        );
                        if let Some(err) = &sim.runtime_error {
                            ui.colored_label(RED, err);
                        }
                        if sim.variable_values.is_empty() {
                            ui.label(
                                if sim.program.language == crate::controller::Language::Scheme {
                                    "Scheme does not record local variables."
                                } else {
                                    "No assignments recorded yet."
                                },
                            );
                        }
                        for (v, t) in sim.variable_values.values() {
                            ui.horizontal_top(|ui| {
                                ui.label(RichText::new(&v.name).monospace().color(GREEN))
                                    .on_hover_text(format!(
                                        "{}  ·  {}  ·  {:.3} s",
                                        v.scope,
                                        v.kind,
                                        *t as f64 / 1e6
                                    ));
                                ui.add(
                                    egui::Label::new(RichText::new(&v.display).monospace()).wrap(),
                                );
                            });
                            ui.separator();
                        }
                    }
                }
            });
    }

    pub fn show(
        &mut self,
        ctx: &egui::Context,
        sim: &mut Combat,
        editor: &mut Editor,
        tracks: &mut tactical::Tracks,
    ) -> bool {
        self.draw(ctx, sim, Mode::Live(editor), tracks)
    }
    pub fn draw(
        &mut self,
        ctx: &egui::Context,
        sim: &mut Combat,
        mut mode: Mode,
        tracks: &mut tactical::Tracks,
    ) -> bool {
        tracks.sync(sim);
        let recorded = matches!(mode, Mode::Replay(_));
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(DARK))
            .show(ctx, |ui| {
                let r = ui.max_rect();
                let (top, bottom) = split(r, r.height() - (r.height() * 0.24).clamp(175., 270.));
                let (head, main) = split(top, 42.);
                let left = |mut rect: Rect| {
                    rect.max.x = r.center().x;
                    rect
                };
                let right = |mut rect: Rect| {
                    rect.min.x = r.center().x + 1.;
                    rect
                };
                let mut world = pane(ui, "world", left(top), DARK, 0.);
                bar(&mut world, left(head), |ui| mission(ui, sim));
                let (strip, scope) = split(left(main), 61.);
                instruments(&mut pane(ui, "strip", strip, STRIP, 12.), sim, recorded);
                let mut radar = pane(ui, "scope", scope, DARK, 0.);
                let ghost = match &mode {
                    Mode::Replay(frame) => frame.observed,
                    Mode::Live(_) => None,
                };
                let open = tactical::scope(&mut radar, sim, tracks, ghost);
                if tracks.clicked {
                    self.inspector = Inspect::Contact;
                }
                let mut controls = pane(ui, "controls", right(top), DARK, 0.);
                bar(&mut controls, right(head), |ui| {
                    title(ui, sim.ship.spec().name);
                    if let Some(err) = &sim.runtime_error {
                        ui.colored_label(RED, "Controller fault").on_hover_text(err);
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 0.;
                        if tab(ui, "Ship", self.ship) {
                            self.ship = true;
                            if self.inspector == Inspect::Cursor {
                                self.inspector = Inspect::Variables;
                            }
                        }
                        if tab(ui, "Code", !self.ship) {
                            self.ship = false;
                            if !recorded {
                                self.inspector = Inspect::Cursor;
                            }
                        }
                    });
                });
                let mut workspace = pane(
                    ui,
                    "workspace",
                    right(main).shrink2(vec2(0., 7.)),
                    DARK,
                    12.,
                );
                if self.ship {
                    if sim.ship == loadout::ShipClass::Kestrel {
                        self.cad
                            .get_or_insert_with(Default::default)
                            .show(&mut workspace, sim);
                    } else {
                        loadout::blueprint(&workspace, workspace.max_rect(), sim.ship);
                    }
                } else {
                    match &mut mode {
                        Mode::Live(editor) => {
                            if editor.show(&mut workspace, sim) {
                                self.inspector = Inspect::Cursor;
                            }
                        }
                        Mode::Replay(frame) => frame.source(&mut workspace),
                    }
                }
                let x = (r.width() * 0.15).clamp(158., 246.);
                processor(
                    &mut pane(
                        ui,
                        "processor",
                        Rect::from_min_max(bottom.min, pos2(x, bottom.bottom())),
                        DARK,
                        0.,
                    ),
                    sim,
                    &mode,
                );
                feed(
                    &mut pane(
                        ui,
                        "feed",
                        Rect::from_min_max(pos2(x + 1., bottom.top()), left(bottom).max),
                        DARK,
                        0.,
                    ),
                    sim,
                    &mut self.filter,
                );
                self.inspector(
                    &mut pane(ui, "inspector", right(bottom), DARK, 0.),
                    sim,
                    tracks,
                    &mut mode,
                );
                ui.painter().vline(r.center().x, r.y_range(), (1., LINE));
                ui.painter().vline(x, bottom.y_range(), (1., LINE));
                ui.painter()
                    .hline(bottom.x_range(), bottom.top(), (1., LINE));
                open
            })
            .inner
    }
}
