//! Shared GPU wireframe viewport for the bridge and inspection bench.
mod bridge;
mod title;
pub use bridge::ShipView;
pub(crate) use title::{Screen, Title};
mod cannon;
mod capture;
mod kestrel;
mod model;
mod render;
use super::*;
use bevy::post_process::bloom::Bloom;
use egui::{Align2, Color32, FontId, Rect, RichText, pos2, vec2};
use model::*;
use render::*;

const CYAN: Color32 = Color32::from_rgb(111, 229, 247);
const DIM: Color32 = Color32::from_rgb(134, 158, 169);
const CYAN_INK: [f32; 4] = [0.16, 0.72, 0.87, 0.];
const BG: Color32 = Color32::from_rgb(3, 6, 8);
const RULE: Color32 = Color32::from_rgb(36, 52, 62);

pub fn run() {
    let mut app = App::new();
    app.add_plugins(DefaultPlugins.set(WindowPlugin {
        primary_window: Some(Window {
            title: "NONLOCAL   /   Kestrel   •   Wireframe bench".into(),
            resolution: if capture::enabled() {
                bevy::window::WindowResolution::new(1600, 920).with_scale_factor_override(1.)
            } else {
                (1440, 900).into()
            },
            ..default()
        }),
        ..default()
    }))
    .add_plugins(EguiPlugin::default())
    .add_plugins(glow::ConsoleBloomPlugin)
    .add_systems(Startup, |mut commands: Commands| {
        commands.spawn((Camera2d, Msaa::Off, glow::settings()));
    })
    .init_resource::<capture::Review>()
    .add_systems(Update, capture::shoot);
    if std::env::args().any(|arg| arg == "--turntable") {
        app.add_systems(EguiPrimaryContextPass, bridge::turntable);
    } else {
        app.add_systems(EguiPrimaryContextPass, show);
    }
    app.run();
}

const TURRET_X: f32 = 2.2;
const AIM_AFT: [[f32; 2]; 2] = [[180., 9.], [180., 0.]];

// Each row stores azimuth and outward elevation in degrees.
fn turret_transforms(aim: [[f32; 2]; 2]) -> [Mat4; 4] {
    let mut joints = [Mat4::IDENTITY; 4];
    for (i, [yaw, pitch]) in aim.into_iter().enumerate() {
        let sign = if i == 0 { 1. } else { -1. };
        let base = Vec3::new(TURRET_X, sign * 0.682, 0.);
        let hinge = base + Vec3::X * 0.148;
        let around = |p: Vec3, q: Quat| Mat4::from_rotation_translation(q, p - q * p);
        joints[i] = around(base, Quat::from_rotation_y(-yaw.to_radians()));
        joints[i + 2] = joints[i] * around(hinge, Quat::from_rotation_z(sign * pitch.to_radians()));
    }
    joints
}

