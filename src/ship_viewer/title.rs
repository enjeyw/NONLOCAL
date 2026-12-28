//! Title and encounter transitions share the bridge's GPU geometry and telemetry.
use super::*;
use crate::loadout::ShipClass;
use egui::{Key, Stroke};

#[derive(Resource, Default, PartialEq)]
pub(crate) enum Screen {
    #[default]
    Menu,
    Loading(Level, ShipClass),
    Boot,
    Preparing {
        deploy: bool,
    },
    Entering,
    Bridge,
}

pub(crate) struct Title {
    ship: Bench,
    index: usize,
    elapsed: f32,
    transition: f32,
    started: bool,
}

impl Default for Title {
    fn default() -> Self {
        let mut ship = Bench::default();
        ship.embedded = true;
        ship.load_ship(true);
        // Mode 3 uses the title lighting pass. The bridge retains its telemetry palette.
        ship.tint = [0.72, 0.88, 1., 3.];
        ship.hidden = 0.055;
        ship.width = 0.93;
        Self {
            ship,
            index: 0,
            elapsed: 0.,
            transition: 0.,
            started: false,
        }
    }
}

struct Shot {
    name: &'static str,
    detail: &'static str,
    center: [f32; 3],
    yaw: f32,
    pitch: f32,
    roll: f32,
    span: f32,
}

const SHOTS: [Shot; 7] = [
    Shot {
        name: "RESONANCE CANNON",
        detail: "1 chamber  /  4 focus rings  /  offline",
        center: [4.66, 0., 0.],
        yaw: -1.34,
        pitch: 0.105,
        roll: -0.42,
        span: 1.54,
    },
    Shot {
        name: "JUMP DRIVE",
        detail: "",
        center: [-2.25, 0.81, 0.73],
        yaw: 1.28,
        pitch: 0.19,
        roll: 0.21,
        span: 1.83,
    },
    Shot {
        name: "CREW QUARTERS",
        detail: "4 pressure vessels  /  6.2 m each",
        center: [-0.98, 0.81, 0.],
        yaw: -1.06,
        pitch: 0.26,
        roll: -0.84,
        span: 1.71,
    },
    Shot {
        name: "MAIN DRIVES",
        detail: "3 engine bells   /   offline",
        center: [-4.62, 0., 0.],
        yaw: 1.31,
        pitch: 0.27,
        roll: 0.43,
        span: 1.54,
    },
    Shot {
        name: "EXOTIC MATTER VESSEL",
        detail: "3.2 m capsule   /   3 field coils",
        // Look through the truss beside the injector, keeping both frame rings in view.
        center: [-1.02, 0., 0.],
        yaw: 0.22,
        pitch: 0.08,
        roll: 0.64,
        span: 2.12,
    },
    Shot {
        name: "VENTRAL TURRET",
        detail: "",
        center: [2.2, -0.68, 0.],
        yaw: 0.54,
        pitch: -0.42,
        roll: -0.36,
        span: 1.04,
    },
    Shot {
        name: "CAPACITOR BANK",
        detail: "",
        center: [-0.24, -0.26, 0.52],
        yaw: 0.94,
        pitch: -0.28,
        roll: -0.63,
        span: 1.65,
    },
];

const BLACK: Color32 = Color32::from_rgb(3, 4, 5);
const WHITE: Color32 = Color32::from_rgb(230, 231, 227);
const SECONDARY: Color32 = Color32::from_rgb(157, 163, 164);

fn shade_menu(p: &egui::Painter, rect: Rect) {
    const STEPS: u32 = 32;
    let mut mesh = egui::Mesh::default();
    for i in 0..=STEPS {
        let t = i as f32 / STEPS as f32;
        let x = rect.left() + rect.width() * 0.68 * t;
        let fade = t * t * (3. - 2. * t);
        let color = BLACK.gamma_multiply(0.93 * (1. - fade));
        mesh.colored_vertex(pos2(x, rect.top()), color);
        mesh.colored_vertex(pos2(x, rect.bottom()), color);
        if i > 0 {
            let n = 2 * i;
            mesh.add_triangle(n - 2, n, n - 1);
            mesh.add_triangle(n - 1, n, n + 1);
        }
    }
    p.add(egui::Shape::mesh(mesh));
}

