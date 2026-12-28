//! Standalone preview clock. The simulation never reads this state.
use super::*;

pub const CHARGE: f32 = 4.2;
const END: f32 = CHARGE + 1.2;

#[derive(Default)]
pub struct Cannon {
    pub seconds: f32,
    running: bool,
    repeat: bool,
}

impl Cannon {
    pub fn advance(&mut self, dt: f32) {
        if !self.running {
            return;
        }
        self.seconds += dt;
        if self.seconds >= END {
            if self.repeat {
                self.seconds %= END;
            } else {
                self.seconds = END;
                self.running = false;
            }
        }
    }

    pub fn controls(&mut self, ui: &mut egui::Ui) {
        let t = self.seconds;
        let label = if self.running {
            "Pause"
        } else if t == 0. || t >= END {
            "Fire"
        } else {
            "Resume"
        };
        ui.horizontal(|ui| {
            if ui.button(label).clicked() {
                if t >= END {
                    self.seconds = 0.;
                }
                self.running = !self.running;
            }
            if ui.button("Reset").clicked() {
                self.seconds = 0.;
                self.running = false;
            }
            ui.checkbox(&mut self.repeat, "Loop");
            ui.monospace(if t == 0. || t >= END {
                "Ready".into()
            } else if t < CHARGE {
                format!("T−{:.2} s", CHARGE - t)
            } else if t < CHARGE + 0.55 {
                "Firing".into()
            } else {
                "Decay".into()
            });
        });
        ui.scope(|ui| {
            ui.spacing_mut().slider_width = ui.available_width() - 68.;
            if ui
                .add(
                    egui::Slider::new(&mut self.seconds, 0.0..=END)
                        .fixed_decimals(2)
                        .suffix(" s"),
                )
                .changed()
            {
                self.running = false;
            }
        });
    }

    pub fn lights(&self) -> [[f32; 4]; 2] {
        fn ramp(t: f32) -> f32 {
            let x = t.clamp(0., 1.);
            x * x * (3. - 2. * x)
        }
        let shot = self.seconds - CHARGE;
        // Each coil peaks on engagement, then holds until the discharge passes it.
        let coils = std::array::from_fn(|i| {
            let age = self.seconds - i as f32 * CHARGE / 4.;
            ramp(age / 0.48)
                * (1. - 0.36 * ramp((age - 0.48) / 0.5))
                * (1. - ramp((shot - 0.045 * i as f32) / 0.60))
        });
        let aperture = ramp((shot + 0.64) / 0.64) * (1. - ramp(shot / 0.86));
        let pulse = ramp(shot / 0.045) * (1. - ramp((shot - 0.18) / 0.46));
        [
            coils,
            [
                aperture,
                pulse,
                ramp(shot / 0.24),
                ramp((shot - 0.24) / 0.43),
            ],
        ]
    }
}

// Ten metres per viewer unit. The field begins at the injector,
// forward of the containment vessel. Only the focusing section narrows it.
const CHAMBER_RADIUS: f32 = 0.19;
const PROFILE: [(f32, f32); 6] = [
    (-0.86, CHAMBER_RADIUS),
    (2.755, CHAMBER_RADIUS),
    (3.215, 0.137),
    (3.675, 0.084),
    (4.135, 0.038),
    (4.80, 0.014),
];

pub fn field(lines: &mut Vec<[f32; 4]>) {
    // Each strip shares the wire renderer's depth test. The central strip
    // carries its radius in w. The surrounding filaments are actual 3D paths.
    for (i, pair) in PROFILE.windows(2).enumerate() {
        let [(x, r), (end, r2)] = [pair[0], pair[1]];
        let stage = i as f32;
        lines.extend([[x, 0., 0., r], [end, 0., 0., r2], [0., 7., -3., stage]]);
        for j in 0..16 {
            let (sin, cos) = (std::f32::consts::TAU * j as f32 / 16.).sin_cos();
            let k = if j % 2 == 0 { 1. } else { 0.68 };
            lines.extend([
                [x, k * r * cos, k * r * sin, -1.],
                [end, k * r2 * cos, k * r2 * sin, -1.],
                [0., 7., -4., stage],
            ]);
        }
    }
}

#[test]
fn field_clears_tanks_and_only_narrows_after_first_ring() {
    let mut lines = Vec::new();
    field(&mut lines);
    for strip in lines.chunks_exact(3) {
        let [a, b, style] = [strip[0], strip[1], strip[2]];
        assert!(a[0] < b[0] && (0.0..=4.0).contains(&style[3]));
    }
    let parts = kestrel::Plan::read().build(8);
    assert!(parts[6].bounds.iter().all(|(_, hi, _)| hi.x < PROFILE[0].0));
    // The stays end inside the outer hoop. Clip faces at the injector
    // before testing the radial clearance of the section inside the chamber.
    let vessel = &parts[16];
    let plane = PROFILE[0].0 + 1e-5;
    for face in &vessel.faces {
        let [a, b, c] = face.map(|i| vessel.points[i]);
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = -lo;
        for (p, q) in [(a, b), (b, c), (c, a)] {
            if p.x >= plane {
                lo = lo.min(p);
                hi = hi.max(p);
            }
            if (p.x >= plane) != (q.x >= plane) {
                let cut = p.lerp(q, (plane - p.x) / (q.x - p.x));
                lo = lo.min(cut);
                hi = hi.max(cut);
            }
        }
        if hi.is_finite() {
            let nearest = Vec3::ZERO.clamp(lo, hi);
            assert!(nearest.y.hypot(nearest.z) > CHAMBER_RADIUS);
        }
    }
    assert_eq!(PROFILE[0].1, PROFILE[1].1);
    for (i, x) in [2.755, 3.215, 3.675, 4.135].into_iter().enumerate() {
        assert_eq!(PROFILE[i + 1].0, x);
        assert!(PROFILE[i + 1].1 > PROFILE[i + 2].1);
    }
}

#[test]
fn sequence_holds_in_order_then_fades_and_restarts() {
    let mut c = Cannon {
        running: true,
        ..default()
    };
    for i in 0..4 {
        c.seconds = i as f32 * CHARGE / 4. + 0.5;
        let [coils, effects] = c.lights();
        assert!(coils[..=i].iter().all(|v| *v > 0.6));
        assert!(coils[i + 1..].iter().all(|v| *v == 0.));
        assert_eq!(effects[1], 0.);
    }
    c.seconds = CHARGE;
    c.advance(0.1);
    assert_eq!(c.lights()[1][1], 1.);
    c.advance(2.);
    assert!(!c.running);
    assert_eq!(c.lights()[0], [0.; 4]);
    assert_eq!(c.lights()[1][..2], [0.; 2]);
    c.repeat = true;
    c.running = true;
    c.advance(0.25);
    assert!((c.seconds - 0.25).abs() < 0.001);
}
