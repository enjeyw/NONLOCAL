use Vec3 as V;
use bevy::prelude::*;
use std::f32::consts::TAU;

#[derive(Default)]
pub struct Model {
    pub points: Vec<V>,
    pub edges: Vec<(usize, usize, f32)>,
    pub light_groups: Vec<(std::ops::Range<usize>, u8)>,
    pub faces: Vec<[usize; 3]>,
    pub part: usize,
    pub joint: usize,
    pub frame: Option<(Vec3, f32)>,
    pub bounds: Vec<(Vec3, Vec3, std::ops::Range<usize>)>,
    pub density: usize,
    pub closeup: bool,
}
impl Model {
    pub(super) fn line(&mut self, a: V, b: V, w: f32) {
        let i = self.points.len();
        self.points.extend([a, b]);
        self.edges.push((i, i + 1, w));
    }
    // Join two closed profiles. Keep the construction diagonals out of the drawing.
    pub(super) fn loft(&mut self, a: &[V], b: &[V], stride: usize, w: f32) {
        let k = self.points.len();
        let n = a.len();
        self.points.extend_from_slice(a);
        self.points.extend_from_slice(b);
        for j in 0..n {
            let i = k + j;
            let l = k + (j + 1) % n;
            self.faces.extend([[i, l, i + n], [l, l + n, i + n]]);
            self.edges.extend([(i, l, w), (i + n, l + n, w)]);
            if j % stride == 0 {
                self.edges.push((i, i + n, w * 0.76));
            }
        }
    }
    pub(super) fn block(&mut self, p: V, s: V, w: f32) {
        let [x, y, z] = s.to_array();
        let ring = |h| {
            [
                V::new(-x, -y, h),
                V::new(x, -y, h),
                V::new(x, y, h),
                V::new(-x, y, h),
            ]
            .map(|v| p + v * 0.5)
        };
        let i = self.points.len();
        self.loft(&ring(-z), &ring(z), 1, w);
        for j in [i, i + 4] {
            self.faces.extend([[j, j + 1, j + 2], [j, j + 2, j + 3]]);
        }
    }
    pub(super) fn drum(&mut self, p: V, axis: V, length: f32, r: f32, end: f32, w: f32) {
        let default_count = if r < 0.13 { 12 } else { self.density * 4 };
        let (u, n, stride) = self.shell_profile(axis, r, default_count);
        let v = axis.cross(u);
        let ring = |h: f32, r: f32| {
            (0..n)
                .map(|i| {
                    let (s, c) = (TAU * i as f32 / n as f32).sin_cos();
                    p + axis * h + (u * c + v * s) * r
                })
                .collect::<Vec<_>>()
        };
        let k = self.points.len();
        self.loft(&ring(-length * 0.5, r), &ring(length * 0.5, end), stride, w);
        for i in [k, k + n] {
            for j in 1..n - 1 {
                self.faces.push([i, i + j, i + j + 1]);
            }
        }
    }
    fn tube(&mut self, a: V, b: V, r: f32, w: f32) {
        self.drum((a + b) * 0.5, (b - a).normalize(), a.distance(b), r, r, w);
    }
    fn pipe(&mut self, ctrl: [V; 4], r: f32) {
        let [a, b, c, d] = ctrl;
        let mut last: Option<[V; 12]> = None;
        let mut u = (b - a).normalize().any_orthonormal_vector();
        for i in 0..=20 {
            let t = i as f32 / 20.;
            let l = a.lerp(b, t).lerp(b.lerp(c, t), t);
            let h = b.lerp(c, t).lerp(c.lerp(d, t), t);
            let dir = (h - l).normalize();
            let v = dir.cross(u).normalize();
            u = v.cross(dir);
            let ring = std::array::from_fn::<_, 12, _>(|j| {
                let (s, co) = (TAU * j as f32 / 12.).sin_cos();
                l.lerp(h, t) + (u * co + v * s) * r
            });
            if let Some(prev) = last {
                self.loft(&prev, &ring, 3, 0.54);
            }
            last = Some(ring);
        }
    }
}

pub const NAMES: [&str; 5] = [
    "Reactor",
    "Capacitor bank",
    "Optical tracker",
    "Support truss",
    "Coolant lines",
];
pub const PIVOT: V = V::new(2.45, 1.87, 0.);
pub const CENTERS: [V; 5] = [
    V::new(-2.65, 0., 0.),
    V::new(2.75, 0., 0.),
    PIVOT,
    V::ZERO,
    V::new(0., -0.41, 1.25),
];
pub const SPANS: [f32; 5] = [5., 4.4, 3.5, 5.8, 6.4];