// The outlines share a cap height. Round letters overshoot the baseline slightly.
fn wordmark(p: &egui::Painter, origin: egui::Pos2, height: f32) {
    let mut x = 0.;
    for c in "NONLOCAL".chars() {
        let at = |u: f32, v: f32| origin + vec2(x + u, v) * height;
        let fill = |pts: &[(f32, f32)]| {
            p.add(egui::Shape::convex_polygon(
                pts.iter().map(|&(u, v)| at(u, v)).collect(),
                WHITE,
                Stroke::NONE,
            ));
        };
        let block = |l, t, r, b| {
            p.rect_filled(Rect::from_min_max(at(l, t), at(r, b)), 0., WHITE);
        };
        x += match c {
            'N' => {
                block(0., 0., 0.215, 1.);
                fill(&[(0., 0.), (0.225, 0.), (0.87, 1.), (0.645, 1.)]);
                block(0.655, 0., 0.87, 1.);
                0.94
            }
            'L' => {
                block(0., 0., 0.23, 1.);
                block(0., 0.8, 0.69, 1.);
                0.72
            }
            'A' => {
                fill(&[(0., 1.), (0.36, 0.), (0.59, 0.), (0.24, 1.)]);
                fill(&[(0.38, 0.), (0.61, 0.), (0.97, 1.), (0.73, 1.)]);
                block(0.24, 0.63, 0.73, 0.81);
                1.01
            }
            'O' | 'C' => {
                let mut mesh = egui::Mesh::default();
                let gap = if c == 'C' { 0.35 } else { 0. };
                for j in 0..=96 {
                    let (sn, cs) =
                        (gap + (std::f32::consts::TAU - 2. * gap) * j as f32 / 96.).sin_cos();
                    for (a, b) in [(0.49, 0.518), (0.256, 0.321)] {
                        mesh.colored_vertex(at(0.49 + a * cs, 0.5 + b * sn), WHITE);
                    }
                    if j > 0 {
                        let i = j * 2;
                        mesh.add_triangle(i - 2, i - 1, i);
                        mesh.add_triangle(i, i - 1, i + 1);
                    }
                }
                p.add(egui::Shape::mesh(mesh));
                if c == 'C' { 0.96 } else { 1.045 }
            }
            _ => unreachable!(),
        };
    }
}

fn arrow(p: &egui::Painter, center: egui::Pos2, direction: f32, ink: Color32) {
    let d = vec2(7. * direction, 0.);
    let pen = Stroke::new(1.3_f32, ink);
    p.line_segment([center - d, center + d], pen);
    for sign in [-1., 1.] {
        p.line_segment(
            [center + d, center + vec2(1.5 * direction, sign * 5.5)],
            pen,
        );
    }
}

impl Title {
    fn next(&mut self, index: usize) {
        self.index = index % SHOTS.len();
        self.elapsed = 0.;
    }

    fn image(&mut self, p: &egui::Painter, rect: Rect, sim: &Combat) -> String {
        let shot = &SHOTS[self.index];
        if sim.ship != ShipClass::Kestrel {
            return sim.ship.spec().role.into();
        }
        let s = &mut self.ship;
        s.sync_ship(sim);
        let phase = self.elapsed / 14.;
        let view = View {
            rect: rect.translate(vec2(rect.width() * 0.205, 0.)),
            center: Vec3::from_array(shot.center),
            rotation: Quat::from_rotation_z(shot.roll)
                * Quat::from_rotation_x(shot.pitch + 0.05 * phase)
                * Quat::from_rotation_y(shot.yaw + 0.108 * (phase - 0.5)),
            scale: rect.height().min(rect.width() * 0.8) * 1.54 / shot.span,
            eye_distance: Some(14.),
        };
        paint(p, rect, s, &view, 0., None);
        match self.index {
            1 => format!(
                "{:02} / 04 coils online",
                crate::sim::jump_coils((s.drive_seconds * 1e6) as u64)
            ),
            5 => {
                let (_, actual, _, state) = crate::bridge::bays(sim).next().unwrap();
                format!("780 m range   /   {actual:03.0}°   /   {state}")
            }
            6 => format!(
                "{:.1} / {:.0} MJ   /   {:.0} MJ per shot",
                sim.energy,
                crate::sim::CAPACITY_MJ,
                crate::sim::SHOT_MJ
            ),
            _ => shot.detail.into(),
        }
    }

