use super::*;
use egui::{Pos2, Rect};
pub(super) const EYE: f32 = 11.5;
pub struct View {
    pub rect: Rect,
    pub center: Vec3,
    pub rotation: Quat,
    pub scale: f32,
    pub eye_distance: Option<f32>,
}
impl View {
    pub fn project(&self, p: Vec3) -> Vec3 {
        let v = self.rotation * (p - self.center);
        let k = if let Some(eye) = self.eye_distance {
            eye / (eye - v.z)
        } else {
            1.
        };
        let c = self.rect.center();
        Vec3::new(
            c.x + self.scale * k * v.x,
            c.y - self.scale * k * v.y,
            v.z * k,
        )
    }
}

use bevy::render::{
    render_phase::TrackedRenderPass,
    render_resource::*,
    renderer::{RenderDevice, RenderQueue},
    sync_world::RenderEntity,
    view::ViewTarget,
};
use bevy_egui::render::{EguiBevyPaintCallback, EguiBevyPaintCallbackImpl, EguiPipelineKey};
use std::sync::Arc;

// Transform one cursor ray into each part's local coordinates.
impl View {
    #[cfg(test)]
    pub fn pick(&self, parts: &[Model], tilt: Quat, cursor: Pos2) -> Option<usize> {
        self.pick_aimed(parts, tilt, cursor, &[Mat4::IDENTITY; 4])
    }
    pub fn pick_aimed(
        &self,
        parts: &[Model],
        tilt: Quat,
        cursor: Pos2,
        joints: &[Mat4; 4],
    ) -> Option<usize> {
        let d = (cursor - self.rect.center()) / self.scale;
        let plane = Vec3::new(d.x, -d.y, 0.);
        let origin = self
            .eye_distance
            .map_or(Vec3::Z * EYE + plane, |eye| Vec3::Z * eye);
        let inv = self.rotation.inverse();
        let ray = inv * (plane - origin);
        let eye = self.center + inv * origin;
        Self::cast_ray(parts, tilt, eye, ray, joints)
    }

    pub(super) fn cast_ray(
        parts: &[Model],
        tilt: Quat,
        eye: Vec3,
        ray: Vec3,
        joints: &[Mat4; 4],
    ) -> Option<usize> {
        let mut best = f32::INFINITY;
        let mut hit = None;
        for (i, m) in parts.iter().enumerate() {
            let (o, r) = if parts.len() == 6 && i == 5 {
                (PIVOT + tilt.inverse() * (eye - PIVOT), tilt.inverse() * ray)
            } else if m.joint != 0 {
                let inv = joints[m.joint - 1].inverse();
                (inv.transform_point3(eye), inv.transform_vector3(ray))
            } else {
                (eye, ray)
            };
            let mut triangles = |faces: &[[usize; 3]]| {
                for &[a, b, c] in faces {
                    let v = m.points[a];
                    let e = m.points[b] - v;
                    let f = m.points[c] - v;
                    let h = r.cross(f);
                    let det = e.dot(h);
                    if det.abs() < 1e-8 {
                        continue;
                    }
                    let s = o - v;
                    let u = s.dot(h) / det;
                    if !(0.0..=1.).contains(&u) {
                        continue;
                    }
                    let q = s.cross(e);
                    let w = r.dot(q) / det;
                    let t = f.dot(q) / det;
                    if w >= 0. && u + w <= 1. && t > 0. && t < best {
                        best = t;
                        hit = Some(m.part);
                    }
                }
            };
            if m.bounds.is_empty() {
                triangles(&m.faces);
            } else {
                let inv = r.recip();
                for (lo, hi, range) in &m.bounds {
                    let a = (*lo - Vec3::splat(1e-5) - o) * inv;
                    let b = (*hi + Vec3::splat(1e-5) - o) * inv;
                    if a.min(b).max_element() <= a.max(b).min_element() {
                        triangles(&m.faces[range.clone()]);
                    }
                }
            }
        }
        hit
    }
}