struct Bench {
    embedded: bool,
    telemetry: [f32; 4],
    selected: Option<usize>,
    cannon: cannon::Cannon,
    bow_view: bool,
    drive_seconds: f32,
    charging: bool,
    aim: [[f32; 2]; 2],
    mode: usize,
    preset: usize,
    perspective: bool,
    width: f32,
    hull: f32,
    system: f32,
    hidden: f32,
    bloom: f32,
    falloff: f32,
    density: usize,
    fixed_eye_distance: Option<f32>,
    yaw: f32,
    pitch: f32,
    pan: egui::Vec2,
    zoom: f32,
    center: Vec3,
    span: f32,
    scale: f32,
    focus: Option<usize>,
    moving: bool,
    time: f32,
    parts: std::sync::Arc<[Model]>,
    plan: Option<kestrel::Plan>,
    review: bool,
    tint: [f32; 4],
}
impl Default for Bench {
    fn default() -> Self {
        Self {
            embedded: false,
            telemetry: [0.; 4],
            selected: None,
            mode: 2,
            preset: 0,
            perspective: false,
            width: 0.66,
            hull: 0.34,
            system: 0.78,
            hidden: 0.085,
            bloom: 0.17,
            falloff: 0.25,
            density: 12,
            fixed_eye_distance: None,
            yaw: 0.57,
            pitch: 0.39,
            pan: egui::Vec2::ZERO,
            zoom: 1.,
            center: Vec3::ZERO,
            span: 10.6,
            scale: 1.,
            focus: None,
            moving: true,
            time: 0.,
            aim: [[0.; 2]; 2],
            cannon: default(),
            bow_view: false,
            drive_seconds: 0.,
            charging: false,
            parts: assembly(12).into(),
            plan: None,
            review: false,
            tint: CYAN_INK,
        }
    }
}
impl Bench {
    fn ship(&mut self) {
        self.load_ship(false);
    }
    fn load_ship(&mut self, closeup: bool) {
        let mut plan = kestrel::Plan::read();
        if self.embedded && crate::loadout::ShipClass::Kestrel.spec().bays == 1 {
            plan.ventral_only();
        }
        self.density = 12;
        self.parts = plan.build_mesh(self.density, closeup).into();
        self.plan = Some(plan);
        self.tint = [0.59, 0.82, 0.89, 1.];
        self.bloom = 0.19;
        self.falloff = 0.46;
        self.hull = 0.52;
        self.system = 0.81;
        self.hidden = 0.065;
        self.width = 0.77;
        self.span = 10.6;
        self.select(None);
        self.kestrel_iso();
    }
    fn kestrel_iso(&mut self) {
        // Keep the ventral turret clear of the forward solar array.
        self.perspective = false;
        self.yaw = 0.85;
        self.pitch = 0.158;
        self.pan = egui::Vec2::ZERO;
        self.zoom = if self.focus.is_some() { 1. } else { 1.36 };
    }
    fn frame(&self, i: usize) -> (Vec3, f32) {
        if self.plan.is_some() {
            self.parts[i].frame.unwrap()
        } else {
            (CENTERS[i], SPANS[i])
        }
    }