    pub(crate) fn show(
        &mut self,
        ctx: &egui::Context,
        screen: &mut Screen,
        sim: &Combat,
        hangar: &mut loadout::Hangar,
        playback: &mut Option<replay::Playback>,
    ) -> bool {
        let mut quit = false;
        let dt = ctx.input(|i| i.stable_dt.min(0.1));
        let loading = matches!(screen, Screen::Loading(..) | Screen::Boot);
        let entering = loading || *screen == Screen::Entering;
        let kestrel = sim.ship == ShipClass::Kestrel;
        self.elapsed += dt;
        if loading {
            self.next(self.index + 1);
            self.transition = 0.;
        } else if entering {
            self.transition += dt;
        } else {
            self.transition = 0.;
            if self.elapsed >= 14. || ctx.input(|i| i.key_pressed(Key::ArrowRight)) {
                self.next(self.index + 1);
            } else if ctx.input(|i| i.key_pressed(Key::ArrowLeft)) {
                self.next(self.index + SHOTS.len() - 1);
            }
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(BLACK))
            .show(ctx, |ui| {
                let r = ui.max_rect();
                let p = ui.painter().clone();
                let w = r.width();
                let h = r.height();
                let x = r.left() + w * 0.065;
                let y = r.top() + h * 0.095;
                let detail = self.image(&p, r, sim);
                if !kestrel {
                    loadout::blueprint(
                        ui,
                        Rect::from_min_max(
                            r.left_top() + vec2(w * 0.44, h * 0.06),
                            r.right_bottom() - vec2(w * 0.03, h * 0.06),
                        ),
                        sim.ship,
                    );
                }
                shade_menu(&p, r);
                let visibility = if entering {
                    1.
                } else {
                    ((14. - self.elapsed).min(self.elapsed) / 0.85).clamp(0., 1.)
                };
                p.rect_filled(r, 0., BLACK.gamma_multiply(1. - visibility));
                let text = |pos: egui::Pos2, label: &str, size: f32, color| {
                    p.text(pos, Align2::LEFT_TOP, label, FontId::monospace(size), color)
                };
                let unit = (w * 0.026).min(h * 0.054).clamp(16., 42.);
                let column = (unit * 7.38).max(204.).min(w * 0.72);
                let rule = Stroke::new(0.8_f32, Color32::from_gray(66));
                wordmark(&p, pos2(x, y), unit);
                let base = r.top() + h * 0.385;
                let step = (h * 0.059).clamp(23., 54.);
                let action = |ui: &mut egui::Ui, i: usize, label: &str, primary: bool| {
                    let area =
                        Rect::from_min_size(pos2(x, base + i as f32 * step), vec2(column, step));
                    let response = ui
                        .interact(area, ui.id().with(("action", i)), egui::Sense::click())
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    let active = response.hovered() || response.has_focus();
                    let ink = if active || primary { WHITE } else { SECONDARY };
                    if i == 0 {
                        p.line_segment([area.left_top(), area.right_top()], rule);
                    }
                    p.line_segment([area.left_bottom(), area.right_bottom()], rule);
                    let anchor = area.left_center();
                    if active {
                        p.rect_filled(area, 0., WHITE);
                    }
                    let fg = if active { BLACK } else { ink };
                    p.text(
                        anchor + vec2(5., 0.),
                        Align2::LEFT_CENTER,
                        format!("{:02}", i + 1),
                        FontId::monospace(11.),
                        if active { BLACK } else { SECONDARY },
                    );
                    p.text(
                        anchor + vec2(38., -1.),
                        Align2::LEFT_CENTER,
                        label,
                        FontId::proportional((step * 0.34).clamp(13., 18.)),
                        fg,
                    );
                    if primary || active {
                        arrow(&p, area.right_center() - vec2(14., 0.), 1., fg);
                    }
                    response.clicked()
                };
                let enter = ctx.input(|i| i.key_pressed(Key::Enter) && i.focused)
                    && ctx.memory(|m| m.focused().is_none());
                if loading {
                    text(pos2(x, base), "LOADING", 12., SECONDARY);
                    text(pos2(x, base + 26.), sim.level.name(), 20., WHITE);
                    *screen = Screen::Preparing {
                        deploy: matches!(screen, Screen::Loading(..)),
                    };
                } else if entering {
                    text(pos2(x, base), "ENTERING BRIDGE", 12., SECONDARY);
                    text(pos2(x, base + 26.), sim.level.name(), 20., WHITE);
                    if action(ui, 2, "Skip", false) || enter || self.transition >= 1.8 {
                        self.started = true;
                        self.transition = 0.;
                        *screen = Screen::Bridge;
                    }
                } else {
                    if action(
                        ui,
                        0,
                        if self.started {
                            "Return to bridge"
                        } else {
                            "Enter bridge"
                        },
                        true,
                    ) || enter
                    {
                        *screen = if self.started {
                            Screen::Bridge
                        } else {
                            Screen::Boot
                        };
                    }
                    if action(ui, 1, "Loadout", false) {
                        hangar.open(sim.ship);
                    }
                    if sim.complete && action(ui, 2, "Flight recorder", false) {
                        *playback = replay::Playback::open(sim);
                    }
                    if action(ui, if sim.complete { 3 } else { 2 }, "Quit", false) {
                        quit = true;
                    }
                }
                let foot = r.bottom() - h * 0.09;
                let label = if kestrel {
                    SHOTS[self.index].name
                } else {
                    sim.ship.spec().name
                };
                let top = foot - 72.;
                if kestrel {
                    text(
                        pos2(x, top),
                        &format!(
                            "KESTREL    /    FIG. {:02} / {:02}",
                            self.index + 1,
                            SHOTS.len()
                        ),
                        11.,
                        SECONDARY,
                    );
                    for direction in [-1, 1] {
                        let center = pos2(
                            x + column + if direction < 0 { -50. } else { -14. },
                            top + 6.,
                        );
                        let response = ui
                            .interact(
                                Rect::from_center_size(center, vec2(34., 30.)),
                                ui.id().with(("browse", direction)),
                                egui::Sense::click(),
                            )
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                        arrow(
                            &p,
                            center,
                            direction as f32,
                            if response.hovered() || response.has_focus() {
                                WHITE
                            } else {
                                SECONDARY
                            },
                        );
                        let index =
                            (self.index as i32 + direction).rem_euclid(SHOTS.len() as i32) as usize;
                        if response.clicked() {
                            self.next(index);
                        }
                        response.on_hover_text(SHOTS[index].name);
                    }
                }
                p.line_segment([pos2(x, top + 26.), pos2(x + column, top + 26.)], rule);
                text(pos2(x, top + 38.), label, 14., WHITE);
                text(pos2(x, top + 60.), &detail, 12., SECONDARY);
            });
        ctx.request_repaint();
        quit
    }
}

