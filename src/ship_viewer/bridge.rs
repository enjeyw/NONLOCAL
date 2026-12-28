use super::*;

const ORBIT_DISTANCE: f32 = 46.;

pub struct ShipView {
    pub(super) bench: Bench,
    rotating: bool,
}
impl Default for ShipView {
    fn default() -> Self {
        let mut bench = Bench::default();
        bench.embedded = true;
        bench.ship();
        bench.moving = false;
        bench.tint = [0.60, 0.74, 0.80, 2.];
        bench.system = 0.53;
        bench.hull = 0.40;
        bench.hidden = 0.022;
        let mut view = Self {
            bench,
            rotating: true,
        };
        view.fit();
        view
    }
}
// Standalone presentation mode. Orbit the ship at a fixed camera distance.
pub(super) fn turntable(
    mut ctx: EguiContexts,
    mut ship: Local<ShipView>,
    mut initialized: Local<bool>,
    time: Res<Time<Real>>,
) -> Result {
    let ctx = ctx.ctx_mut()?;
    if !*initialized {
        *initialized = true;
        let s = &mut ship.bench;
        s.aim = AIM_AFT;
        s.telemetry = [0.13, 0.82, 0.47, 8.];
        s.drive_seconds = crate::sim::JUMP_US as f32 / 1e6;
        s.review = true;
    }
    if ctx.input(|i| i.key_pressed(egui::Key::Space)) {
        ship.rotating = !ship.rotating;
    }
    let dt = time.delta_secs();
    ship.advance_orbit(ctx, dt);
    egui::CentralPanel::default()
        .frame(egui::Frame::NONE.fill(Color32::from_rgb(9, 15, 18)))
        .show(ctx, |ui| ship.bench.viewport(ui, dt, None));
    Ok(())
}

impl ShipView {
    fn fit(&mut self) {
        let s = &mut self.bench;
        s.select(None);
        s.selected = None;
        s.kestrel_iso();
        s.zoom = 0.95;
        s.fixed_eye_distance = Some(ORBIT_DISTANCE);
    }

    fn advance_orbit(&mut self, ctx: &egui::Context, dt: f32) {
        if self.rotating && !ctx.input(|i| i.pointer.any_down()) {
            let yaw = &mut self.bench.yaw;
            *yaw = (*yaw - dt * std::f32::consts::TAU / 48.).rem_euclid(std::f32::consts::TAU);
            ctx.request_repaint();
        }
    }
    pub fn show(&mut self, ui: &mut egui::Ui, sim: &crate::Combat) {
        let previous = self.bench.selected;
        let s = &mut self.bench;
        let mut fit = false;
        ui.horizontal_wrapped(|ui| {
            let plan = s.plan.as_ref().unwrap();
            egui::ComboBox::from_id_salt("system")
                .width(178.)
                .selected_text(
                    s.selected
                        .map_or("Kestrel · Assembly", |i| plan.names[i].as_str()),
                )
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut s.selected, None, "Assembly");
                    for (i, name) in plan.names.iter().enumerate() {
                        ui.selectable_value(&mut s.selected, Some(i), name);
                    }
                });
            if s.selected != previous && s.focus.is_some() {
                s.select(s.selected);
            }
            fit = ui.button("Fit").clicked();
            if ui.button("Side").clicked() {
                self.rotating = false;
                s.fixed_eye_distance = None;
                s.yaw = 0.;
                s.pitch = 0.;
                s.zoom = 1.;
                s.pan = egui::Vec2::ZERO;
            }
            if ui.button("End").clicked() {
                self.rotating = false;
                s.fixed_eye_distance = None;
                s.yaw = std::f32::consts::FRAC_PI_2;
                s.pitch = 0.;
                s.zoom = 1.;
                s.pan = egui::Vec2::ZERO;
            }
            if ui
                .add_enabled(
                    s.selected.is_some(),
                    egui::Button::new(if s.focus.is_some() {
                        "Assembly"
                    } else {
                        "Isolate"
                    }),
                )
                .clicked()
            {
                s.select(if s.focus.is_some() { None } else { s.selected });
            }
            let label = if self.rotating {
                "Stop rotation"
            } else {
                "Start rotation"
            };
            if ui.button(label).clicked() {
                self.rotating = !self.rotating;
                s.fixed_eye_distance = Some(ORBIT_DISTANCE);
            }
        });
        if fit {
            self.fit();
        }
        let dt = ui.input(|i| i.stable_dt);
        self.advance_orbit(ui.ctx(), dt);
        let s = &mut self.bench;
        s.sync_ship(sim);
        ui.separator();
        egui::TopBottomPanel::bottom("cad-hint").exact_height(23.).show_inside(ui,|ui|{
            ui.label(RichText::new("Drag to rotate   ·   Right drag to pan   ·   Scroll to zoom   ·   Click to inspect").monospace().size(11.).color(DIM));
        });
        s.viewport(ui, dt, Some(sim));
    }
}