pub fn assembly(density: usize) -> [Model; 6] {
    // The moving head and the fixed cradle share a selection ID.
    let mut parts = [0, 1, 2, 3, 4, 2].map(|part| Model {
        part,
        density,
        ..default()
    });
    let [core, bank, base, frame, lines, head] = &mut parts;
    let (x, y, z) = (V::X, V::Y, V::Z);
    core.drum(-2.65 * x, x, 2.64, 1.08, 1.08, 0.8);
    for s in [-1., 1.] {
        let axis = x * s;
        let p = -2.65 * x + axis * 1.32;
        core.drum(p + axis * 0.22, axis, 0.44, 1.06, 0.65, 0.86);
        for (h, r) in [
            (0., 1.29),
            (0.12, 1.12),
            (0.4, 0.8),
            (0.52, 0.59),
            (0.6, 0.47),
            (0.66, 0.29),
        ] {
            core.drum(p + axis * h, axis, 0.07, r, r, 0.9);
        }
        for j in 0..16 {
            let a = TAU * j as f32 / 16.;
            let v = y * a.cos() + z * a.sin();
            core.tube(p + v * 1.19, p + axis * 0.09 + v * 1.19, 0.041, 0.85);
        }
    }
    for i in 0..7 {
        let p = x * (-3.79 + i as f32 * 0.38);
        core.drum(p, x, 0.13, 1.22, 1.22, 0.65);
        core.drum(p, x, 0.046, 1.25, 1.25, 0.68);
    }
    for j in 0..8 {
        let a = TAU * (j as f32 + 0.5) / 8.;
        let p = (y * a.cos() + z * a.sin()) * 1.27;
        core.tube(p - 3.97 * x, p - 1.33 * x, 0.05, 0.74);
    }
    for s in [-1., 1.] {
        for t in [-1., 1.] {
            let p = 0.89 * y * s + 0.85 * z * t;
            frame.tube(p - 1.34 * x, p + 4.19 * x, 0.084, 1.);
            for j in 0..4 {
                let u = if j % 2 == 0 { 1. } else { -1. };
                let a = x * (-1.32 + j as f32 * 0.69);
                if t > 0. {
                    frame.tube(
                        a + 0.89 * y * u + 0.85 * z * s,
                        a + 0.69 * x - 0.89 * y * u + 0.85 * z * s,
                        0.053,
                        0.97,
                    );
                }
                if t < 0. {
                    frame.tube(
                        a + 0.85 * z * u + 0.89 * y * s,
                        a + 0.69 * x - 0.85 * z * u + 0.89 * y * s,
                        0.053,
                        0.97,
                    );
                }
            }
        }
        frame.block(2.8 * x + s * 0.91 * y, V::new(2.87, 0.1, 1.74), 1.);
        for j in 0..6 {
            let p = x * (1.64 + j as f32 * 0.45) + s * z * 0.49;
            bank.block(p, V::new(0.39, 1.57, 0.84), 0.88);
            bank.block(p + s * z * 0.46, V::new(0.34, 1.28, 0.09), 0.73);
            for k in 0..8 {
                let q = p + s * z * 0.51 + y * (k as f32 * 0.083 - 0.47);
                bank.line(q - 0.113 * x, q + 0.113 * x, 0.54);
            }
            bank.tube(
                p + 0.39 * y + 0.5 * s * z,
                p + 0.39 * y + 0.58 * s * z,
                0.082,
                1.,
            );
        }
        bank.tube(
            1.5 * x + 0.39 * y + 1.07 * z * s,
            4.04 * x + 0.39 * y + 1.07 * z * s,
            0.038,
            0.95,
        );
        for i in 0..3 {
            let h = i as f32 * 0.19;
            let a = V::new(-1.55, -0.02 - h, s * 1.24);
            let b = V::new(1.8, -0.24 - h, s * 1.04);
            lines.pipe(
                [
                    a,
                    a + x * 0.98 + z * s * 0.74 - y * 0.61,
                    b - x * 1.18 + z * s * 0.49,
                    b,
                ],
                0.06,
            );
            for p in [a, b] {
                lines.tube(p - 0.08 * x, p + 0.08 * x, 0.102, 0.95);
            }
        }
        base.block(
            PIVOT - 0.25 * y + 0.56 * z * s,
            V::new(0.34, 0.74, 0.12),
            0.94,
        );
        base.tube(PIVOT + 0.44 * z * s, PIVOT + 0.68 * z * s, 0.205, 1.);
        base.tube(PIVOT + 0.68 * z * s, PIVOT + 0.72 * z * s, 0.118, 1.);
    }
    for h in [0.97, 1.09, 1.21] {
        base.drum(2.45 * x + y * h, y, 0.1, 0.71, 0.71, 0.88);
    }
    for (h, len, r, end) in [
        (-0.52, 0.26, 0.28, 0.43),
        (0., 0.78, 0.43, 0.43),
        (0.55, 0.32, 0.43, 0.51),
        (0.77, 0.12, 0.51, 0.51),
        (0.84, 0.02, 0.4, 0.4),
    ] {
        head.drum(PIVOT + h * x, x, len, r, end, 1.);
    }
    for i in 0..5 {
        head.drum(
            PIVOT + x * (-0.33 + i as f32 * 0.081),
            x,
            0.023,
            0.46,
            0.46,
            0.72,
        );
        head.drum(
            PIVOT + x * (0.86 + i as f32 * 0.009),
            x,
            0.009,
            0.34 - i as f32 * 0.055,
            0.34 - i as f32 * 0.055,
            0.72,
        );
    }
    parts
}