#[test]
fn title_browses_then_enters_and_resumes_without_resetting() {
    let mut title = Title::default();
    let ctx = egui::Context::default();
    let sim = Combat::initial(Level::Interdiction, ShipClass::Kestrel);
    let mut hangar = loadout::Hangar::default();
    let mut playback = None;
    let frame = |title: &mut Title,
                 screen: &mut Screen,
                 key: Key,
                 hangar: &mut loadout::Hangar,
                 playback: &mut Option<replay::Playback>| {
        let mut input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0., 0.), vec2(1440., 900.))),
            ..default()
        };
        for pressed in [true, false] {
            input.events.push(egui::Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: default(),
            });
        }
        let _ = ctx.run(input, |ctx| {
            assert!(!title.show(ctx, screen, &sim, hangar, playback));
        });
    };
    let mut screen = Screen::Menu;
    for i in 1..=SHOTS.len() {
        frame(
            &mut title,
            &mut screen,
            Key::ArrowRight,
            &mut hangar,
            &mut playback,
        );
        assert_eq!(title.index, i % SHOTS.len());
    }
    frame(
        &mut title,
        &mut screen,
        Key::Enter,
        &mut hangar,
        &mut playback,
    );
    assert!(screen == Screen::Boot);
    frame(
        &mut title,
        &mut screen,
        Key::Space,
        &mut hangar,
        &mut playback,
    );
    assert!(matches!(screen, Screen::Preparing { deploy: false }));
    screen = Screen::Entering;
    frame(
        &mut title,
        &mut screen,
        Key::Enter,
        &mut hangar,
        &mut playback,
    );
    assert!(screen == Screen::Bridge);
    screen = Screen::Menu;
    frame(
        &mut title,
        &mut screen,
        Key::Enter,
        &mut hangar,
        &mut playback,
    );
    assert!(screen == Screen::Bridge);
}
