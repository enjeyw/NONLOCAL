use super::model::Model;
use bevy::prelude::*;
use serde::Deserialize;
use std::f32::consts::TAU;

// The STEP generator and the game read the same metre-based assembly.
// Ten metres per viewer unit keeps the existing camera and depth range.
const SCALE: f32 = 0.1;
const CREW_QUARTERS: usize = 13;
#[derive(Deserialize)]
pub struct Plan {
    pub names: Vec<String>,
    pub notes: Vec<String>,
    shapes: Vec<Shape>,
}
#[derive(Deserialize)]
struct Shape {
    part: usize,
    weight: f32,
    #[serde(default)]
    joint: usize,
    // One-based lighting index within the part. Zero leaves the structure neutral.
    #[serde(default, rename = "stage", alias = "cell")]
    light_index: u8,
    #[serde(flatten)]
    geometry: Primitive,
}
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum Primitive {
    Loft {
        base: Vec<Vec3>,
        top: Vec<Vec3>,
    },
    Box {
        center: Vec3,
        size: Vec3,
    },
    Tube {
        a: Vec3,
        b: Vec3,
        r: f32,
        end: f32,
        inner: Option<f32>,
        inner_end: Option<f32>,
    },
    Ring {
        center: Vec3,
        axis: Vec3,
        r: f32,
        inner: f32,
        length: f32,
    },
    Ball {
        center: Vec3,
        r: f32,
    },
    Line {
        a: Vec3,
        b: Vec3,
    },
}
impl Plan {
    pub fn read() -> Self {
        let file = std::fs::read("assets/kestrel.json")
            .expect("Run python3 cad/kestrel.py from the project root");
        serde_json::from_slice(&file).expect("Invalid Kestrel geometry")
    }
    pub fn ventral_only(&mut self) {
        // Preserve the fixed dorsal socket. Omit its rotating housing and barrels.
        self.shapes.retain(|s| !matches!(s.joint, 1 | 3));
        self.names[9] = "Ventral turret".into();
        self.notes[9] = "Dorsal mount vacant".into();
    }
    pub fn build(&self, density: usize) -> Vec<Model> {
        self.build_mesh(density, false)
    }

    pub(super) fn build_mesh(&self, density: usize, closeup: bool) -> Vec<Model> {
        let mut models: Vec<_> = (0..self.names.len())
            .map(|part| Model {
                part,
                density,
                closeup,
                ..default()
            })
            .collect();
        // Separate moving meshes share the mount's selection ID.
        let fixed = models.len();
        for joint in 1..=4 {
            models.push(Model {
                part: 9,
                density,
                closeup,
                joint,
                ..default()
            });
        }
        for shape in &self.shapes {
            let m = &mut models[if shape.joint == 0 {
                shape.part
            } else {
                fixed + shape.joint - 1
            }];
            let w = shape.weight;
            let start = m.points.len();
            let edge_start = m.edges.len();
            let first = m.faces.len();
            match shape.geometry {
                Primitive::Loft { ref base, ref top } => {
                    let scaled =
                        |profile: &[Vec3]| profile.iter().map(|v| *v * SCALE).collect::<Vec<_>>();
                    m.loft(&scaled(base), &scaled(top), 1, w);
                    // The armour panels have convex faces. Keep cap diagonals out of the wire view.
                    for offset in [start, start + base.len()] {
                        for i in 1..base.len() - 1 {
                            m.faces.push([offset, offset + i, offset + i + 1]);
                        }
                    }
                }
                Primitive::Box { center, size } => m.block(center * SCALE, size * SCALE, w),
                Primitive::Line { a, b } => m.line(a * SCALE, b * SCALE, w),
                Primitive::Tube {
                    a,
                    b,
                    r,
                    end,
                    inner: None,
                    ..
                } => m.drum(
                    (a + b) * SCALE * 0.5,
                    (b - a).normalize(),
                    a.distance(b) * SCALE,
                    r * SCALE,
                    end * SCALE,
                    w,
                ),
                Primitive::Ring {
                    center,
                    axis,
                    r,
                    inner,
                    length,
                } => m.sleeve(center, axis, r, r, inner, inner, length, w),
                Primitive::Tube {
                    a,
                    b,
                    r,
                    end,
                    inner: Some(inside),
                    inner_end,
                } => m.sleeve(
                    (a + b) / 2.,
                    b - a,
                    r,
                    end,
                    inside,
                    inner_end.unwrap_or(inside),
                    a.distance(b),
                    w,
                ),
                Primitive::Ball { center, r } => {
                    let count = if closeup {
                        72
                    } else {
                        (density * 3).max(24).next_multiple_of(4)
                    };
                    let ring = |j: usize| {
                        let (height, rho) = (TAU * (j as f32 / count as f32 - 0.25)).sin_cos();
                        (0..count)
                            .map(|i| {
                                let (s, c) = (TAU * i as f32 / count as f32).sin_cos();
                                (center + Vec3::new(rho * c, height, rho * s) * r) * SCALE
                            })
                            .collect::<Vec<_>>()
                    };
                    let mut prev = ring(0);
                    for j in 1..=count / 2 {
                        let next = ring(j);
                        m.loft(&prev, &next, if closeup { 4 } else { 2 }, w * 0.75);
                        prev = next;
                    }
                }
            }
            if shape.light_index != 0 {
                m.light_groups
                    .push((edge_start..m.edges.len(), shape.light_index));
            }
            if m.faces.len() > first {
                let mut lo = Vec3::splat(f32::INFINITY);
                let mut hi = -lo;
                for &p in &m.points[start..] {
                    lo = lo.min(p);
                    hi = hi.max(p);
                }
                m.bounds.push((lo, hi, first..m.faces.len()));
            }
        }
        // Joint IDs address transform slots independently of the mesh order.
        models.retain(|m| m.joint == 0 || !m.points.is_empty());
        for model in &mut models {
            model.frame = Some(framing(model));
        }
        // Frame both turrets throughout their elevation range.
        models[9].frame = Some((Vec3::X * super::TURRET_X, 3.15));
        models
    }
}