impl Bench {
    pub(super) fn sync_ship(&mut self, sim: &crate::Combat) {
        let s = self;
        // The first installed bay is ventral. The CAD stores dorsal first.
        for (aim, heading) in s
            .aim
            .iter_mut()
            .rev()
            .zip(std::iter::once(sim.turret).chain(sim.extra_bays.iter().map(|b| b.heading)))
        {
            aim[0] = (sim.ship_heading - heading).to_degrees();
        }
        s.telemetry = telemetry(sim);
        s.drive_seconds = if sim.level == crate::Level::Interdiction {
            sim.now_us.min(crate::sim::JUMP_US) as f32 / 1e6
        } else {
            0.
        };
    }
}

// Linear RGB for the moving turret, then charge in cells per parallel bank.
fn telemetry(sim: &crate::Combat) -> [f32; 4] {
    let (_, _, _, state) = crate::bridge::bays(sim).next().unwrap();
    let rgb = egui::Rgba::from(crate::bridge::weapon_color(state));
    let gain = if state == "Firing" { 2.2 } else { 1. };
    let cells = (sim.energy / crate::sim::CAPACITY_MJ).clamp(0., 1.) as f32 * 8.;
    [rgb.r() * gain, rgb.g() * gain, rgb.b() * gain, cells]
}

fn reading(id: usize, sim: &crate::Combat, note: &str) -> String {
    use crate::sim::{CAPACITY_MJ, JUMP_US, SHOT_MJ, jump_coils};
    let spec = sim.ship.spec();
    match id {
        0 => format!("{:.1} MW output", spec.power_mw),
        1 => format!(
            "{:.1} / {:.0} MJ\n{} shots available",
            sim.energy,
            CAPACITY_MJ,
            (sim.energy / SHOT_MJ) as u32
        ),
        2 => format!(
            "{:.0} m  /  {} tracks",
            spec.optics,
            sim.contacts
                .iter()
                .filter(|c| c.pos.length() <= spec.optics)
                .count()
        ),
        3 => format!("96 m  /  {:.0}% integrity", sim.hull),
        5 => "Offline  /  3 engine bells".into(),
        7 => "Offline  /  4 focus rings".into(),
        9 => crate::bridge::bays(sim)
            .map(|(name, actual, desired, state)| {
                if sim.extra_bays.is_empty() {
                    format!("{actual:03.0}° → {desired:03.0}°  {state}\nDorsal mount vacant")
                } else {
                    format!("{name:<7} {actual:03.0}° → {desired:03.0}°  {state}")
                }
            })
            .collect::<Vec<_>>()
            .join("\n"),
        15 if sim.level == crate::Level::Interdiction => format!(
            "{} / 4 coils online\n{:.1} s remaining",
            jump_coils(sim.now_us),
            JUMP_US.saturating_sub(sim.now_us) as f64 / 1e6
        ),
        15 => "Offline  /  0 of 4 coils online".into(),
        _ => note.replace(", ", "\n"),
    }
}

