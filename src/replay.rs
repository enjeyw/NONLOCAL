//! Read-only instrumentation for completed encounters.
use crate::{
    MUTED, RED,
    bridge::{AMBER, MINT},
    sim::{
        Combat,
        recorder::{Kind, Tape},
    },
    tactical,
};
use bevy_egui::egui::{self, Color32, RichText, Stroke};
use std::collections::BTreeSet;

const BAND: Color32 = Color32::from_rgb(58, 45, 29);

fn seconds(us: u64) -> f64 {
    us as f64 / 1e6
}
fn color(kind: Kind) -> Color32 {
    match kind {
        Kind::Hit => MINT,
        Kind::Impact => RED,
        Kind::Fire => AMBER,
        _ => MUTED,
    }
}

pub struct Playback {
    time: u64,
    speed: f32,
    running: bool,
    breaks: BTreeSet<(usize, usize)>,
    bridge: crate::bridge::Bridge,
    tracks: tactical::Tracks,
    overlay: bool,
    last_line: Option<(usize, usize)>,
    world: Option<Combat>,
    observed: Option<Combat>,
}

impl Playback {
    pub fn open(sim: &Combat) -> Option<Self> {
        if !sim.complete || sim.tape.is_none() {
            return None;
        }
        Some(Self {
            time: sim.now_us.saturating_sub(2_000_000),
            speed: 1.,
            running: false,
            breaks: BTreeSet::new(),
            bridge: crate::bridge::Bridge::recorded(),
            tracks: Default::default(),
            overlay: true,
            last_line: None,
            world: None,
            observed: None,
        })
    }

