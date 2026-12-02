use std::sync::{Arc, RwLock};

use bytemuck::{Pod, Zeroable};
use egui_wgpu::{CallbackResources, CallbackTrait};
use wgpu::{
    util::{BufferInitDescriptor, DeviceExt},
    BufferUsages, PrimitiveTopology, ShaderStages,
};

use crate::parser::{self, BoundingBox, ColorMode};

pub mod camera;
pub mod shaders;

pub struct RenderCallback {
    pub shared: Arc<RwLock<SharedState>>,
}

impl RenderCallback {
    pub fn new(shared: Arc<RwLock<SharedState>>) -> Self {
        Self { shared }
    }
}

pub struct SharedState {
    pub program: Option<parser::GCodeProgram>,
    pub view_proj: [[f32; 4]; 4],
    pub layer_min: u32,
    pub layer_max: u32,
    pub max_segment_index: u32,
    pub needs_upload: bool,
    pub grid_dirty: bool,
    pub target_format: Option<wgpu::TextureFormat>,
    pub color_mode: ColorMode,
    pub show_travel: bool,
    pub travel_opacity: f32,
    pub show_grid: bool,
    pub show_toolhead: bool,
    pub line_width: f32,
    pub light_theme: bool,
    pub is_2d: bool,
    pub viewport_size_px: [u32; 2],
    pub head_pos: [f32; 3],
    pub head_is_drawing: bool,
    pub has_head: bool,
    pub bounds: Option<BoundingBox>,
}