    fn select(&mut self, id: Option<usize>) {
        self.bow_view = false;
        self.focus = id;
        self.pan = egui::Vec2::ZERO;
        self.zoom = 1.;
    }
    fn bow(&mut self) {
        self.select(None);
        self.bow_view = true;
        self.preset = 0;
        self.perspective = false;
        self.yaw = -0.78;
        self.pitch = 0.24;
    }
    fn controls(&mut self, ui: &mut egui::Ui) {
        ui.spacing_mut().item_spacing = vec2(7., 6.);
        let label = |ui: &mut egui::Ui, t: &str| {
            ui.add_space(9.);
            ui.label(RichText::new(t).monospace().color(DIM));
            ui.separator();
        };
        ui.label(
            RichText::new("KESTREL   /   01")
                .monospace()
                .size(19.)
                .color(CYAN),
        );
        ui.horizontal(|ui| {
            if ui
                .selectable_label(self.plan.is_some(), "Full ship")
                .clicked()
            {
                self.ship();
            }
            if ui
                .selectable_label(self.plan.is_none(), "Test assembly")
                .clicked()
            {
                *self = default();
            }
        });
        if self.plan.is_some() {
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(RichText::new("RESONANCE CANNON").monospace().color(CYAN));
                if ui.selectable_label(self.bow_view, "Bow view").clicked() {
                    if self.bow_view {
                        self.select(None);
                    } else {
                        self.bow();
                    }
                }
            });
            self.cannon.controls(ui);
        }
        label(ui, "01    LINE VISIBILITY");
        ui.horizontal(|ui| {
            for (i, t) in ["Transparent", "Hidden line", "X-ray"].iter().enumerate() {
                ui.selectable_value(&mut self.mode, i, *t);
            }
        });
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.tint, [0.59, 0.82, 0.89, 1.], "Ice");
            ui.selectable_value(&mut self.tint, CYAN_INK, "Cyan");
            ui.selectable_value(&mut self.tint, [0.81, 0.81, 0.81, 1.], "Mono / red");
            ui.selectable_value(&mut self.tint, [1., 0.54, 0.19, 0.], "Amber");
        });
        ui.spacing_mut().slider_width = 111.;
        let slider = |ui: &mut egui::Ui, t: &str, v: &mut f32| {
            ui.add(egui::Slider::new(v, 0.0..=1.).fixed_decimals(2).text(t));
        };
        ui.add(
            egui::Slider::new(&mut self.width, 0.25..=2.)
                .fixed_decimals(2)
                .text("Width  px"),
        );
        slider(ui, "Structure", &mut self.hull);
        slider(ui, "Systems", &mut self.system);
        ui.add_enabled_ui(self.mode == 2, |ui| {
            slider(ui, "Occluded", &mut self.hidden)
        });
        slider(ui, "Depth fade", &mut self.falloff);
        slider(ui, "Bloom", &mut self.bloom);
        ui.add(egui::Slider::new(&mut self.density, 4..=24).text("Contours"));
        label(ui, "02    CAMERA");
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.perspective, false, "Orthographic");
            ui.selectable_value(&mut self.perspective, true, "Perspective");
        });
        ui.horizontal(|ui| {
            for (i, t) in ["Fit", "Bridge", "Yard", "Inspect"].iter().enumerate() {
                if ui.selectable_value(&mut self.preset, i, *t).changed() {
                    self.pan = egui::Vec2::ZERO;
                    self.zoom = 1.;
                }
            }
        });
        ui.horizontal(|ui| {
            for (name, yaw, pitch) in [
                ("Iso", 0.57, 0.39),
                ("Side", 0., 0.),
                ("Top", 0., std::f32::consts::FRAC_PI_2),
                ("End", std::f32::consts::FRAC_PI_2, 0.),
            ] {
                if ui.button(name).clicked() {
                    if self.plan.is_some() {
                        if name == "Iso" {
                            self.kestrel_iso();
                            continue;
                        }
                        self.perspective = false;
                    }
                    self.yaw = yaw;
                    self.pitch = pitch;
                    self.pan = egui::Vec2::ZERO;
                    self.zoom = 1.;
                }
            }
        });
        if self.plan.is_some() {
            ui.horizontal(|ui| {
                if ui
                    .selectable_label(self.focus == Some(15), "Jump drive")
                    .clicked()
                {
                    self.select(Some(15));
                    self.yaw = -1.21;
                    self.pitch = 0.18;
                }
                let online = crate::sim::jump_coils((self.drive_seconds * 1e6) as u64);
                ui.monospace(format!("{online}/4 online"));
            });
            ui.horizontal(|ui| {
                if ui
                    .button(if self.charging {
                        "Pause"
                    } else {
                        "Preview 8×"
                    })
                    .clicked()
                {
                    if self.drive_seconds >= crate::sim::JUMP_US as f32 / 1e6 {
                        self.drive_seconds = 0.;
                    }
                    self.charging = !self.charging;
                }
                if ui
                    .add(
                        egui::Slider::new(
                            &mut self.drive_seconds,
                            0.0..=crate::sim::JUMP_US as f32 / 1e6,
                        )
                        .suffix(" s"),
                    )
                    .changed()
                {
                    self.charging = false;
                }
            });
            ui.collapsing("Turret orientation", |ui| {
                for (aim, name) in self.aim.iter_mut().zip(["Upper", "Lower"]) {
                    ui.label(name);
                    ui.add(
                        egui::Slider::new(&mut aim[0], -180.0..=180.0)
                            .suffix("°")
                            .text("Traverse"),
                    );
                    ui.add(
                        egui::Slider::new(&mut aim[1], 0.0..=90.0)
                            .suffix("°")
                            .text("Elevation"),
                    );
                }
                if ui.button("Aim both aft").clicked() {
                    self.aim = AIM_AFT;
                }
                if ui.button("Park both forward").clicked() {
                    self.aim = [[0.; 2]; 2];
                }
            });
        }
        label(ui, "03    INSPECT ASSEMBLY");
        for i in 0..self.plan.as_ref().map_or(NAMES.len(), |p| p.names.len()) {
            let name = self
                .plan
                .as_ref()
                .map_or_else(|| NAMES[i], |p| p.names[i].as_str());
            if ui
                .selectable_label(
                    self.focus == Some(i),
                    RichText::new(format!("{:02}    {name}", i + 1)).monospace(),
                )
                .clicked()
            {
                self.select((self.focus != Some(i)).then_some(i));
            }
        }
        if self.plan.is_none() {
            ui.checkbox(&mut self.moving, "Animate tracker");
        }
        ui.separator();
        ui.horizontal(|ui| {
            if ui.button("Frame all    Esc").clicked() {
                self.select(None);
            }
            if ui.button("Reset bench").clicked() {
                let ship = self.plan.is_some();
                *self = default();
                if ship {
                    self.ship();
                }
            }
        });
    }
    fn viewport(&mut self, ui: &mut egui::Ui, dt: f32, sim: Option<&crate::Combat>) {
        let area = ui.available_rect_before_wrap();
        let bounds = if self.embedded {
            area
        } else {
            area.shrink2(vec2(14., 42.))
        };
        if bounds.width() < 20. || bounds.height() < 20. {
            return;
        }
        let ideal = [
            bounds.size(),
            vec2(500., 500.),
            vec2(1200., 800.),
            vec2(800., 800.),
        ][self.preset];
        let rect = Rect::from_center_size(
            bounds.center(),
            ideal
                * (bounds.width() / ideal.x)
                    .min(bounds.height() / ideal.y)
                    .min(1.),
        );
        let response = ui.interact(rect, ui.id().with("orbit"), egui::Sense::click_and_drag());
        let delta = response.drag_delta();
        if response.dragged_by(egui::PointerButton::Primary) {
            self.yaw += delta.x * 0.009;
            self.pitch = (self.pitch + delta.y * 0.009).clamp(-1.57, 1.57);
        } else if response.dragged() {
            self.pan += delta;
        }
        if response.hovered() {
            self.zoom = (self.zoom
                * ui.input(|i| (i.smooth_scroll_delta.y * 0.004).exp() * i.zoom_delta()))
            .clamp(0.28, 6.);
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.selected = None;
            self.select(None);
        }
        if self.plan.is_some() && !self.review {
            self.cannon.advance(dt);
        }
        if self.charging && !self.review {
            let end = crate::sim::JUMP_US as f32 / 1e6;
            self.drive_seconds = (self.drive_seconds + dt * 8.).min(end);
            self.charging = self.drive_seconds < end;
        }
        if self.moving {
            self.time += dt;
        }
        let angle = 0.39 * (self.time * 0.85).sin() + 0.18;
        let blend = if self.review {
            0.
        } else {
            1. - (-dt * 9.).exp()
        };
        let (center, span) = if self.bow_view {
            (Vec3::X * 3.75, 5.0)
        } else {
            self.focus.map_or((Vec3::ZERO, 10.6), |i| self.frame(i))
        };
        self.center = self.center.lerp(center, blend);
        self.span += (span - self.span) * blend;
        self.scale = rect
            .width()
            .min(rect.height() * if self.focus.is_some() { 1. } else { 1.55 })
            * self.zoom
            / self.span;
        let mut view = View {
            rect: rect.translate(self.pan),
            center: self.center,
            scale: self.scale,
            rotation: Quat::from_rotation_x(self.pitch) * Quat::from_rotation_y(self.yaw),
            eye_distance: self.fixed_eye_distance.or(self.perspective.then_some(EYE)),
        };
        // Keep the turntable scale fixed throughout the orbit.
        if self.fixed_eye_distance.is_none()
            && self.plan.is_some()
            && self.perspective
            && self.focus.is_none()
            && !self.bow_view
        {
            // Fit the offset projection without shifting the orbit pivot or the pick ray.
            let mut extent = Rect::NOTHING;
            for (lo, hi, _) in self.parts.iter().flat_map(|m| &m.bounds) {
                for x in [lo.x, hi.x] {
                    for y in [lo.y, hi.y] {
                        for z in [lo.z, hi.z] {
                            let p = view.project(Vec3::new(x, y, z));
                            extent.extend_with(pos2(p.x, p.y));
                        }
                    }
                }
            }
            let fit = (rect.width() / extent.width()).min(rect.height() / extent.height());
            let factor = 0.94 * self.zoom * fit;
            view.rect = view
                .rect
                .translate((view.rect.center() - extent.center()) * factor);
            view.scale *= factor;
            self.scale = view.scale;
        }
        if self.density != self.parts[0].density {
            self.parts = if let Some(plan) = &self.plan {
                plan.build(self.density).into()
            } else {
                assembly(self.density).into()
            };
        }
        let hover = if self.review || (self.embedded && self.focus.is_some()) {
            None
        } else {
            response.hover_pos().and_then(|p| {
                view.pick_aimed(
                    &self.parts,
                    Quat::from_rotation_z(angle),
                    p,
                    &turret_transforms(self.aim),
                )
            })
        };
        if !self.review && response.clicked() && !(self.embedded && self.focus.is_some()) {
            if self.embedded {
                self.selected = hover;
            } else {
                self.select(hover);
            }
        }
        let p = ui.painter_at(rect);
        if self.embedded {
            paint(&p, rect, self, &view, angle, hover.or(self.selected));
            if let Some(sim) = sim {
                bridge::callouts(&p, rect, self, &view, sim, hover);
            }
            return;
        }
        p.rect_filled(rect, 0., BG);
        for i in 0..=(rect.width() / 28.) as i32 {
            for j in 0..=(rect.height() / 28.) as i32 {
                p.circle_filled(
                    rect.min + vec2(i as f32 * 28., j as f32 * 28.),
                    0.65,
                    Color32::from_rgb(23, 34, 39),
                );
            }
        }
        paint(&p, rect, self, &view, angle, hover);
        if self.review {
            return;
        }
        for corner in [
            rect.left_top(),
            rect.left_bottom(),
            rect.right_top(),
            rect.right_bottom(),
        ] {
            let d = (rect.center() - corner).normalized();
            for a in [vec2(d.x.signum(), 0.), vec2(0., d.y.signum())] {
                p.line_segment([corner, corner + a * 15.], (2., DIM));
            }
        }
        let text = |q, align, t: String, color| {
            ui.painter()
                .text(q, align, t, FontId::monospace(12.), color)
        };
        text(
            rect.left_top() - vec2(0., 14.),
            Align2::LEFT_BOTTOM,
            format!(
                "K–01   /   {}",
                ["TRANSPARENT", "HIDDEN LINE", "X-RAY"][self.mode]
            ),
            CYAN,
        );
        text(
            rect.right_top() - vec2(0., 14.),
            Align2::RIGHT_BOTTOM,
            format!(
                "{:.0} × {:.0}   /   {:.2}×",
                rect.width(),
                rect.height(),
                self.zoom
            ),
            DIM,
        );
        text(
            rect.left_bottom() + vec2(0., 12.),
            Align2::LEFT_TOP,
            "Drag orbit   /   Right drag pan   /   Scroll zoom   /   Click inspect".into(),
            DIM,
        );
        if let Some(i) = self.focus.or(hover) {
            let v = view.project(self.frame(i).0);
            let a = pos2(v.x, v.y);
            let b = rect.left_top() + vec2(22., 62.);
            let info = [
                "7 compression rings".into(),
                "12 cells".into(),
                format!("Elevation  {:+.1}°", angle.to_degrees()),
                "4 longitudinal spars".into(),
                "6 return lines".into(),
            ];
            p.line_segment([a, b + vec2(150., 0.)], (0.7, DIM));
            p.line_segment([b, b + vec2(150., 0.)], (1., CYAN));
            p.circle_stroke(a, 4., (1., CYAN));
            text(
                b - vec2(0., 27.),
                Align2::LEFT_BOTTOM,
                self.plan
                    .as_ref()
                    .map_or_else(|| NAMES[i].to_uppercase(), |p| p.names[i].to_uppercase()),
                CYAN,
            );
            text(
                b - vec2(0., 7.),
                Align2::LEFT_BOTTOM,
                self.plan
                    .as_ref()
                    .map_or_else(|| info[i].clone(), |p| p.notes[i].clone()),
                Color32::WHITE,
            );
        }
    }
}
fn show(
    mut ctx: EguiContexts,
    mut s: Local<Bench>,
    mut init: Local<bool>,
    review: Res<capture::Review>,
    time: Res<Time<Real>>,
    mut bloom: Query<&mut Bloom>,
) -> Result {
    let ctx = ctx.ctx_mut()?;
    if !*init {
        *init = true;
        if std::path::Path::new("assets/kestrel.json").exists() {
            s.ship();
        }
    }
    if review.path.is_some() {
        review.setup(&mut s);
    }
    let mut v = egui::Visuals::dark();
    v.panel_fill = Color32::from_rgb(10, 17, 23);
    v.selection.bg_fill = Color32::from_rgb(19, 75, 89);
    v.selection.stroke.color = CYAN;
    v.widgets.inactive.bg_fill = RULE;
    v.widgets.noninteractive.bg_stroke.color = RULE;
    ctx.set_visuals(v);
    if !s.review {
        egui::SidePanel::right("settings")
            .exact_width(290.)
            .resizable(false)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    egui::Frame::NONE
                        .inner_margin(10)
                        .show(ui, |ui| s.controls(ui));
                });
            });
    }
    for mut b in &mut bloom {
        b.intensity = s.bloom;
    }
    egui::CentralPanel::default()
        .frame(egui::Frame::NONE.fill(BG))
        .show(ctx, |ui| s.viewport(ui, time.delta_secs(), None));
    Ok(())
}