pub fn framing(m: &Model) -> (Vec3, f32) {
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = -lo;
    for &p in &m.points {
        lo = lo.min(p);
        hi = hi.max(p);
    }
    ((lo + hi) * 0.5, (hi - lo).length().max(0.3) * 1.12)
}

impl Model {
    // Match the HTML viewer's angular origin and edge spacing across adjoining crew parts.
    pub(super) fn shell_profile(
        &self,
        axis: Vec3,
        radius: f32,
        default_count: usize,
    ) -> (Vec3, usize, usize) {
        let (basis, count, stride) = if self.part == CREW_QUARTERS {
            let reference = if axis.y.abs() < 0.9 { Vec3::Y } else { Vec3::Z };
            let count = if radius > 2.0 * SCALE {
                48
            } else if radius > 0.35 * SCALE {
                24
            } else {
                8
            };
            (
                axis.cross(reference).normalize(),
                count,
                if count >= 24 { 4 } else { 2 },
            )
        } else {
            (axis.any_orthonormal_vector(), default_count, 4)
        };
        if !self.closeup {
            return (basis, count, stride);
        }
        // Subdivide each arc without adding axial strokes or rotating existing ones.
        let target: usize = if radius >= 2. * SCALE {
            144
        } else if radius >= 0.55 * SCALE {
            96
        } else if radius >= 0.15 * SCALE {
            48
        } else {
            24
        };
        let subdivisions = target.div_ceil(count);
        (basis, count * subdivisions, stride * subdivisions)
    }

    fn sleeve(
        &mut self,
        center: Vec3,
        axis: Vec3,
        r: f32,
        end: f32,
        inner: f32,
        inner_end: f32,
        length: f32,
        w: f32,
    ) {
        let n = axis.normalize();
        let default_count = if r < 0.65 { 12 } else { self.density * 4 };
        let (u, count, stride) = self.shell_profile(n, r * SCALE, default_count);
        let v = n.cross(u);
        let ring = |h: f32, r: f32| {
            (0..count)
                .map(|i| {
                    let (s, c) = (TAU * i as f32 / count as f32).sin_cos();
                    (center + n * h + (u * c + v * s) * r) * SCALE
                })
                .collect::<Vec<_>>()
        };
        let h = length / 2.;
        let loops = [
            ring(-h, r),
            ring(h, end),
            ring(h, inner_end),
            ring(-h, inner),
        ];
        for i in 0..4 {
            let before = self.edges.len();
            let step = if i == 2 && self.part == CREW_QUARTERS {
                count / 4
            } else {
                stride
            };
            self.loft(&loops[i], &loops[(i + 1) % 4], step, w * 0.8);
            // End faces share both rims with the outer and inner walls.
            if i % 2 == 1 {
                self.edges.truncate(before);
            }
        }
    }
}

#[test]
fn crew_shells_match_html_wireframe() {
    let mut plan = Plan::read();
    plan.shapes.retain(|shape| {
        shape.part != CREW_QUARTERS
            || matches!(
                shape.geometry, Primitive::Tube { a, b, .. } if (a.distance(b) - 6.2).abs() < 1e-4
            )
    });
    let parts = plan.build(12);
    let crew = &parts[CREW_QUARTERS];
    // Four capsules, each with two end rims and six longitudinal strokes.
    assert_eq!(crew.edges.len(), 4 * (2 * 24 + 6));
    let lengthwise = crew
        .edges
        .iter()
        .filter(|&&(a, b, _)| (crew.points[a].x - crew.points[b].x).abs() > 6.0 * SCALE);
    assert_eq!(lengthwise.count(), 4 * 6);
}

#[test]
fn closeup_keeps_axial_lines_while_smoothing_curves() {
    for part in [CREW_QUARTERS, 5, 7] {
        let mut model = Model {
            part,
            density: 12,
            ..Default::default()
        };
        for (radius, base) in [(0.012, 12), (0.117, 12), (0.3, 48)] {
            model.closeup = false;
            let (axis, n, stride) = model.shell_profile(Vec3::X, radius, base);
            model.closeup = true;
            let (new_axis, m, step) = model.shell_profile(Vec3::X, radius, base);
            assert_eq!(axis, new_axis);
            assert!(m > n && m % n == 0);
            assert_eq!(m / step, n / stride);
        }
    }
}