impl SharedState {
    pub fn new(program: Option<parser::GCodeProgram>) -> Self {
        Self {
            program,
            view_proj: camera::mat4_identity(),
            layer_min: 0,
            layer_max: u32::MAX,
            max_segment_index: u32::MAX,
            needs_upload: false,
            grid_dirty: true,
            target_format: None,
            color_mode: ColorMode::MoveType,
            show_travel: true,
            travel_opacity: 0.45,
            show_grid: true,
            show_toolhead: true,
            line_width: 2.0,
            light_theme: false,
            is_2d: false,
            viewport_size_px: [800, 600],
            head_pos: [0.0; 3],
            head_is_drawing: false,
            has_head: false,
            bounds: None,
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct SegmentInstance {
    pub start: [f32; 3],
    pub end: [f32; 3],
    pub meta: [u32; 4],
    pub metrics: [f32; 4],
}

impl SegmentInstance {
    const fn desc() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Self>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &[
                wgpu::VertexAttribute {
                    offset: 0,
                    shader_location: 0,
                    format: wgpu::VertexFormat::Float32x3,
                },
                wgpu::VertexAttribute {
                    offset: std::mem::size_of::<[f32; 3]>() as wgpu::BufferAddress,
                    shader_location: 1,
                    format: wgpu::VertexFormat::Float32x3,
                },
                wgpu::VertexAttribute {
                    offset: (2 * std::mem::size_of::<[f32; 3]>()) as wgpu::BufferAddress,
                    shader_location: 2,
                    format: wgpu::VertexFormat::Uint32x4,
                },
                wgpu::VertexAttribute {
                    offset: (2 * std::mem::size_of::<[f32; 3]>()
                        + std::mem::size_of::<[u32; 4]>())
                        as wgpu::BufferAddress,
                    shader_location: 3,
                    format: wgpu::VertexFormat::Float32x4,
                },
            ],
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
struct GridVertex {
    position: [f32; 3],
    color: [f32; 4],
}

impl GridVertex {
    const fn desc() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Self>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute {
                    offset: 0,
                    shader_location: 0,
                    format: wgpu::VertexFormat::Float32x3,
                },
                wgpu::VertexAttribute {
                    offset: std::mem::size_of::<[f32; 3]>() as wgpu::BufferAddress,
                    shader_location: 1,
                    format: wgpu::VertexFormat::Float32x4,
                },
            ],
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
struct BgUniforms {
    bg_top: [f32; 4],
    bg_bottom: [f32; 4],
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
struct GridUniforms {
    view_proj: [[f32; 4]; 4],
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
struct SegmentUniforms {
    view_proj: [[f32; 4]; 4],
    viewport_and_width: [f32; 4],
    filter_params: [u32; 4],
    flags: [u32; 4],
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
struct HeadUniforms {
    view_proj: [[f32; 4]; 4],
    head_pos: [f32; 4],
    viewport_and_radius: [f32; 4],
}

struct OffscreenTargets {
    size: [u32; 2],
    _color_tex: wgpu::Texture,
    color_view: wgpu::TextureView,
    _depth_tex: wgpu::Texture,
    depth_view: wgpu::TextureView,
    blit_bind_group: wgpu::BindGroup,
}

pub struct RenderResources {
    target_format: wgpu::TextureFormat,
    bg_pipeline: wgpu::RenderPipeline,
    bg_uniform_buffer: wgpu::Buffer,
    bg_bind_group: wgpu::BindGroup,
    grid_pipeline: wgpu::RenderPipeline,
    grid_uniform_buffer: wgpu::Buffer,
    grid_bind_group: wgpu::BindGroup,
    grid_vertex_buffer: wgpu::Buffer,
    grid_vertex_count: u32,
    draw_pipeline: wgpu::RenderPipeline,
    travel_pipeline: wgpu::RenderPipeline,
    segment_uniform_buffer: wgpu::Buffer,
    segment_bind_group: wgpu::BindGroup,
    instance_buffer: wgpu::Buffer,
    draw_instance_count: u32,
    travel_instance_count: u32,
    head_pipeline: wgpu::RenderPipeline,
    head_uniform_buffer: wgpu::Buffer,
    head_bind_group: wgpu::BindGroup,
    blit_pipeline: wgpu::RenderPipeline,
    blit_bind_group_layout: wgpu::BindGroupLayout,
    blit_sampler: wgpu::Sampler,
    offscreen: Option<OffscreenTargets>,
    has_data: bool,
}

fn create_offscreen_targets(
    device: &wgpu::Device,
    target_format: wgpu::TextureFormat,
    blit_layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    size: [u32; 2],
) -> OffscreenTargets {
    let extent = wgpu::Extent3d {
        width: size[0],
        height: size[1],
        depth_or_array_layers: 1,
    };

    let color_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("offscreen_color"),
        size: extent,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: target_format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let color_view = color_tex.create_view(&wgpu::TextureViewDescriptor::default());

    let depth_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("offscreen_depth"),
        size: extent,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Depth32Float,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let depth_view = depth_tex.create_view(&wgpu::TextureViewDescriptor::default());

    let blit_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("blit_bind_group"),
        layout: blit_layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&color_view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    });

    OffscreenTargets {
        size,
        _color_tex: color_tex,
        color_view,
        _depth_tex: depth_tex,
        depth_view,
        blit_bind_group,
    }
}

pub fn build_instances(program: &parser::GCodeProgram) -> (Vec<SegmentInstance>, u32, u32) {
    let mut draw_instances = Vec::with_capacity(program.stats.draw_segments);
    let mut travel_instances = Vec::with_capacity(program.stats.travel_segments);

    let z_min = if program.bounds.is_valid() {
        program.bounds.min_z
    } else {
        0.0
    };
    let z_span = if program.bounds.is_valid() {
        (program.bounds.max_z - program.bounds.min_z).max(0.001)
    } else {
        1.0
    };
    let f_min = program.stats.min_feedrate;
    let f_span = (program.stats.max_feedrate - f_min).max(1.0);
    let total = program.segments.len().saturating_sub(1).max(1) as f32;

    for seg in &program.segments {
        let mid_z = (seg.start.z + seg.end.z) * 0.5;
        let z_norm = ((mid_z - z_min) / z_span).clamp(0.0, 1.0);
        let f_norm = ((seg.feedrate - f_min) / f_span).clamp(0.0, 1.0);
        let p_norm = (seg.segment_index as f32 / total).clamp(0.0, 1.0);

        let inst = SegmentInstance {
            start: [seg.start.x, seg.start.y, seg.start.z],
            end: [seg.end.x, seg.end.y, seg.end.z],
            meta: [
                seg.is_drawing as u32,
                seg.layer_index,
                seg.segment_index,
                0,
            ],
            metrics: [f_norm, z_norm, p_norm, 0.0],
        };
        if seg.is_drawing {
            draw_instances.push(inst);
        } else {
            travel_instances.push(inst);
        }
    }

    let draw_count = draw_instances.len() as u32;
    let travel_count = travel_instances.len() as u32;
    draw_instances.extend(travel_instances);
    (draw_instances, draw_count, travel_count)
}

fn build_grid_vertices(bounds: Option<&BoundingBox>, light_theme: bool) -> Vec<GridVertex> {
    let (min_x, max_x, min_y, max_y) = if let Some(b) = bounds.filter(|b| b.is_valid()) {
        let pad = 20.0_f32;
        let x0 = ((b.min_x - pad) / 10.0).floor() * 10.0;
        let x1 = ((b.max_x + pad) / 10.0).ceil() * 10.0;
        let y0 = ((b.min_y - pad) / 10.0).floor() * 10.0;
        let y1 = ((b.max_y + pad) / 10.0).ceil() * 10.0;
        (x0.min(0.0), x1.max(220.0), y0.min(0.0), y1.max(220.0))
    } else {
        (0.0, 220.0, 0.0, 220.0)
    };

    let minor_col = if light_theme {
        [0.78, 0.80, 0.84, 0.55]
    } else {
        [0.20, 0.23, 0.28, 0.45]
    };
    let major_col = if light_theme {
        [0.64, 0.68, 0.74, 0.75]
    } else {
        [0.30, 0.34, 0.42, 0.70]
    };
    let border_col = if light_theme {
        [0.45, 0.50, 0.58, 0.9]
    } else {
        [0.42, 0.48, 0.58, 0.85]
    };

    let z = -0.02_f32;
    let mut verts = Vec::new();

    let step = 10.0_f32;
    let mut x = min_x;
    while x <= max_x + 0.01 {
        let is_major = (x / 50.0).fract().abs() < 0.01 || ((x / 50.0).fract().abs() - 1.0).abs() < 0.01;
        let is_edge = (x - min_x).abs() < 0.01 || (x - max_x).abs() < 0.01;
        let col = if is_edge {
            border_col
        } else if is_major {
            major_col
        } else {
            minor_col
        };
        verts.push(GridVertex {
            position: [x, min_y, z],
            color: col,
        });
        verts.push(GridVertex {
            position: [x, max_y, z],
            color: col,
        });
        x += step;
    }

    let mut y = min_y;
    while y <= max_y + 0.01 {
        let is_major = (y / 50.0).fract().abs() < 0.01 || ((y / 50.0).fract().abs() - 1.0).abs() < 0.01;
        let is_edge = (y - min_y).abs() < 0.01 || (y - max_y).abs() < 0.01;
        let col = if is_edge {
            border_col
        } else if is_major {
            major_col
        } else {
            minor_col
        };
        verts.push(GridVertex {
            position: [min_x, y, z],
            color: col,
        });
        verts.push(GridVertex {
            position: [max_x, y, z],
            color: col,
        });
        y += step;
    }

    // Origin axes (X = Red, Y = Green, Z = Blue)
    let axis_len = 30.0_f32;
    let oz = -0.01_f32;
    verts.push(GridVertex {
        position: [0.0, 0.0, oz],
        color: [0.95, 0.26, 0.26, 0.95],
    });
    verts.push(GridVertex {
        position: [axis_len, 0.0, oz],
        color: [0.95, 0.26, 0.26, 0.95],
    });
    verts.push(GridVertex {
        position: [0.0, 0.0, oz],
        color: [0.22, 0.85, 0.36, 0.95],
    });
    verts.push(GridVertex {
        position: [0.0, axis_len, oz],
        color: [0.22, 0.85, 0.36, 0.95],
    });
    verts.push(GridVertex {
        position: [0.0, 0.0, oz],
        color: [0.26, 0.56, 0.98, 0.95],
    });
    verts.push(GridVertex {
        position: [0.0, 0.0, axis_len],
        color: [0.26, 0.56, 0.98, 0.95],
    });

    verts
}

fn create_uniform_bind_group(
    device: &wgpu::Device,
    label: &str,
    visibility: ShaderStages,
    buffer: &wgpu::Buffer,
) -> (wgpu::BindGroupLayout, wgpu::BindGroup) {
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some(label),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }],
    });
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(label),
        layout: &layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: buffer.as_entire_binding(),
        }],
    });
    (layout, bind_group)
}