const SLOTS: usize = 27;
struct Frame {
    isolate: Option<usize>,
    selected: Option<usize>,
    parts: Arc<[Model]>,
    params: [[f32; 4]; SLOTS],
}
pub fn paint(p: &egui::Painter, rect: Rect, s: &Bench, v: &View, angle: f32, hover: Option<usize>) {
    let pan = v.rect.center() - rect.center();
    let hidden = match s.mode {
        0 => 1.,
        1 => 0.,
        _ => s.hidden,
    };
    let id = |i: Option<usize>| i.map_or(-1., |n| n as f32);
    let mut params = [[0.; 4]; SLOTS];
    params[..8].copy_from_slice(&[
        v.rotation.to_array(),
        v.center.extend(v.scale).to_array(),
        [pan.x, pan.y, rect.width(), rect.height()],
        [s.width, s.hull, s.system, hidden],
        [
            s.falloff,
            id(s.focus),
            id(hover),
            v.eye_distance.map_or(0., f32::recip),
        ],
        PIVOT.extend(angle).to_array(),
        [
            0.,
            0.,
            0.,
            s.drive_seconds * 1e6 / crate::sim::COIL_US as f32,
        ],
        s.tint,
    ]);
    for (slot, matrix) in params[8..]
        .chunks_exact_mut(4)
        .zip(turret_transforms(s.aim))
    {
        slot.copy_from_slice(&matrix.to_cols_array_2d());
    }
    params[24..26].copy_from_slice(&s.cannon.lights());
    params[26] = s.telemetry;
    p.add(EguiBevyPaintCallback::new_paint_callback(
        rect,
        Frame {
            selected: if s.embedded { s.focus.or(hover) } else { None },
            isolate: s.focus.filter(|_| s.embedded),
            parts: s.parts.clone(),
            params,
        },
    ));
}