#[test]
fn bridge_picks_tracker_head_and_mount_as_one_component() {
    let rect = Rect::from_min_size(pos2(0., 0.), vec2(500., 500.));
    let view = View {
        rect,
        center: Vec3::ZERO,
        scale: 500. / 10.6,
        rotation: Quat::from_rotation_x(0.39) * Quat::from_rotation_y(0.57),
        eye_distance: None,
    };
    let parts = assembly(12);
    for angle in [-0.21, 0., 0.57] {
        let pick = |x, y| view.pick(&parts, Quat::from_rotation_z(angle), pos2(x, y));
        assert_eq!(pick(347.5, 145.5), Some(2));
        assert_eq!(pick(347.5, 181.), Some(2));
        assert_eq!(pick(0., 0.), None);
    }
}

#[test]
fn kestrel_resonance_cannon_keeps_the_axial_channel_open() {
    let plan = kestrel::Plan::read();
    let parts = plan.build(8);
    assert_eq!(plan.names.len(), plan.notes.len());
    for m in &parts {
        assert!(!m.bounds.is_empty());
        assert!(m.points.iter().all(|p| p.is_finite()
            && p.x >= -4.8001
            && p.x <= if m.part == 10 { 5.1401 } else { 4.8001 }));
    }
    let view = View {
        rect: Rect::from_center_size(pos2(0., 0.), vec2(1000., 600.)),
        center: Vec3::ZERO,
        scale: 100.,
        rotation: Quat::IDENTITY,
        eye_distance: None,
    };
    // Only the six parallel antenna tips project beyond the bow.
    let mut booms = 0;
    for (lo, hi, _) in &parts[10].bounds {
        if hi.x > 4.8001 {
            assert!((hi.y - lo.y).max(hi.z - lo.z) < 0.01);
            booms += 1;
        }
    }
    assert_eq!(booms, 6);
    // The forward channel is 2.2 m high and 1.84 m wide.
    // Test each triangle because a whole ring's bounding box includes its aperture.
    let cannon = &parts[7];
    for face in &cannon.faces {
        let [a, b, c] = face.map(|i| cannon.points[i]);
        let lo = a.min(b).min(c);
        let hi = a.max(b).max(c);
        if hi.x > 1.7 && lo.y < 0.1099 && hi.y > -0.1099 {
            assert!(lo.z >= 0.092 || hi.z <= -0.092);
        }
    }
    // Side view intersects the uprights and the diagonal between each pair.
    for i in 0..11 {
        let x = 229.5 + 23. * i as f32;
        // The outlet frame covers the first diagonal in profile.
        let front = if i == 1 { 3 } else { 7 };
        assert_eq!(view.pick(&parts, Quat::IDENTITY, pos2(x, 0.)), Some(front));
        assert_eq!(
            view.pick(std::slice::from_ref(cannon), Quat::IDENTITY, pos2(x, 0.)),
            Some(7)
        );
    }
    // Inspect the windings above the dish and between the truss sockets.
    for i in 0..7 {
        let x = -86. + i as f32 * 57.;
        assert_eq!(view.pick(&parts, Quat::IDENTITY, pos2(x, -39.7)), Some(7));
    }
    // The focusing rings cover the last metre in profile. The gap behind them stays open.
    assert_eq!(view.pick(&parts, Quat::IDENTITY, pos2(475., 0.)), Some(7));
    for x in [310., 380., 450., 468.] {
        let pick = |y| view.pick(&parts, Quat::IDENTITY, pos2(x, y));
        assert_eq!(pick(0.), None);
        assert_eq!(pick(19.), Some(7));
        assert_eq!(pick(-19.), Some(7));
    }
}