pub fn create_render_resources(
    device: &wgpu::Device,
    target_format: wgpu::TextureFormat,
) -> RenderResources {
    let depth_format = wgpu::TextureFormat::Depth32Float;

    // 1. Background pipeline
    let bg_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("bg_shader"),
        source: wgpu::ShaderSource::Wgsl(std::borrow::Cow::Borrowed(shaders::BG_SHADER)),
    });
    let bg_uniform_buffer = device.create_buffer_init(&BufferInitDescriptor {
        label: Some("bg_uniforms"),
        contents: bytemuck::cast_slice(&[BgUniforms {
            bg_top: [0.07, 0.08, 0.11, 1.0],
            bg_bottom: [0.04, 0.05, 0.07, 1.0],
        }]),
        usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
    });
    let (bg_layout, bg_bind_group) = create_uniform_bind_group(
        device,
        "bg_uniforms",
        ShaderStages::FRAGMENT,
        &bg_uniform_buffer,
    );
    let bg_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("bg_pipeline_layout"),
        bind_group_layouts: &[Some(&bg_layout)],
        immediate_size: 0,
    });
    let bg_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("bg_pipeline"),
        layout: Some(&bg_pipeline_layout),
        vertex: wgpu::VertexState {
            module: &bg_shader,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module: &bg_shader,
            entry_point: Some("fs_main"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: target_format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState {
            topology: PrimitiveTopology::TriangleList,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: depth_format,
            depth_write_enabled: Some(false),
            depth_compare: Some(wgpu::CompareFunction::Always),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    });

    // 2. Grid pipeline
    let grid_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("grid_shader"),
        source: wgpu::ShaderSource::Wgsl(std::borrow::Cow::Borrowed(shaders::GRID_SHADER)),
    });
    let grid_uniform_buffer = device.create_buffer_init(&BufferInitDescriptor {
        label: Some("grid_uniforms"),
        contents: bytemuck::cast_slice(&[GridUniforms {
            view_proj: camera::mat4_identity(),
        }]),
        usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
    });
    let (grid_layout, grid_bind_group) = create_uniform_bind_group(
        device,
        "grid_uniforms",
        ShaderStages::VERTEX,
        &grid_uniform_buffer,
    );
    let grid_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("grid_pipeline_layout"),
        bind_group_layouts: &[Some(&grid_layout)],
        immediate_size: 0,
    });
    let grid_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("grid_pipeline"),
        layout: Some(&grid_pipeline_layout),
        vertex: wgpu::VertexState {
            module: &grid_shader,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[GridVertex::desc()],
        },
        fragment: Some(wgpu::FragmentState {
            module: &grid_shader,
            entry_point: Some("fs_main"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: target_format,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState {
            topology: PrimitiveTopology::LineList,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: depth_format,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::LessEqual),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    });
    let initial_grid = build_grid_vertices(None, false);
    let grid_vertex_count = initial_grid.len() as u32;
    let grid_vertex_buffer = device.create_buffer_init(&BufferInitDescriptor {
        label: Some("grid_vertex_buffer"),
        contents: bytemuck::cast_slice(&initial_grid),
        usage: BufferUsages::VERTEX | BufferUsages::COPY_DST,
    });

    // 3. Segment pipelines (drawing + travel)
    let segment_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("segment_shader"),
        source: wgpu::ShaderSource::Wgsl(std::borrow::Cow::Borrowed(shaders::SEGMENT_SHADER)),
    });
    let segment_uniform_buffer = device.create_buffer_init(&BufferInitDescriptor {
        label: Some("segment_uniforms"),
        contents: bytemuck::cast_slice(&[SegmentUniforms {
            view_proj: camera::mat4_identity(),
            viewport_and_width: [800.0, 600.0, 2.0, 0.45],
            filter_params: [0, u32::MAX, u32::MAX, 0],
            flags: [1, 0, 0, 0],
        }]),
        usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
    });
    let (segment_layout, segment_bind_group) = create_uniform_bind_group(
        device,
        "segment_uniforms",
        ShaderStages::VERTEX,
        &segment_uniform_buffer,
    );
    let segment_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("segment_pipeline_layout"),
        bind_group_layouts: &[Some(&segment_layout)],
        immediate_size: 0,
    });
    let make_segment_pipeline = |label: &str, depth_write: bool| {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label),
            layout: Some(&segment_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &segment_shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[SegmentInstance::desc()],
            },
            fragment: Some(wgpu::FragmentState {
                module: &segment_shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target_format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: PrimitiveTopology::TriangleList,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: depth_format,
                depth_write_enabled: Some(depth_write),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        })
    };
    let draw_pipeline = make_segment_pipeline("draw_segment_pipeline", true);
    let travel_pipeline = make_segment_pipeline("travel_segment_pipeline", false);

    let empty_instances: [SegmentInstance; 0] = [];
    let instance_buffer = device.create_buffer_init(&BufferInitDescriptor {
        label: Some("segment_instance_buffer"),
        contents: bytemuck::cast_slice(&empty_instances),
        usage: BufferUsages::VERTEX | BufferUsages::COPY_DST,
    });

    // 4. Toolhead pipeline
    let head_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("head_shader"),
        source: wgpu::ShaderSource::Wgsl(std::borrow::Cow::Borrowed(shaders::HEAD_SHADER)),
    });
    let head_uniform_buffer = device.create_buffer_init(&BufferInitDescriptor {
        label: Some("head_uniforms"),
        contents: bytemuck::cast_slice(&[HeadUniforms {
            view_proj: camera::mat4_identity(),
            head_pos: [0.0; 4],
            viewport_and_radius: [800.0, 600.0, 12.0, 0.0],
        }]),
        usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
    });
    let (head_layout, head_bind_group) = create_uniform_bind_group(
        device,
        "head_uniforms",
        ShaderStages::VERTEX | ShaderStages::FRAGMENT,
        &head_uniform_buffer,
    );
    let head_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("head_pipeline_layout"),
        bind_group_layouts: &[Some(&head_layout)],
        immediate_size: 0,
    });
    let head_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("head_pipeline"),
        layout: Some(&head_pipeline_layout),
        vertex: wgpu::VertexState {
            module: &head_shader,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module: &head_shader,
            entry_point: Some("fs_main"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: target_format,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState {
            topology: PrimitiveTopology::TriangleList,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: depth_format,
            depth_write_enabled: Some(false),
            depth_compare: Some(wgpu::CompareFunction::Always),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    });

    // 5. Blit pipeline (renders into egui pass, no depth attachment)
    let blit_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("blit_shader"),
        source: wgpu::ShaderSource::Wgsl(std::borrow::Cow::Borrowed(shaders::BLIT_SHADER)),
    });
    let blit_bind_group_layout =
        device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("blit_bind_group_layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
    let blit_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("blit_sampler"),
        address_mode_u: wgpu::AddressMode::ClampToEdge,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        address_mode_w: wgpu::AddressMode::ClampToEdge,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Nearest,
        ..Default::default()
    });
    let blit_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("blit_pipeline_layout"),
        bind_group_layouts: &[Some(&blit_bind_group_layout)],
        immediate_size: 0,
    });
    let blit_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("blit_pipeline"),
        layout: Some(&blit_pipeline_layout),
        vertex: wgpu::VertexState {
            module: &blit_shader,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module: &blit_shader,
            entry_point: Some("fs_main"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: target_format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState {
            topology: PrimitiveTopology::TriangleList,
            ..Default::default()
        },
        depth_stencil: None,
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    });

    RenderResources {
        target_format,
        bg_pipeline,
        bg_uniform_buffer,
        bg_bind_group,
        grid_pipeline,
        grid_uniform_buffer,
        grid_bind_group,
        grid_vertex_buffer,
        grid_vertex_count,
        draw_pipeline,
        travel_pipeline,
        segment_uniform_buffer,
        segment_bind_group,
        instance_buffer,
        draw_instance_count: 0,
        travel_instance_count: 0,
        head_pipeline,
        head_uniform_buffer,
        head_bind_group,
        blit_pipeline,
        blit_bind_group_layout,
        blit_sampler,
        offscreen: None,
        has_data: false,
    }
}