pub(super) fn callouts(
    p: &egui::Painter,
    rect: Rect,
    s: &Bench,
    view: &View,
    sim: &crate::Combat,
    hover: Option<usize>,
) {
    let Some(plan) = s.plan.as_ref() else { return };
    let active = s.focus.or(hover).or(s.selected);
    let anchor = |id: usize| {
        let point = match id {
            // The bounding centres of paired assemblies lie in empty space.
            1 => {
                let bank = Vec3::new(-0.05, -0.256, 0.59);
                let opposite = bank.with_z(-bank.z);
                if view.project(bank).z > view.project(opposite).z {
                    bank
                } else {
                    opposite
                }
            }
            4 => Vec3::new(-3.2, 1., 1.),
            5 => Vec3::new(-4.6, -0.255, 0.),
            6 => Vec3::new(-2., 0.249, 0.144),
            7 => Vec3::new(3.8, 0., 0.),
            8 => Vec3::new(-3.7, -0.44, -0.44),
            9 => Vec3::new(TURRET_X, -0.682, 0.),
            11 => Vec3::new(1.3, 0.132, -0.605),
            15 => Vec3::new(-2.25, 1.15, 0.21),
            _ => s.frame(id).0,
        };
        let a = view.project(point);
        pos2(a.x, a.y)
    };
    let mut ids = vec![15, 7, 1, 9];
    for id in [s.selected, active].into_iter().flatten() {
        if ids.contains(&id) {
            continue;
        }
        let a = anchor(id);
        if let Some(slot) = ids
            .iter_mut()
            .filter(|i| Some(**i) != s.selected)
            .min_by(|i, j| {
                anchor(**i)
                    .distance_sq(a)
                    .total_cmp(&anchor(**j).distance_sq(a))
            })
        {
            *slot = id;
        }
    }
    if s.focus.is_some() || rect.width() < 425. || rect.height() < 235. {
        ids = vec![active.unwrap_or(1)];
    }
    for (row, pair) in ids.chunks_mut(2).enumerate() {
        pair.sort_by(|&i, &j| anchor(i).x.total_cmp(&anchor(j).x));
        for (col, &id) in pair.iter().enumerate() {
            let a = anchor(id);
            let highlight = Some(id) == active;
            if !rect.contains(a) && !highlight {
                continue;
            }
            let right = col == 1;
            let x = if right {
                rect.right() - 12.
            } else {
                rect.left() + 12.
            };
            let y = if row == 0 {
                rect.top() + 16.
            } else {
                rect.bottom() - 49.
            };
            let ink = if highlight { CYAN } else { crate::bridge::INK };
            let accent = match id {
                1 => crate::bridge::MINT,
                3 => crate::bridge::hull_color(sim),
                9 => crate::bridge::bays(sim)
                    .next()
                    .map_or(DIM, |(_, _, _, state)| crate::bridge::weapon_color(state)),
                15 if sim.level == crate::Level::Interdiction
                    && crate::sim::jump_coils(sim.now_us) > 0 =>
                {
                    crate::bridge::MINT
                }
                5 | 7 | 15 => Color32::from_rgb(192, 101, 91),
                _ => DIM,
            };
            let line = ink.gamma_multiply(if highlight { 0.85 } else { 0.5 });
            let align = if right {
                Align2::RIGHT_TOP
            } else {
                Align2::LEFT_TOP
            };
            let title = plan.names[id].to_uppercase();
            let body = reading(id, sim, &plan.notes[id]);
            let mut bounds = p.text(pos2(x, y), align, title, FontId::monospace(12.), ink);
            bounds = bounds.union(p.text(
                pos2(x, y + 16.),
                align,
                body,
                FontId::monospace(11.),
                if highlight && id != 1 { ink } else { accent },
            ));
            if rect.contains(a) && !bounds.expand(5.).contains(a) {
                let dir = if right { -1. } else { 1. };
                let start = pos2(
                    x + dir * 10.,
                    if row == 0 {
                        bounds.bottom() + 5.
                    } else {
                        bounds.top() - 5.
                    },
                );
                let elbow = start + vec2(dir * 32., 0.);
                p.line_segment([start, elbow], (1., line));
                p.line_segment([elbow, a], (1., line));
                p.circle_filled(a, 2.2, if highlight { ink } else { accent });
            }
        }
    }
}