struct PartRange {
    id: usize,
    vertices: std::ops::Range<u32>,
    lines: std::ops::Range<u32>,
}
struct Geometry {
    ranges: Vec<PartRange>,
    faces: Buffer,
    vertices: u32,
    lines: Buffer,
    instances: u32,
    source: Arc<[Model]>,
}
impl Geometry {
    fn new(d: &RenderDevice, parts: &Arc<[Model]>) -> Self {
        let mut ranges = Vec::new();
        let mut faces = Vec::new();
        let mut lines = Vec::new();
        // Composite the visible surface once, before drawing the edge strips.
        if parts.len() != 6 {
            lines.extend([[0.; 4], [0.; 4], [0., 0., 1., 0.]]);
        }
        for (i, m) in parts.iter().enumerate() {
            let point = |j: usize| {
                m.points[j]
                    .extend(if parts.len() == 6 {
                        i as f32
                    } else {
                        -1. - m.joint as f32
                    })
                    .to_array()
            };
            let start = faces.len() as u32;
            for &tri in &m.faces {
                faces.extend(tri.map(point));
            }
            let base = lines.len();
            for &(a, b, w) in &m.edges {
                lines.extend([point(a), point(b), [w, m.part as f32, 0., 0.]]);
            }
            ranges.push(PartRange {
                id: m.part,
                vertices: start..faces.len() as u32,
                lines: (base / 3) as u32..(lines.len() / 3) as u32,
            });
            // Tag cell and cannon edges once. Their brightness changes via uniforms.
            for (edges, index) in &m.light_groups {
                for i in edges.clone() {
                    lines[base + i * 3 + 2][3] = *index as f32;
                }
            }
        }
        if parts
            .iter()
            .any(|m| m.part == 7 && !m.light_groups.is_empty())
        {
            // The shader extends these strips along the local +X axis. They never
            // enter the depth prepass, camera bounds or component picking.
            cannon::field(&mut lines);
            for layer in 1..=3 {
                lines.extend([[0.; 4], [1., 0., 0., 0.], [0., 7., -1., layer as f32]]);
            }
            for i in 0..64 {
                let arc = |k: usize| {
                    let (s, c) = (std::f32::consts::TAU * k as f32 / 64.).sin_cos();
                    [0., c, s, 0.]
                };
                lines.extend([arc(i), arc(i + 1), [0., 7., -2., 0.]]);
            }
        }
        let upload = |data: &[[f32; 4]]| {
            d.create_buffer_with_data(&BufferInitDescriptor {
                label: Some("Kestrel geometry"),
                usage: BufferUsages::VERTEX,
                contents: bytemuck::cast_slice(data),
            })
        };
        Self {
            ranges,
            faces: upload(&faces),
            vertices: faces.len() as u32,
            lines: upload(&lines),
            instances: lines.len() as u32 / 3,
            source: parts.clone(),
        }
    }
}
// The primary camera has one CAD viewport. The egui render entity is
// transient, so keep its buffers and pipelines in the render world.
#[derive(Resource)]
struct Gpu {
    solid: RenderPipeline,
    wire: RenderPipeline,
    fill: RenderPipeline,
    geometry: Geometry,
    uniform: Buffer,
    solid_group: BindGroup,
    wire_group: BindGroup,
    fill_group: BindGroup,
    depth: TextureView,
    size: [u32; 2],
    hdr: bool,
}
fn target(
    d: &RenderDevice,
    size: [u32; 2],
    wire: &RenderPipeline,
    fill: &RenderPipeline,
    uniform: &Buffer,
) -> (TextureView, BindGroup, BindGroup) {
    let depth = d
        .create_texture(&TextureDescriptor {
            label: Some("Assembly depth"),
            size: Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: TextureFormat::Depth32Float,
            usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        })
        .create_view(&default());
    let group = |pipeline: &RenderPipeline| {
        d.create_bind_group(
            "Line parameters",
            &pipeline.get_bind_group_layout(0).into(),
            &[
                BindGroupEntry {
                    binding: 0,
                    resource: uniform.as_entire_binding(),
                },
                BindGroupEntry {
                    binding: 1,
                    resource: BindingResource::TextureView(&depth),
                },
            ],
        )
    };
    let wire_group = group(wire);
    let fill_group = group(fill);
    (depth, wire_group, fill_group)
}
impl Gpu {
    fn new(d: &RenderDevice, parts: &Arc<[Model]>, size: [u32; 2], hdr: bool) -> Self {
        let shader = d.create_and_validate_shader_module(ShaderModuleDescriptor {
            label: Some("Wireframe"),
            source: ShaderSource::Wgsl(include_str!("wire.wgsl").into()),
        });
        let attrs = [0, 1, 2].map(|i| VertexAttribute {
            format: VertexFormat::Float32x4,
            offset: i as u64 * 16,
            shader_location: i,
        });
        let targets = [Some(ColorTargetState {
            format: if hdr {
                ViewTarget::TEXTURE_FORMAT_HDR
            } else {
                TextureFormat::bevy_default()
            },
            blend: Some(BlendState::ALPHA_BLENDING),
            write_mask: ColorWrites::ALL,
        })];
        let pipeline = |fragment: Option<&str>| {
            let line = fragment == Some("ink");
            d.create_render_pipeline(&RawRenderPipelineDescriptor {
                label: Some(fragment.unwrap_or("Depth prepass")),
                layout: None,
                vertex: RawVertexState {
                    module: &shader,
                    entry_point: Some(if line { "edge" } else { "solid" }),
                    compilation_options: default(),
                    buffers: &[RawVertexBufferLayout {
                        array_stride: if line { 48 } else { 16 },
                        step_mode: if line {
                            VertexStepMode::Instance
                        } else {
                            VertexStepMode::Vertex
                        },
                        attributes: if line { &attrs } else { &attrs[..1] },
                    }],
                },
                primitive: PrimitiveState {
                    topology: if line {
                        PrimitiveTopology::TriangleStrip
                    } else {
                        PrimitiveTopology::TriangleList
                    },
                    ..default()
                },
                depth_stencil: fragment.is_none().then_some(DepthStencilState {
                    format: TextureFormat::Depth32Float,
                    depth_write_enabled: true,
                    depth_compare: CompareFunction::Less,
                    stencil: default(),
                    bias: default(),
                }),
                multisample: default(),
                fragment: fragment.map(|entry| RawFragmentState {
                    module: &shader,
                    entry_point: Some(entry),
                    compilation_options: default(),
                    targets: &targets,
                }),
                multiview: None,
                cache: None,
            })
        };
        let solid = pipeline(None);
        let wire = pipeline(Some("ink"));
        let fill = pipeline(Some("selected_face"));
        let uniform = d.create_buffer(&BufferDescriptor {
            label: Some("Wireframe view"),
            size: SLOTS as u64 * 16,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let solid_group = d.create_bind_group(
            "Depth parameters",
            &solid.get_bind_group_layout(0).into(),
            &[BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            }],
        );
        let (depth, wire_group, fill_group) = target(d, size, &wire, &fill, &uniform);
        Self {
            solid,
            wire,
            uniform,
            geometry: Geometry::new(d, parts),
            solid_group,
            wire_group,
            fill_group,
            fill,
            depth,
            size,
            hdr,
        }
    }
}
impl EguiBevyPaintCallbackImpl for Frame {
    fn update(
        &self,
        info: egui::PaintCallbackInfo,
        entity: RenderEntity,
        key: EguiPipelineKey,
        world: &mut World,
    ) {
        // bevy_egui 0.39 supplies a zero screen size during update. Use the
        // actual camera bounds to avoid clamping the depth texture to 1x1.
        let mut info = info;
        if let Some(size) = world
            .get::<bevy::render::camera::ExtractedCamera>(entity.id())
            .and_then(|camera| camera.physical_viewport_size)
        {
            info.screen_size_px = size.to_array();
        } else {
            info.screen_size_px = [i32::MAX as u32; 2];
        }
        let vp = info.viewport_in_pixels();
        let size = [vp.width_px.max(1) as u32, vp.height_px.max(1) as u32];
        let d = world.resource::<RenderDevice>().clone();
        let queue = world.resource::<RenderQueue>().clone();
        if world.get_resource::<Gpu>().is_none_or(|g| g.hdr != key.hdr) {
            world.insert_resource(Gpu::new(&d, &self.parts, size, key.hdr));
        }
        let mut gpu = world.resource_mut::<Gpu>();
        let g = &mut *gpu;
        if g.size != size {
            (g.depth, g.wire_group, g.fill_group) = target(&d, size, &g.wire, &g.fill, &g.uniform);
            g.size = size;
        }
        if !Arc::ptr_eq(&g.geometry.source, &self.parts) {
            g.geometry = Geometry::new(&d, &self.parts);
        }
        let mut params = self.params;
        params[6] = [
            vp.left_px as f32,
            vp.top_px as f32,
            info.pixels_per_point,
            params[6][3],
        ];
        queue.write_buffer(&g.uniform, 0, bytemuck::cast_slice(&params));
        // Submit before the egui pass, which has no depth attachment of its own.
        let mut enc = d.create_command_encoder(&default());
        {
            let mut pass = enc.begin_render_pass(&RenderPassDescriptor {
                label: Some("Kestrel depth"),
                color_attachments: &[],
                depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                    view: &g.depth,
                    depth_ops: Some(Operations {
                        load: LoadOp::Clear(1.),
                        store: StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                ..default()
            });
            pass.set_pipeline(&g.solid);
            pass.set_bind_group(0, &*g.solid_group, &[]);
            pass.set_vertex_buffer(0, *g.geometry.faces.slice(..));
            if let Some(id) = self.isolate {
                for part in g.geometry.ranges.iter().filter(|part| part.id == id) {
                    pass.draw(part.vertices.clone(), 0..1);
                }
            } else {
                pass.draw(0..g.geometry.vertices, 0..1);
            }
        }
        queue.submit([enc.finish()]);
    }
    fn render<'a>(
        &self,
        _: egui::PaintCallbackInfo,
        pass: &mut TrackedRenderPass<'a>,
        _: RenderEntity,
        _: EguiPipelineKey,
        world: &'a World,
    ) {
        if let Some(g) = world.get_resource::<Gpu>() {
            // Shade only visible faces of the inspected system, beneath its contour lines.
            if let Some(id) = self.selected {
                pass.set_render_pipeline(&g.fill);
                pass.set_bind_group(0, &g.fill_group, &[]);
                pass.set_vertex_buffer(0, g.geometry.faces.slice(..));
                for part in g.geometry.ranges.iter().filter(|part| part.id == id) {
                    pass.draw(part.vertices.clone(), 0..1);
                }
            }
            pass.set_render_pipeline(&g.wire);
            pass.set_bind_group(0, &g.wire_group, &[]);
            pass.set_vertex_buffer(0, g.geometry.lines.slice(..));
            if let Some(id) = self.isolate {
                for part in g.geometry.ranges.iter().filter(|part| part.id == id) {
                    pass.draw(0..4, part.lines.clone());
                }
            } else {
                // Instance zero is the neutral surface wash. Skip it over a selected fill.
                let first = u32::from(self.selected.is_some());
                pass.draw(0..4, first..g.geometry.instances);
            }
        }
    }
}

#[test]
fn picking_tracks_the_front_face_from_either_side() {
    let parts = [-1., 1.].map(|z| {
        let mut m = Model {
            part: usize::from(z > 0.),
            ..default()
        };
        m.block(Vec3::Z * z, Vec3::ONE, 1.);
        m
    });
    for (rotation, expected) in [
        (Quat::IDENTITY, 1),
        (Quat::from_rotation_y(std::f32::consts::PI), 0),
    ] {
        let view = View {
            rect: Rect::from_center_size(Pos2::ZERO, egui::vec2(200., 200.)),
            rotation,
            center: Vec3::ZERO,
            scale: 50.,
            eye_distance: None,
        };
        assert_eq!(
            view.pick(&parts, Quat::IDENTITY, Pos2::ZERO),
            Some(expected)
        );
    }
}