impl CallbackTrait for RenderCallback {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _screen_descriptor: &egui_wgpu::ScreenDescriptor,
        _egui_encoder: &mut wgpu::CommandEncoder,
        callback_resources: &mut CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        if callback_resources.get::<RenderResources>().is_none() {
            let target_format = self.shared.read().unwrap().target_format;
            if let Some(fmt) = target_format {
                let new_resources = create_render_resources(device, fmt);
                callback_resources.insert(new_resources);
            }
        }

        let resources = match callback_resources.get_mut::<RenderResources>() {
            Some(r) => r,
            None => return Vec::new(),
        };

        let (
            program,
            needs_upload,
            grid_dirty,
            bounds,
            view_proj,
            vp_px,
            line_width,
            travel_opacity,
            layer_min,
            layer_max,
            max_segment_index,
            color_mode,
            show_travel,
            show_grid,
            show_toolhead,
            light_theme,
            is_2d,
            head_pos,
            head_is_drawing,
            has_head,
        ) = {
            let state = self.shared.read().unwrap();
            (
                state.program.clone(),
                state.needs_upload || !resources.has_data,
                state.grid_dirty,
                state.bounds.clone(),
                state.view_proj,
                state.viewport_size_px,
                state.line_width,
                state.travel_opacity,
                state.layer_min,
                state.layer_max,
                state.max_segment_index,
                state.color_mode.as_u32(),
                state.show_travel,
                state.show_grid,
                state.show_toolhead,
                state.light_theme,
                state.is_2d,
                state.head_pos,
                state.head_is_drawing,
                state.has_head,
            )
        };