#[test]
fn perspective_picks_off_axis_cabin() {
    let parts = kestrel::Plan::read().build(8);
    let view = View {
        rect: Rect::from_center_size(pos2(625., 355.), vec2(1000., 600.)),
        center: Vec3::ZERO,
        scale: 110.,
        rotation: Quat::from_rotation_x(0.16) * Quat::from_rotation_y(0.66),
        eye_distance: Some(EYE),
    };
    let p = view.project(Vec3::new(-0.5, 0.82, 0.));
    assert_eq!(view.pick(&parts, Quat::IDENTITY, pos2(p.x, p.y)), Some(13));
}

#[test]
fn turret_aim_keeps_each_barrel_group_on_its_own_hinge() {
    let parts = kestrel::Plan::read().build(8);
    let pose = turret_transforms([[90., 30.], [-45., 90.]]);
    for (i, sign) in [1., -1.].into_iter().enumerate() {
        let hinge = Vec3::new(TURRET_X + 0.148, sign * 0.682, 0.);
        let moved = pose[i].transform_point3(hinge);
        assert!(moved.distance(pose[i + 2].transform_point3(hinge)) < 1e-5);
        let direction = pose[i + 2].transform_vector3(Vec3::X);
        let expected = if i == 0 {
            Vec3::new(0., 0.5, 0.75_f32.sqrt())
        } else {
            Vec3::NEG_Y
        };
        assert!(direction.distance(expected) < 1e-5);
        let barrel = parts.iter().find(|m| m.joint == i + 3).unwrap();
        assert_eq!(barrel.part, 9);
        assert!(!barrel.faces.is_empty());
    }
    let view = View {
        rect: Rect::from_center_size(pos2(0., 0.), vec2(1000., 600.)),
        center: Vec3::ZERO,
        scale: 100.,
        rotation: Quat::IDENTITY,
        eye_distance: None,
    };
    let p = view.project(pose[3].transform_point3(Vec3::new(TURRET_X + 0.46, -0.682, 0.072)));
    assert_eq!(
        view.pick_aimed(&parts, Quat::IDENTITY, pos2(p.x, p.y), &pose),
        Some(9)
    );
    assert_ne!(view.pick(&parts, Quat::IDENTITY, pos2(p.x, p.y)), Some(9));
}

