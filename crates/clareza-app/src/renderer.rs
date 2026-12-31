//! 3D rendering with wgpu, into its own texture (MSAA + depth) that egui then
//! displays as an image.

use std::cell::Cell;

use clareza_geometry::ModelGeometry;
use eframe::egui;
use eframe::egui_wgpu::{RenderState, wgpu};
use glam::{Mat4, Vec3, Vec4};
use wgpu::util::DeviceExt;

use crate::section::MAX_CLIP_PLANES;

const SAMPLES: u32 = 4;
pub const COLOR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
pub const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// Vertex limit per buffer (32 B each → 64 MB).
const VERTICES_PER_BUFFER: usize = 2_000_000;

/// Vertex of a triangle or, for lines, a segment: `pos` is one end and
/// `normal`, the other.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    pos: [f32; 3],
    normal: [f32; 3],
    color: [u8; 4],
    element: u32,
}

impl Vertex {
    /// Of a drawing over the model, which belongs to no element. Without a
    /// normal, it keeps its exact color.
    pub fn of_face(pos: Vec3, normal: Vec3, color: [u8; 4], on_top: bool) -> Self {
        Self {
            pos: pos.into(),
            normal: normal.into(),
            color,
            element: on_top.into(),
        }
    }
}

/// Triangles and lines drawn over the model, in the coordinates of the scene.
/// Where they let something be seen through, they come last.
#[derive(Default)]
pub struct Strokes {
    faces: [Vec<Vertex>; 2],
    lines: [Vec<Vertex>; 2],
}

impl Strokes {
    pub fn face(&mut self, corners: [Vertex; 3]) {
        let clear = corners.iter().any(|c| c.color[3] < 255);
        self.faces[usize::from(clear)].extend(corners);
    }

    /// Vertices of faces and stretches of line: solid, and seen through.
    #[cfg(test)]
    pub fn sizes(&self) -> [[usize; 2]; 2] {
        [&self.faces, &self.lines].map(|s| [s[0].len(), s[1].len()])
    }

    /// `width` in points of the screen. With both ends in the same place, it is
    /// a dot.
    pub fn line(&mut self, [a, b]: [Vec3; 2], width: f32, color: [u8; 4], on_top: bool) {
        self.lines[usize::from(color[3] < 255)].push(Vertex {
            pos: a.into(),
            normal: b.into(),
            color,
            // Negative: in front of the model.
            element: (if on_top { -width } else { width }).to_bits(),
        });
    }
}

/// Splits what does not fit in a buffer.
fn buffers(device: &wgpu::Device, all: &[Vertex]) -> Vec<(wgpu::Buffer, u32)> {
    // Never in the middle of a triangle.
    (all.chunks(VERTICES_PER_BUFFER / 3 * 3))
        .map(|chunk| {
            let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("clareza-strokes"),
                contents: bytemuck::cast_slice(chunk),
                usage: wgpu::BufferUsages::VERTEX,
            });
            (buffer, chunk.len() as u32)
        })
        .collect()
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable, PartialEq)]
struct Uniforms {
    view_proj: [[f32; 4]; 4],
    eye: [f32; 4],
    params: [f32; 4],
    clip_planes: [[f32; 4]; MAX_CLIP_PLANES],
    screen: [f32; 4],
}

impl Uniforms {
    fn new(size: [u32; 2], shot: &Shot<'_>) -> Self {
        let mut planes = [[0.0f32; 4]; MAX_CLIP_PLANES];
        let count = shot.clip_planes.len().min(MAX_CLIP_PLANES);
        for (dst, src) in planes.iter_mut().zip(shot.clip_planes.iter().take(count)) {
            *dst = src.to_array();
        }
        let [w, h] = size.map(|v| v as f32);
        let [r, g, b] = shot.background.map(|c| f32::from(c) / 255.0);
        Self {
            view_proj: shot.view_proj.to_cols_array_2d(),
            eye: shot.eye.extend(1.0).to_array(),
            params: [
                shot.ghost_alpha,
                count as f32,
                f32::from(shot.inside),
                shot.strokes.unwrap_or(1.0),
            ],
            clip_planes: planes,
            screen: [
                w,
                h,
                // In a larger image the line gets thicker too.
                (h / 450.0).max(2.0),
                0.299 * r + 0.587 * g + 0.114 * b,
            ],
        }
    }
}

struct Target {
    views: TargetViews,
    texture_id: egui::TextureId,
}

struct TargetViews {
    size: [u32; 2],
    msaa: wgpu::TextureView,
    depth: wgpu::TextureView,
    resolve_texture: wgpu::Texture,
    resolve: wgpu::TextureView,
}