    fn seek(&mut self, t: u64) {
        self.running = false;
        self.time = t;
    }
    fn advance(&mut self, tape: &Tape, end: u64, delta: u64) {
        let next = self.time.saturating_add(delta).min(end);
        if !self.breaks.is_empty()
            && let Some(stop) = tape.visit(self.time, true, Some(&self.breaks))
            && stop <= next
        {
            self.seek(stop);
        } else {
            self.time = next;
            self.running = next < end;
        }
    }
    fn controls(&mut self, ui: &mut egui::Ui, tape: &Tape, end: u64) {
        ui.horizontal_wrapped(|ui| {
            if ui.button("|◀").on_hover_text("Beginning").clicked() {
                self.seek(0)
            }
            if ui
                .button(if self.running { "Pause" } else { "▶ Play" })
                .clicked()
            {
                if self.time == end {
                    self.time = 0;
                }
                self.running = !self.running;
            }
            if ui.button("▶|").on_hover_text("End").clicked() {
                self.seek(end)
            }
            egui::ComboBox::from_id_salt("replay_rate")
                .width(58.)
                .selected_text(format!("{}×", self.speed))
                .show_ui(ui, |ui| {
                    for rate in [0.1, 0.25, 0.5, 1., 2.] {
                        ui.selectable_value(&mut self.speed, rate, format!("{rate}×"));
                    }
                });
            ui.separator();
            for (label, t) in [
                ("−1 s", self.time.saturating_sub(1_000_000)),
                ("−10 ms", self.time.saturating_sub(10_000)),
                ("+10 ms", self.time + 10_000),
                ("+1 s", self.time + 1_000_000),
            ] {
                if ui.button(label).clicked() {
                    self.seek(t.min(end))
                }
            }
            for label in ["Line", "Break", "Shot", "Impact"] {
                ui.separator();
                for forward in [false, true] {
                    let target = match label {
                        "Line" => tape.visit(self.time, forward, None),
                        "Break" => {
                            if self.breaks.is_empty() {
                                None
                            } else {
                                tape.visit(self.time, forward, Some(&self.breaks))
                            }
                        }
                        _ => {
                            let matches = |kind| {
                                if label == "Impact" {
                                    kind == Kind::Impact
                                } else {
                                    matches!(kind, Kind::Fire | Kind::Hit)
                                }
                            };
                            if forward {
                                tape.events
                                    .iter()
                                    .find(|e| e.time > self.time && matches(e.kind))
                            } else {
                                tape.events
                                    .iter()
                                    .rev()
                                    .find(|e| e.time < self.time && matches(e.kind))
                            }
                            .map(|e| e.time)
                        }
                    };
                    let text = if forward {
                        format!("{label} ›")
                    } else {
                        format!("‹ {label}")
                    };
                    if ui
                        .add_enabled(target.is_some(), egui::Button::new(text))
                        .clicked()
                    {
                        self.seek(target.unwrap());
                        if matches!(label, "Impact" | "Shot") {
                            self.bridge.commands();
                        }
                    }
                }
            }
        });
        let (rect, response) = ui.allocate_exact_size(
            egui::vec2(ui.available_width(), 30.),
            egui::Sense::click_and_drag(),
        );
        let end = end.max(1);
        let x = |t: u64| rect.left() + rect.width() * t as f32 / end as f32;
        let paint = ui.painter();
        paint.rect_filled(rect, 2., Color32::from_rgb(5, 12, 17));
        if (response.dragged() || response.clicked())
            && let Some(p) = response.interact_pointer_pos()
        {
            self.seek(
                (((p.x - rect.left()) / rect.width()).clamp(0., 1.) as f64 * end as f64).round()
                    as u64,
            );
        }
        for e in &tape.events {
            let height = match e.kind {
                Kind::Impact => 29.,
                Kind::Hit => 19.,
                Kind::Fire => 9.,
                Kind::System => 24.,
                _ => continue,
            };
            paint.vline(
                x(e.time),
                rect.bottom() - height..=rect.bottom(),
                Stroke::new(1.5_f32, color(e.kind)),
            );
        }
        paint.vline(
            x(self.time),
            rect.y_range(),
            Stroke::new(2_f32, Color32::WHITE),
        );
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!(
                    "{:07.3} / {:07.3} s",
                    seconds(self.time),
                    seconds(end)
                ))
                .monospace()
                .color(AMBER),
            );
            ui.colored_label(MINT, "Intercept");
            ui.colored_label(AMBER, "Miss / blocked");
            ui.colored_label(RED, "Impact");
            ui.separator();
            let count = tape.events.partition_point(|e| e.time <= self.time);
            if count > 0 {
                let event = &tape.events[count - 1];
                ui.add(
                    egui::Label::new(
                        RichText::new(format!("{:.3}  {}", seconds(event.time), event.detail))
                            .monospace()
                            .color(color(event.kind)),
                    )
                    .truncate(),
                );
            }
        });
    }
    pub fn show(&mut self, ctx: &egui::Context, sim: &Combat) -> bool {
        let tape = sim.tape.as_ref().unwrap();
        if self.running {
            let dt = ctx.input(|i| i.stable_dt).min(0.1);
            self.advance(tape, sim.now_us, (dt * self.speed * 1e6) as u64);
            ctx.request_repaint();
        }
        let mut exit = false;
        egui::TopBottomPanel::bottom("rec_transport").show(ctx, |ui| {
            ui.add_space(6.);
            ui.horizontal(|ui| {
                ui.label(RichText::new("FLIGHT RECORDER").monospace().color(AMBER));
                ui.label(sim.level.name());
                ui.colored_label(MUTED, sim.outcome());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    exit = ui.button("Back to bridge").clicked();
                    ui.checkbox(&mut self.overlay, "Last sensor read");
                });
            });
            self.controls(ui, tape, sim.now_us);
            ui.add_space(6.);
        });
        let index = tape.revision(self.time);
        let rev = &tape.revisions[index];
        if self.world.as_ref().is_none_or(|w| w.now_us != self.time) {
            self.world = Some(self.tracks.reconstruct(sim, self.time));
        }
        let read = rev
            .reads
            .partition_point(|&(t, _)| t <= self.time)
            .checked_sub(1)
            .map(|i| rev.reads[i].1);
        let ghost = if self.overlay
            && let Some(t) = read
        {
            if self.observed.as_ref().is_none_or(|w| w.now_us != t) {
                self.observed = Some(sim.replay_at(t));
            }
            self.observed.as_ref()
        } else {
            None
        };
        let mut frame = Recorded {
            observed: ghost,
            tape,
            time: self.time,
            breaks: &mut self.breaks,
            last_line: &mut self.last_line,
            seek: None,
        };
        self.bridge.draw(
            ctx,
            self.world.as_mut().unwrap(),
            crate::bridge::Mode::Replay(&mut frame),
            &mut self.tracks,
        );
        if let Some(t) = frame.seek {
            self.seek(t);
        }
        exit
    }
}