#[test]
fn forward_and_aft_presets_clear_the_hull_from_all_six_muzzles() {
    let parts = kestrel::Plan::read().build(12);
    for (aim, heading) in [([[0.; 2]; 2], 1.), (AIM_AFT, -1.)] {
        let joints = turret_transforms(aim);
        for (i, sign) in [1., -1.].into_iter().enumerate() {
            let pose = joints[i + 2];
            let barrels = parts.iter().find(|m| m.joint == i + 3).unwrap();
            let tip = barrels
                .points
                .iter()
                .map(|p| p.x)
                .fold(f32::NEG_INFINITY, f32::max);
            let direction = pose.transform_vector3(Vec3::X);
            assert!(direction.x * heading > 0.98);
            for z in [-0.072, 0., 0.072] {
                let start = pose.transform_point3(Vec3::new(tip + 0.001, sign * 0.682, z));
                assert_eq!(
                    View::cast_ray(&parts, Quat::IDENTITY, start, direction, &joints),
                    None,
                    "aim {aim:?}, mount {i}, bore {z}"
                );
            }
        }
    }
}

#[test]
fn bow_instruments_stay_below_the_forward_guns() {
    let parts = kestrel::Plan::read().build(12);
    let upper = parts.iter().find(|m| m.joint == 3).unwrap();
    let muzzle_x = upper
        .points
        .iter()
        .map(|p| p.x)
        .fold(f32::NEG_INFINITY, f32::max);
    // Reserve 0.25 m below the bore axis across the whole forward deck.
    for part in [&parts[2], &parts[10]] {
        for point in &part.points {
            if point.x >= muzzle_x {
                assert!(
                    point.y < 0.682 - 0.025,
                    "Instrument in forward arc at {point:?}"
                );
            }
        }
    }
}