impl TargetViews {
    fn new(device: &wgpu::Device, size: [u32; 2]) -> Self {
        let texture = |label: &str, format, samples, usage| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: extent(size),
                mip_level_count: 1,
                sample_count: samples,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            })
        };
        let attachment = wgpu::TextureUsages::RENDER_ATTACHMENT;
        let resolve_texture = texture(
            "resolve",
            COLOR_FORMAT,
            1,
            attachment | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
        );
        Self {
            size,
            msaa: texture("msaa", COLOR_FORMAT, SAMPLES, attachment)
                .create_view(&Default::default()),
            depth: texture("depth", DEPTH_FORMAT, SAMPLES, attachment)
                .create_view(&Default::default()),
            resolve: resolve_texture.create_view(&Default::default()),
            resolve_texture,
        }
    }
}

/// Runs what was drawn and brings the image back (4 bytes per pixel).
pub fn read_image(
    rs: &RenderState,
    mut encoder: wgpu::CommandEncoder,
    texture: &wgpu::Texture,
    size: [u32; 2],
) -> Option<Vec<u8>> {
    // The rows of the copy are aligned to 256 bytes.
    let row = (size[0] * 4) as usize;
    let padded = row.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT as usize);
    let buffer = rs.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("clareza-snapshot"),
        size: (padded * size[1] as usize) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded as u32),
                rows_per_image: None,
            },
        },
        extent(size),
    );
    rs.queue.submit([encoder.finish()]);
    let (tx, rx) = std::sync::mpsc::channel();
    buffer.slice(..).map_async(wgpu::MapMode::Read, move |r| {
        let _ = tx.send(r.is_ok());
    });
    // A graphics card that doesn't answer leaves no image, instead of a window
    // that waits forever.
    let wait = wgpu::PollType::Wait {
        submission_index: None,
        timeout: Some(std::time::Duration::from_secs(20)),
    };
    rs.device.poll(wait).ok()?;
    if !rx.recv().ok()? {
        return None;
    }
    let data = buffer.slice(..).get_mapped_range().ok()?;
    let mut out = Vec::with_capacity(row * size[1] as usize);
    for line in data.chunks(padded) {
        out.extend_from_slice(&line[..row]);
    }
    Some(out)
}

fn extent(size: [u32; 2]) -> wgpu::Extent3d {
    wgpu::Extent3d {
        width: size[0],
        height: size[1],
        depth_or_array_layers: 1,
    }
}

/// From where and with which clips the scene is seen.
pub struct Shot<'a> {
    pub view_proj: Mat4,
    pub eye: Vec3,
    pub ghost_alpha: f32,
    pub clip_planes: &'a [Vec4],
    /// Eyes inside the model: interior lighting.
    pub inside: bool,
    /// Background color (sRGB).
    pub background: [u8; 3],
    /// With what the scripts drew over the model, and how many pixels a point
    /// of the screen has in it.
    pub strokes: Option<f32>,
}

type Buffers = Vec<(wgpu::Buffer, u32)>;

pub struct SceneRenderer {
    opaque: wgpu::RenderPipeline,
    transparent: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    uniforms: wgpu::Buffer,
    states: wgpu::Buffer,
    overrides: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    vertex_buffers: Vec<(wgpu::Buffer, u32)>,
    line: wgpu::RenderPipeline,
    line_ghost: wgpu::RenderPipeline,
    /// Line segments and how many there are.
    line_buffers: Vec<(wgpu::Buffer, u32)>,
    /// Pipelines of faces and lines: solid, and seen through.
    stroke_pipelines: [[wgpu::RenderPipeline; 2]; 2],
    strokes: [[Buffers; 2]; 2],
    target: Option<Target>,
    /// What the image has, with its background. `None` when the model, its
    /// states or its colors changed. The window repaints at each key, and
    /// without a graphics card a large model would take a second each time.
    drawn: Cell<Option<(Uniforms, [u8; 3])>>,
}

impl SceneRenderer {
    pub fn new(rs: &RenderState) -> Self {
        let device = &rs.device;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("clareza-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("clareza-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("clareza-pl"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });

        let attributes = wgpu::vertex_attr_array![
            0 => Float32x3, 1 => Float32x3, 2 => Unorm8x4, 3 => Uint32
        ];
        let vertex_layout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Vertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &attributes,
        };

        let segment_layout = wgpu::VertexBufferLayout {
            step_mode: wgpu::VertexStepMode::Instance,
            ..vertex_layout.clone()
        };