        let max_dim = device.limits().max_texture_dimension_2d.max(64);
        let tex_size = [
            vp_px[0].clamp(2, max_dim),
            vp_px[1].clamp(2, max_dim),
        ];

        let need_new_offscreen = match &resources.offscreen {
            Some(o) => o.size != tex_size,
            None => true,
        };
        if need_new_offscreen {
            resources.offscreen = Some(create_offscreen_targets(
                device,
                resources.target_format,
                &resources.blit_bind_group_layout,
                &resources.blit_sampler,
                tex_size,
            ));
        }

        if grid_dirty {
            let grid_verts = build_grid_vertices(bounds.as_ref(), light_theme);
            let grid_bytes = std::mem::size_of_val(&*grid_verts) as wgpu::BufferAddress;
            if resources.grid_vertex_buffer.size() < grid_bytes {
                resources.grid_vertex_buffer = device.create_buffer_init(&BufferInitDescriptor {
                    label: Some("grid_vertex_buffer"),
                    contents: bytemuck::cast_slice(&grid_verts),
                    usage: BufferUsages::VERTEX | BufferUsages::COPY_DST,
                });
            } else if grid_bytes > 0 {
                queue.write_buffer(
                    &resources.grid_vertex_buffer,
                    0,
                    bytemuck::cast_slice(&grid_verts),
                );
            }
            resources.grid_vertex_count = grid_verts.len() as u32;
            self.shared.write().unwrap().grid_dirty = false;
        }