#[test]
fn starter_kestrel_only_has_a_ventral_gun() {
    let sim = crate::Combat::with_ship(
        crate::Level::Interdiction,
        crate::loadout::ShipClass::Kestrel,
    );
    assert_eq!(sim.snapshot.weapons.len(), 1);
    assert_eq!(crate::bridge::bays(&sim).next().unwrap().0, "VENTRAL");
    let view = ShipView::default();
    let joints: Vec<_> = view
        .bench
        .parts
        .iter()
        .filter(|m| m.joint != 0)
        .map(|m| m.joint)
        .collect();
    assert_eq!(joints, [2, 4]);
    let cells = &view.bench.parts[1];
    for index in 1..=8 {
        let mut sides = [false; 2];
        for (edges, id) in &cells.light_groups {
            if *id == index {
                let point = cells.points[cells.edges[edges.start].0];
                sides[usize::from(point.z > 0.)] = true;
            }
        }
        assert_eq!(sides, [true, true]);
    }
}

#[test]
fn cad_uses_charge_and_weapon_state() {
    let mut sim = crate::Combat::with_ship(
        crate::Level::Interdiction,
        crate::loadout::ShipClass::Kestrel,
    );
    sim.controls.heading = sim.turret;
    let ready = telemetry(&sim);
    assert_eq!(ready[3], 8.);
    assert!(ready[1] > ready[0]);
    sim.energy = crate::sim::CAPACITY_MJ * 0.5625;
    sim.controls.heading += 1.;
    let slewing = telemetry(&sim);
    assert_eq!(slewing[3], 4.5);
    assert!(slewing[0] > slewing[1] && slewing[1] > slewing[2]);
    sim.beam = Some((Vec2::X, sim.tick, true));
    assert!(telemetry(&sim)[2] > 1.);
    sim.tick += 3;
    assert_eq!(telemetry(&sim), slewing);
    sim.energy = 0.;
    assert_eq!(telemetry(&sim)[3], 0.);
}

#[test]
fn fitted_view_exposes_ventral_turret() {
    let s = ShipView::default().bench;
    let rotation = Quat::from_rotation_x(s.pitch) * Quat::from_rotation_y(s.yaw);
    let to_eye = rotation.inverse() * Vec3::Z;
    assert!(to_eye.y > 0. && to_eye.x < 0.);
    let pivot = Vec3::new(TURRET_X, -0.682, 0.);
    let hit = View::cast_ray(
        &s.parts,
        Quat::IDENTITY,
        pivot + to_eye * 10.,
        -to_eye,
        &turret_transforms(AIM_AFT),
    );
    assert_eq!(hit, Some(9));
}

#[test]
fn orbit_pauses_in_place_and_keeps_its_scale() {
    let mut ship = ShipView::default();
    let ctx = egui::Context::default();
    let start = ship.bench.yaw;
    let zoom = ship.bench.zoom;
    ship.advance_orbit(&ctx, 12.);
    let quarter = ship.bench.yaw;
    assert!(
        (quarter - (start - std::f32::consts::FRAC_PI_2).rem_euclid(std::f32::consts::TAU)).abs()
            < 1e-5
    );
    ship.rotating = false;
    ship.advance_orbit(&ctx, 12.);
    assert_eq!(ship.bench.yaw, quarter);
    ship.rotating = true;
    ship.advance_orbit(&ctx, 36.);
    assert!((ship.bench.yaw - start).abs() < 1e-5);
    assert_eq!(ship.bench.zoom, zoom);
    assert_eq!(ship.bench.fixed_eye_distance, Some(ORBIT_DISTANCE));
}