pub struct Recorded<'a> {
    pub observed: Option<&'a Combat>,
    tape: &'a Tape,
    time: u64,
    breaks: &'a mut BTreeSet<(usize, usize)>,
    last_line: &'a mut Option<(usize, usize)>,
    seek: Option<u64>,
}
impl Recorded<'_> {
    pub fn source(&mut self, ui: &mut egui::Ui) {
        let index = self.tape.revision(self.time);
        let rev = &self.tape.revisions[index];
        let line = rev
            .lines
            .partition_point(|&(t, _)| t <= self.time)
            .checked_sub(1)
            .map_or(0, |i| rev.lines[i].1);
        let moved = *self.last_line != Some((index, line));
        *self.last_line = Some((index, line));
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!(
                    "controller.{}  /  L{line}",
                    rev.program.language.extension()
                ))
                .monospace()
                .color(AMBER),
            );
            ui.separator();
            ui.label(RichText::new(format!("Deployed {:.3} s", seconds(rev.start))).color(MUTED));
            if !self.breaks.is_empty() && ui.small_button("Clear breaks").clicked() {
                self.breaks.clear();
            }
        });
        ui.label(
            RichText::new("Click a line number to toggle a replay breakpoint")
                .small()
                .color(MUTED),
        );
        let style = crate::code_input::source_style(rev.program.language);
        let h = ui.available_height();
        egui::ScrollArea::both()
            .id_salt("recorded_source")
            .max_height(h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.;
                for (n, row) in rev.program.source.lines().enumerate() {
                    let number = n + 1;
                    let key = (index, number);
                    let set = self.breaks.contains(&key);
                    let active = line == number;
                    let row = ui.horizontal(|ui| {
                        let tag = format!(
                            "{} {:>3}",
                            if set {
                                "●"
                            } else if active {
                                "▶"
                            } else {
                                " "
                            },
                            number
                        );
                        let button =
                            egui::Button::new(RichText::new(tag).monospace().color(if set {
                                RED
                            } else if active {
                                AMBER
                            } else {
                                MUTED
                            }))
                            .frame(false);
                        if ui.add_sized([49., 20.], button).clicked() && !self.breaks.remove(&key) {
                            self.breaks.insert(key);
                        }
                        let mut job =
                            egui_code_editor::highlighting::highlight(ui.ctx(), &style, row);
                        if active {
                            for section in &mut job.sections {
                                section.format.background = BAND;
                            }
                        }
                        ui.add(egui::Label::new(job).extend());
                    });
                    if active && moved {
                        row.response.scroll_to_me(None);
                    }
                }
            });
    }

    pub fn history(&mut self, ui: &mut egui::Ui) {
        let tape = self.tape;
        let count = tape.events.partition_point(|e| e.time <= self.time);
        ui.label(
            RichText::new("TIME        LINE     COMMAND / RESULT")
                .monospace()
                .small()
                .color(MUTED),
        );
        egui::ScrollArea::vertical()
            .id_salt("history")
            .show_rows(ui, 18., count, |ui, range| {
                for i in range {
                    let e = &tape.events[count - 1 - i];
                    let text = format!("{:07.3}   {:>4}   {}", seconds(e.time), e.line, e.detail);
                    let label =
                        egui::Label::new(RichText::new(text).monospace().color(color(e.kind)))
                            .truncate()
                            .sense(egui::Sense::click());
                    if ui.add(label).on_hover_text(&e.detail).clicked() {
                        self.seek = Some(e.time);
                    }
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn post_encounter_breakpoints_and_rendering() {
        let mut sim = Combat::default();
        assert!(Playback::open(&sim).is_none());
        sim.pending = Some(crate::controller::compile("n = 1\nn = 2\nsleep(60)").unwrap());
        for _ in 0..600 {
            sim.step();
        }
        let mut player = Playback::open(&sim).unwrap();
        let tape = sim.tape.as_ref().unwrap();
        let rev = tape.revision(0);
        player.breaks.insert((rev, 2));
        let stop = tape.visit(0, true, Some(&player.breaks)).unwrap();
        player.seek(0);
        player.running = true;
        player.advance(tape, sim.now_us, sim.now_us);
        assert_eq!(player.time, stop);
        assert!(!player.running);
        assert_eq!(
            tape.visit(sim.now_us, false, Some(&player.breaks)),
            Some(stop)
        );
        let ctx = egui::Context::default();
        for time in [stop, sim.now_us, 0] {
            player.seek(time);
            if time == sim.now_us {
                player.bridge.commands();
            }
            let output = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1440., 900.),
                    )),
                    ..Default::default()
                },
                |ctx| {
                    assert!(!player.show(ctx, &sim));
                },
            );
            assert!(!output.shapes.is_empty());
            assert_eq!(player.world.as_ref().unwrap().now_us, time);
        }
    }
}