        let mut total_segments = 0u32;
        if let Some(ref program) = program {
            total_segments = program.segments.len() as u32;
            if needs_upload {
                let (instances, draw_count, travel_count) = build_instances(program);
                let byte_size = std::mem::size_of_val(&*instances) as wgpu::BufferAddress;
                if byte_size > 0 {
                    if resources.instance_buffer.size() < byte_size {
                        resources.instance_buffer =
                            device.create_buffer_init(&BufferInitDescriptor {
                                label: Some("segment_instance_buffer"),
                                contents: bytemuck::cast_slice(&instances),
                                usage: BufferUsages::VERTEX | BufferUsages::COPY_DST,
                            });
                    } else {
                        queue.write_buffer(
                            &resources.instance_buffer,
                            0,
                            bytemuck::cast_slice(&instances),
                        );
                    }
                }
                resources.draw_instance_count = draw_count;
                resources.travel_instance_count = travel_count;
                resources.has_data = true;
                self.shared.write().unwrap().needs_upload = false;
            }
        } else {
            resources.draw_instance_count = 0;
            resources.travel_instance_count = 0;
            resources.has_data = true;
            self.shared.write().unwrap().needs_upload = false;
        }

        // Write uniforms
        let bg_uniforms = if light_theme {
            BgUniforms {
                bg_top: [0.95, 0.96, 0.98, 1.0],
                bg_bottom: [0.89, 0.91, 0.94, 1.0],
            }
        } else {
            BgUniforms {
                bg_top: [0.085, 0.098, 0.125, 1.0],
                bg_bottom: [0.045, 0.052, 0.068, 1.0],
            }
        };
        queue.write_buffer(
            &resources.bg_uniform_buffer,
            0,
            bytemuck::cast_slice(&[bg_uniforms]),
        );