        let make = |vs: &str, fs: &str, blend: Option<wgpu::BlendState>, depth_write: bool| {
            let buffer = match vs {
                "vs_line" | "vs_stroke" => &segment_layout,
                _ => &vertex_layout,
            };
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(fs),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(vs),
                    compilation_options: Default::default(),
                    buffers: &[Some(buffer.clone())],
                },
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    cull_mode: None,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: Some(depth_write),
                    depth_compare: Some(wgpu::CompareFunction::LessEqual),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState {
                    count: SAMPLES,
                    ..Default::default()
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: COLOR_FORMAT,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let blend = Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING);
        let opaque = make("vs_main", "fs_opaque", None, true);
        let transparent = make("vs_main", "fs_transparent", blend, false);
        let line = make("vs_line", "fs_line", None, true);
        let line_ghost = make("vs_line", "fs_line_ghost", blend, false);
        let stroke_pipelines = [("vs_mark", "fs_mark"), ("vs_stroke", "fs_stroke")]
            .map(|(vs, fs)| [make(vs, fs, None, true), make(vs, fs, blend, false)]);

        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("clareza-uniforms"),
            size: std::mem::size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let states = Self::u32_storage_buffer(device, "clareza-states", 1);
        let overrides = Self::u32_storage_buffer(device, "clareza-overrides", 1);
        let bind_group = Self::bind_group(device, &layout, &uniforms, &states, &overrides);

