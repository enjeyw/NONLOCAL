//! Fixed unlabelled views for comparing successive CAD revisions.
use super::*;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
use std::path::PathBuf;

const VIEWS: [&str; 19] = [
    "iso", "side", "top", "bridge", "detail", "forward", "end", "spread", "crew", "profile",
    "links", "galley", "sensors", "dish", "turret", "shaft", "aft", "drive", "stack",
];
pub fn enabled() -> bool {
    std::env::var_os("KESTREL_CAPTURE").is_some()
}

#[derive(Resource)]
pub struct Review {
    pub path: Option<PathBuf>,
    index: usize,
    frames: u32,
    cannon: bool,
}
impl Default for Review {
    fn default() -> Self {
        Self {
            path: std::env::var_os("KESTREL_CAPTURE").map(Into::into),
            index: 0,
            frames: 0,
            cannon: std::env::var_os("KESTREL_CANNON").is_some(),
        }
    }
}
const SHOTS: [f32; 11] = [0., 0.7, 1.75, 2.8, 4.08, 4.36, 5.3, 4.36, 0.0, 0.64, 0.0];
impl Review {
    pub(super) fn setup(&self, s: &mut Bench) {
        s.review = true;
        s.moving = false;
        if self.cannon {
            s.bow();
            s.center = Vec3::X * 3.75;
            s.span = 5.;
            if self.index == 7 {
                s.yaw = 0.;
                s.pitch = 0.;
                s.center = Vec3::X * 0.85;
                s.span = 11.2;
            } else if self.index == 10 {
                s.center = Vec3::new(-1.13, 0., 0.);
                s.span = 1.20;
                s.yaw = -0.39;
                s.pitch = 0.27;
                s.focus = Some(16);
            } else if self.index >= 8 {
                // Compare the capacitor feeds at rest and during excitation.
                s.yaw = -0.49;
                s.pitch = -0.18;
                s.center = Vec3::new(-0.96, -0.1, 0.21);
                s.span = 1.72;
            }
            s.cannon.seconds = SHOTS[self.index.min(SHOTS.len() - 1)];
            return;
        }
        s.perspective = self.index == 9;
        s.preset = if self.index == 3 { 1 } else { 0 };
        (s.yaw, s.pitch) = match self.index {
            1 => (0., 0.),
            2 => (0., std::f32::consts::FRAC_PI_2),
            4 => (0.74, 0.36),
            5 => (-0.85, 0.29),
            6 => (-std::f32::consts::FRAC_PI_2, 0.),
            7 => (0.66, 0.65),
            8 => (-0.61, 0.37),
            9 => (0.66, 0.16),
            10 => (-0.23, 1.05),
            11 => (-0.23, 0.22),
            12 => (-0.75, 0.30),
            13 => (-0.49, -0.45),
            14 => (-0.38, 0.44),
            15 => (0.25, 0.15),
            16 => (0., 0.),
            17 => (-1.21, 0.14),
            18 => (-std::f32::consts::FRAC_PI_2, 0.),
            _ => (-0.49, 0.47),
        };
        s.zoom = match self.index {
            4 => 3.,
            5 => 1.95,
            6 => 1.38,
            8 => 4.65,
            10 => 4.9,
            11 => 3.42,
            12 => 6.2,
            13 => 6.8,
            14 => 8.,
            15 => 8.,
            17 => 3.55,
            18 => 10.5,
            _ => 1.,
        };
        s.pan = egui::Vec2::ZERO;
        s.center = if self.index == 4 {
            Vec3::new(-2.36, 0., 0.)
        } else if self.index == 5 {
            Vec3::new(1.4, 0., 0.)
        } else if self.index == 8 {
            Vec3::new(-1., 0.72, 0.)
        } else if self.index == 10 {
            Vec3::new(-1., 0.81, 0.)
        } else if self.index == 11 {
            Vec3::new(-1.60, 0.31, 0.)
        } else if self.index == 12 {
            Vec3::new(4.42, 0.55, 0.)
        } else if self.index == 13 {
            Vec3::new(0.1, 0.16, 0.69)
        } else if self.index == 14 {
            s.aim = [[14., 21.], [-55., 20.]];
            Vec3::new(TURRET_X + 0.18, 0.75, 0.08)
        } else if self.index == 15 {
            s.aim = [[0.; 2]; 2];
            Vec3::new(-2.96, 0.52, 0.)
        } else if self.index == 16 {
            s.aim = AIM_AFT;
            Vec3::ZERO
        } else if self.index == 17 {
            s.aim = [[0.; 2]; 2];
            s.focus = Some(15);
            s.drive_seconds = 32.;
            Vec3::new(-2.25, 0., 0.)
        } else if self.index == 18 {
            s.focus = None;
            // Last capture only. Isolate the occupied section behind the bow equipment.
            if s.parts.len() != 2
                && let Some(plan) = &s.plan
            {
                s.parts = plan
                    .build(s.density)
                    .into_iter()
                    .filter(|m| matches!(m.part, 13 | 14))
                    .collect::<Vec<_>>()
                    .into();
            }
            Vec3::new(-0.5, 0.68, 0.)
        } else {
            Vec3::ZERO
        };
    }
}
pub fn shoot(mut commands: Commands, mut review: ResMut<Review>, mut exit: MessageWriter<AppExit>) {
    let Some(folder) = review.path.clone() else {
        return;
    };
    if review.index
        == if review.cannon {
            SHOTS.len()
        } else {
            VIEWS.len()
        }
    {
        exit.write(AppExit::Success);
        return;
    }
    review.frames += 1;
    if review.frames != 12 {
        return;
    }
    let path = folder.join(if review.cannon {
        format!("cannon-{}.png", review.index)
    } else {
        format!("{}.png", VIEWS[review.index])
    });
    commands.spawn(Screenshot::primary_window()).observe(
        move |event: On<ScreenshotCaptured>, mut review: ResMut<Review>| {
            let img = event.image.clone().try_into_dynamic().unwrap().to_rgb8();
            let mut enc = png::Encoder::new(
                std::io::BufWriter::new(std::fs::File::create(&path).unwrap()),
                img.width(),
                img.height(),
            );
            enc.set_color(png::ColorType::Rgb);
            let mut writer = enc.write_header().unwrap();
            writer.write_image_data(img.as_raw()).unwrap();
            writer.finish().unwrap();
            review.index += 1;
            review.frames = 0;
        },
    );
}