        queue.write_buffer(
            &resources.grid_uniform_buffer,
            0,
            bytemuck::cast_slice(&[GridUniforms { view_proj }]),
        );

        queue.write_buffer(
            &resources.segment_uniform_buffer,
            0,
            bytemuck::cast_slice(&[SegmentUniforms {
                view_proj,
                viewport_and_width: [
                    tex_size[0] as f32,
                    tex_size[1] as f32,
                    line_width,
                    travel_opacity,
                ],
                filter_params: [layer_min, layer_max, max_segment_index, color_mode],
                flags: [
                    show_travel as u32,
                    light_theme as u32,
                    is_2d as u32,
                    total_segments,
                ],
            }]),
        );

        let show_head_f = if show_toolhead && has_head { 1.0 } else { 0.0 };
        queue.write_buffer(
            &resources.head_uniform_buffer,
            0,
            bytemuck::cast_slice(&[HeadUniforms {
                view_proj,
                head_pos: [
                    head_pos[0],
                    head_pos[1],
                    head_pos[2],
                    if head_is_drawing { 1.0 } else { 0.0 },
                ],
                viewport_and_radius: [
                    tex_size[0] as f32,
                    tex_size[1] as f32,
                    12.0,
                    show_head_f,
                ],
            }]),
        );

        // Render scene into offscreen color + depth target
        let Some(ref offscreen) = resources.offscreen else {
            return Vec::new();
        };
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("gcode_offscreen_encoder"),
        });

        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("gcode_offscreen_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &offscreen.color_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &offscreen.depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });

            // 1. Background gradient
            pass.set_pipeline(&resources.bg_pipeline);
            pass.set_bind_group(0, &resources.bg_bind_group, &[]);
            pass.draw(0..3, 0..1);

            // 2. Bed grid & origin axes
            if show_grid && resources.grid_vertex_count > 0 {
                pass.set_pipeline(&resources.grid_pipeline);
                pass.set_bind_group(0, &resources.grid_bind_group, &[]);
                pass.set_vertex_buffer(0, resources.grid_vertex_buffer.slice(..));
                pass.draw(0..resources.grid_vertex_count, 0..1);
            }

            // 3. Drawing segments (depth write ON)
            if resources.draw_instance_count > 0 {
                pass.set_pipeline(&resources.draw_pipeline);
                pass.set_bind_group(0, &resources.segment_bind_group, &[]);
                pass.set_vertex_buffer(0, resources.instance_buffer.slice(..));
                pass.draw(0..6, 0..resources.draw_instance_count);
            }

            // 4. Travel segments (depth write OFF, dashed)
            if show_travel && resources.travel_instance_count > 0 {
                let start = resources.draw_instance_count;
                let end = start + resources.travel_instance_count;
                pass.set_pipeline(&resources.travel_pipeline);
                pass.set_bind_group(0, &resources.segment_bind_group, &[]);
                pass.set_vertex_buffer(0, resources.instance_buffer.slice(..));
                pass.draw(0..6, start..end);
            }

            // 5. Active toolhead marker
            if show_toolhead && has_head {
                pass.set_pipeline(&resources.head_pipeline);
                pass.set_bind_group(0, &resources.head_bind_group, &[]);
                pass.draw(0..6, 0..1);
            }
        }

        vec![encoder.finish()]
    }

    fn paint(
        &self,
        _info: egui::PaintCallbackInfo,
        render_pass: &mut wgpu::RenderPass<'static>,
        callback_resources: &CallbackResources,
    ) {
        let Some(resources) = callback_resources.get::<RenderResources>() else {
            return;
        };
        let Some(ref offscreen) = resources.offscreen else {
            return;
        };

        render_pass.set_pipeline(&resources.blit_pipeline);
        render_pass.set_bind_group(0, &offscreen.blit_bind_group, &[]);
        render_pass.draw(0..3, 0..1);
    }
}