        Self {
            opaque,
            transparent,
            layout,
            uniforms,
            states,
            overrides,
            bind_group,
            vertex_buffers: Vec::new(),
            line,
            line_ghost,
            line_buffers: Vec::new(),
            stroke_pipelines,
            strokes: Default::default(),
            target: None,
            drawn: Cell::new(None),
        }
    }

    fn u32_storage_buffer(device: &wgpu::Device, label: &str, count: usize) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: (count.max(1) * 4) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    fn bind_group(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        uniforms: &wgpu::Buffer,
        states: &wgpu::Buffer,
        overrides: &wgpu::Buffer,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("clareza-bg"),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniforms.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: states.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: overrides.as_entire_binding(),
                },
            ],
        })
    }

    /// Sends the model geometry to the GPU (replaces the previous one).
    pub fn upload(&mut self, rs: &RenderState, geom: &ModelGeometry) {
        self.drawn.set(None);
        let device = &rs.device;
        self.vertex_buffers.clear();
        self.line_buffers.clear();
        let mut chunk: Vec<Vertex> = Vec::with_capacity(VERTICES_PER_BUFFER.min(1 << 20));
        let flush = |chunk: &mut Vec<Vertex>, out: &mut Vec<(wgpu::Buffer, u32)>| {
            if chunk.is_empty() {
                return;
            }
            let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("clareza-vertices"),
                contents: bytemuck::cast_slice(chunk),
                usage: wgpu::BufferUsages::VERTEX,
            });
            out.push((buffer, chunk.len() as u32));
            chunk.clear();
        };
        let bytes = |c: [f32; 4]| c.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8);
        for (i, el) in geom.elements.iter().enumerate() {
            for part in &el.parts {
                let color = bytes(part.color);
                // Splits only between triangles. A single part can have more
                // than fits in a buffer.
                for triangle in part.indices.chunks(3) {
                    if chunk.len() + 3 > VERTICES_PER_BUFFER {
                        flush(&mut chunk, &mut self.vertex_buffers);
                    }
                    chunk.extend(triangle.iter().map(|&k| Vertex {
                        pos: part.positions[k as usize],
                        normal: part.normals[k as usize],
                        color,
                        element: i as u32,
                    }));
                }
            }
        }
        flush(&mut chunk, &mut self.vertex_buffers);
        for (i, el) in geom.elements.iter().enumerate() {
            for line in &el.lines {
                let color = bytes(line.color);
                for p in line.points.windows(2) {
                    if chunk.len() == VERTICES_PER_BUFFER {
                        flush(&mut chunk, &mut self.line_buffers);
                    }
                    chunk.push(Vertex {
                        pos: p[0],
                        normal: p[1],
                        color,
                        element: i as u32,
                    });
                }
            }
        }
        flush(&mut chunk, &mut self.line_buffers);

        self.states = Self::u32_storage_buffer(device, "clareza-states", geom.elements.len());
        self.overrides = Self::u32_storage_buffer(device, "clareza-overrides", geom.elements.len());
        self.bind_group = Self::bind_group(
            device,
            &self.layout,
            &self.uniforms,
            &self.states,
            &self.overrides,
        );
    }

    /// Replaces what is drawn over the model.
    pub fn set_strokes(&mut self, rs: &RenderState, strokes: &Strokes) {
        self.drawn.set(None);
        self.strokes = [&strokes.faces, &strokes.lines]
            .map(|s| [&s[0], &s[1]].map(|v| buffers(&rs.device, v)));
    }

    /// Updates the states (hidden/selected/ghost) of all elements.
    pub fn set_states(&self, rs: &RenderState, states: &[u32]) {
        self.drawn.set(None);
        if !states.is_empty() {
            rs.queue
                .write_buffer(&self.states, 0, bytemuck::cast_slice(states));
        }
    }

    /// Updates the per-element color overrides (`0` = original IFC color).
    pub fn set_color_overrides(&self, rs: &RenderState, overrides: &[u32]) {
        self.drawn.set(None);
        if !overrides.is_empty() {
            rs.queue
                .write_buffer(&self.overrides, 0, bytemuck::cast_slice(overrides));
        }
    }

    /// Renders the scene, if it changed, and returns the texture for egui to
    /// display. Always with the strokes, or always without them.
    pub fn render(&mut self, rs: &RenderState, size: [u32; 2], shot: &Shot<'_>) -> egui::TextureId {
        // A window across several screens can be larger than what the card draws:
        // the image is stretched.
        let max = rs.device.limits().max_texture_dimension_2d;
        let size = size.map(|s| s.clamp(1, max));
        self.ensure_target(rs, size);
        let target = self.target.as_ref().expect("target created above");
        let new = Some((Uniforms::new(size, shot), shot.background));
        if self.drawn.get() == new {
            return target.texture_id;
        }
        self.drawn.set(new);
        let encoder = self.draw(rs, &target.views, shot);
        rs.queue.submit([encoder.finish()]);
        target.texture_id
    }

    /// Renders off screen and returns the image (RGBA8).
    pub fn snapshot(&self, rs: &RenderState, size: [u32; 2], shot: &Shot<'_>) -> Option<Vec<u8>> {
        let views = TargetViews::new(&rs.device, size);
        let encoder = self.draw(rs, &views, shot);
        read_image(rs, encoder, &views.resolve_texture, size)
    }

    fn draw(
        &self,
        rs: &RenderState,
        target: &TargetViews,
        shot: &Shot<'_>,
    ) -> wgpu::CommandEncoder {
        let uniforms = Uniforms::new(target.size, shot);
        rs.queue
            .write_buffer(&self.uniforms, 0, bytemuck::bytes_of(&uniforms));

        let mut encoder = rs
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("clareza-scene"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target.msaa,
                    depth_slice: None,
                    resolve_target: Some(&target.resolve),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: f64::from(shot.background[0]) / 255.0,
                            g: f64::from(shot.background[1]) / 255.0,
                            b: f64::from(shot.background[2]) / 255.0,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Discard,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &target.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, &self.bind_group, &[]);
            for (i, (faces, lines)) in [
                (&self.opaque, &self.line),
                (&self.transparent, &self.line_ghost),
            ]
            .into_iter()
            .enumerate()
            {
                pass.set_pipeline(faces);
                for (buffer, count) in &self.vertex_buffers {
                    pass.set_vertex_buffer(0, buffer.slice(..));
                    pass.draw(0..*count, 0..1);
                }
                pass.set_pipeline(lines);
                for (buffer, count) in &self.line_buffers {
                    pass.set_vertex_buffer(0, buffer.slice(..));
                    pass.draw(0..6, 0..*count);
                }
                if shot.strokes.is_none() {
                    continue;
                }
                let [faces, lines] = &self.strokes;
                pass.set_pipeline(&self.stroke_pipelines[0][i]);
                for (buffer, count) in &faces[i] {
                    pass.set_vertex_buffer(0, buffer.slice(..));
                    pass.draw(0..*count, 0..1);
                }
                pass.set_pipeline(&self.stroke_pipelines[1][i]);
                for (buffer, count) in &lines[i] {
                    pass.set_vertex_buffer(0, buffer.slice(..));
                    pass.draw(0..6, 0..*count);
                }
            }
        }
        encoder
    }

    fn ensure_target(&mut self, rs: &RenderState, size: [u32; 2]) {
        if self.target.as_ref().is_some_and(|t| t.views.size == size) {
            return;
        }
        self.drawn.set(None);
        let device = &rs.device;
        let views = TargetViews::new(device, size);
        let mut egui_renderer = rs.renderer.write();
        let texture_id = match &self.target {
            Some(old) => {
                egui_renderer.update_egui_texture_from_wgpu_texture(
                    device,
                    &views.resolve,
                    wgpu::FilterMode::Linear,
                    old.texture_id,
                );
                old.texture_id
            }
            None => egui_renderer.register_native_texture(
                device,
                &views.resolve,
                wgpu::FilterMode::Linear,
            ),
        };
        self.target = Some(Target { views, texture_id });
    }
}
