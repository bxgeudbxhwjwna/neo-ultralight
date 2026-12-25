//! Ultralight GPUDriver ABI and an optional, real wgpu/DX12 implementation.
//!
//! The HTML backend currently rasterizes a View on the CPU. `render_cpu_view`
//! transfers those pixels into a GPU texture and draws them into a distinct
//! render-target texture. This is genuine GPU texture rendering, not a GPU
//! implementation of HTML/CSS rasterization. External ULGPUDriver callbacks
//! receive the same texture, geometry, render-buffer, and command updates.
use crate::gpu::{GpuContext, GpuTexture};
use crate::types::{ULBitmap, ULIntRect, ULRenderTarget, ULView};
use core::ffi::{c_char, c_void};
use std::cell::Cell;
use std::collections::HashMap;
use std::ffi::CString;
use std::mem::offset_of;
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};

thread_local! {
    /// Only same-thread callback re-entry may be deferred. Other threads must
    /// wait for the process-wide platform registration lock.
    static EXTERNAL_CALLBACK_DEPTH: Cell<usize> = const { Cell::new(0) };
}

struct ExternalCallback;
impl ExternalCallback {
    fn enter() -> Self {
        EXTERNAL_CALLBACK_DEPTH.with(|depth| depth.set(depth.get() + 1));
        Self
    }
}
impl Drop for ExternalCallback {
    fn drop(&mut self) {
        EXTERNAL_CALLBACK_DEPTH.with(|depth| depth.set(depth.get() - 1));
    }
}
fn in_external_callback() -> bool {
    EXTERNAL_CALLBACK_DEPTH.with(|depth| depth.get() != 0)
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct ULRenderBuffer {
    pub texture_id: u32,
    pub width: u32,
    pub height: u32,
    pub has_stencil_buffer: bool,
    pub has_depth_buffer: bool,
}

#[repr(C, packed)]
#[derive(Clone, Copy, Default)]
pub struct ULVertex2f4ub2f {
    pub pos: [f32; 2],
    pub color: [u8; 4],
    pub obj: [f32; 2],
}

#[repr(C, packed)]
#[derive(Clone, Copy, Default)]
pub struct ULVertex2f4ub2f2f28f {
    pub pos: [f32; 2],
    pub color: [u8; 4],
    pub tex: [f32; 2],
    pub obj: [f32; 2],
    pub data0: [f32; 4],
    pub data1: [f32; 4],
    pub data2: [f32; 4],
    pub data3: [f32; 4],
    pub data4: [f32; 4],
    pub data5: [f32; 4],
    pub data6: [f32; 4],
}

#[repr(C, packed)]
#[derive(Clone, Copy, Debug, Default)]
pub struct ULVertex2f2ui {
    pub pos: [f32; 2],
    pub header_addr: u32,
    pub path_slot: u32,
}

pub type ULVertexBufferFormat = i32;
pub const VERTEX_BUFFER_FORMAT_2F_4UB_2F: ULVertexBufferFormat = 0;
pub const VERTEX_BUFFER_FORMAT_2F_4UB_2F_2F_28F: ULVertexBufferFormat = 1;
pub const VERTEX_BUFFER_FORMAT_2F_2UI: ULVertexBufferFormat = 2;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ULVertexBuffer {
    pub format: ULVertexBufferFormat,
    pub size: u32,
    pub data: *mut u8,
}

pub type ULIndexType = u32;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ULIndexBuffer {
    pub size: u32,
    pub data: *mut u8,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct ULMatrix4x4 {
    pub data: [f32; 16],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct ULVec4 {
    pub value: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct ULGPUState {
    pub viewport_width: u32,
    pub viewport_height: u32,
    pub transform: ULMatrix4x4,
    pub enable_texturing: bool,
    pub enable_blend: bool,
    pub blend_src_factor: u8,
    pub blend_dst_factor: u8,
    pub blend_equation: u8,
    pub shader_type: u8,
    pub render_buffer_id: u32,
    pub texture_1_id: u32,
    pub texture_2_id: u32,
    pub texture_3_id: u32,
    pub texture_4_id: u32,
    pub uniform_integer: [i32; 8],
    pub uniform_scalar: [f32; 8],
    pub uniform_vector: [ULVec4; 8],
    pub clip_size: u8,
    pub clip: [ULMatrix4x4; 8],
    pub enable_scissor: bool,
    pub scissor_rect: ULIntRect,
}

pub const SHADER_TYPE_FILL: u8 = 0;
pub const SHADER_TYPE_FILL_PATH: u8 = 1;
pub const SHADER_TYPE_FILTER_BASIC: u8 = 2;
pub const SHADER_TYPE_FILTER_BLUR: u8 = 3;
pub const SHADER_TYPE_FILTER_DROP_SHADOW: u8 = 4;
pub const SHADER_TYPE_FILL_PHOTON: u8 = 5;
pub const SHADER_TYPE_FILL_PHOTON_GRID: u8 = 6;
pub const COMMAND_TYPE_CLEAR_RENDER_BUFFER: u8 = 0;
pub const COMMAND_TYPE_DRAW_GEOMETRY: u8 = 1;
pub const COMMAND_TYPE_FLUSH: u8 = 2;

pub const GPU_TEXTURE_FLAG_RENDER_TARGET: u32 = 1 << 0;
pub const GPU_TEXTURE_FLAG_ANTIALIASED: u32 = 1 << 1;
pub const GPU_TEXTURE_FLAG_IMMUTABLE: u32 = 1 << 2;

pub const BLEND_FACTOR_ONE: u8 = 1;
pub const BLEND_FACTOR_ZERO: u8 = 0;
pub const BLEND_FACTOR_SRC_COLOR: u8 = 2;
pub const BLEND_FACTOR_INV_SRC_COLOR: u8 = 3;
pub const BLEND_FACTOR_SRC_ALPHA: u8 = 4;
pub const BLEND_FACTOR_INV_SRC_ALPHA: u8 = 5;
pub const BLEND_FACTOR_DEST_COLOR: u8 = 6;
pub const BLEND_FACTOR_INV_DEST_COLOR: u8 = 7;
pub const BLEND_FACTOR_DEST_ALPHA: u8 = 8;
pub const BLEND_FACTOR_INV_DEST_ALPHA: u8 = 9;
pub const BLEND_FACTOR_SRC_ALPHA_SATURATE: u8 = 10;
pub const BLEND_EQUATION_ADD: u8 = 0;
pub const BLEND_EQUATION_SUBTRACT: u8 = 1;
pub const BLEND_EQUATION_REV_SUBTRACT: u8 = 2;
pub const BLEND_EQUATION_MIN: u8 = 3;
pub const BLEND_EQUATION_MAX: u8 = 4;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct ULCommand {
    pub command_type: u8,
    pub gpu_state: ULGPUState,
    pub geometry_id: u32,
    pub indices_count: u32,
    pub indices_offset: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ULCommandList {
    pub size: u32,
    pub commands: *mut ULCommand,
}

pub type BeginSynchronizeCallback = unsafe extern "C" fn();
pub type EndSynchronizeCallback = unsafe extern "C" fn();
pub type NextIdCallback = unsafe extern "C" fn() -> u32;
pub type CreateTextureCallback = unsafe extern "C" fn(u32, ULBitmap, u32);
pub type UpdateTextureCallback = unsafe extern "C" fn(u32, ULBitmap, ULIntRect);
pub type DestroyIdCallback = unsafe extern "C" fn(u32);
pub type CreateRenderBufferCallback = unsafe extern "C" fn(u32, ULRenderBuffer);
pub type GeometryCallback = unsafe extern "C" fn(u32, ULVertexBuffer, ULIndexBuffer);
pub type UpdateCommandListCallback = unsafe extern "C" fn(ULCommandList);
pub type GetDeviceCapsCallback = unsafe extern "C" fn(*mut ULGPUDeviceCaps);

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct ULGPUDeviceCaps {
    pub compressed_formats: u32,
    pub supports_msaa: u32,
    pub max_texture_dimension: u32,
    pub max_msaa_samples: u32,
    pub max_geometry_size: u32,
    pub supports_partial_redraw: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct ULGPUDriver {
    pub begin_synchronize: Option<BeginSynchronizeCallback>,
    pub end_synchronize: Option<EndSynchronizeCallback>,
    pub next_texture_id: Option<NextIdCallback>,
    pub create_texture: Option<CreateTextureCallback>,
    pub update_texture: Option<UpdateTextureCallback>,
    pub destroy_texture: Option<DestroyIdCallback>,
    pub next_render_buffer_id: Option<NextIdCallback>,
    pub create_render_buffer: Option<CreateRenderBufferCallback>,
    pub destroy_render_buffer: Option<DestroyIdCallback>,
    pub next_geometry_id: Option<NextIdCallback>,
    pub create_geometry: Option<GeometryCallback>,
    pub update_geometry: Option<GeometryCallback>,
    pub destroy_geometry: Option<DestroyIdCallback>,
    pub update_command_list: Option<UpdateCommandListCallback>,
    pub get_device_caps: Option<GetDeviceCapsCallback>,
}

impl ULGPUDriver {
    fn complete(&self) -> bool {
        self.begin_synchronize.is_some()
            && self.end_synchronize.is_some()
            && self.next_texture_id.is_some()
            && self.create_texture.is_some()
            && self.update_texture.is_some()
            && self.destroy_texture.is_some()
            && self.next_render_buffer_id.is_some()
            && self.create_render_buffer.is_some()
            && self.destroy_render_buffer.is_some()
            && self.next_geometry_id.is_some()
            && self.create_geometry.is_some()
            && self.update_geometry.is_some()
            && self.destroy_geometry.is_some()
            && self.update_command_list.is_some()
    }
}

const _: () = {
    assert!(size_of::<ULRenderBuffer>() == 16);
    assert!(align_of::<ULRenderBuffer>() == 4);
    assert!(size_of::<ULVertex2f4ub2f>() == 20);
    assert!(size_of::<ULVertex2f4ub2f2f28f>() == 140);
    assert!(size_of::<ULVertex2f2ui>() == 16);
    assert!(align_of::<ULVertex2f2ui>() == 1);
    assert!(size_of::<ULGPUState>() == 828);
    assert!(align_of::<ULGPUState>() == 4);
    assert!(size_of::<ULCommand>() == 844);
    assert!(align_of::<ULCommand>() == 4);
    assert!(size_of::<ULGPUDeviceCaps>() == 24);
    assert!(size_of::<ULMatrix4x4>() == 64);
    assert!(offset_of!(ULCommand, gpu_state) == 4);
    assert!(offset_of!(ULCommand, geometry_id) == 832);
    assert!(offset_of!(ULGPUState, enable_texturing) == 72);
    assert!(offset_of!(ULGPUState, shader_type) == 77);
    assert!(offset_of!(ULGPUState, render_buffer_id) == 80);
    assert!(offset_of!(ULGPUState, texture_4_id) == 96);
    assert!(offset_of!(ULGPUState, uniform_integer) == 100);
    assert!(offset_of!(ULGPUState, uniform_scalar) == 132);
    assert!(offset_of!(ULGPUState, uniform_vector) == 164);
    assert!(offset_of!(ULGPUState, clip_size) == 292);
    assert!(offset_of!(ULGPUState, clip) == 296);
    assert!(offset_of!(ULGPUState, enable_scissor) == 808);
    assert!(offset_of!(ULGPUState, scissor_rect) == 812);
};

/// Multiply an Ultralight column-major transform by a pixel orthographic
/// projection. Y points down by default; `flip_y` reverses it for GL targets.
pub fn apply_projection(
    transform: ULMatrix4x4,
    viewport_width: f32,
    viewport_height: f32,
    flip_y: bool,
) -> ULMatrix4x4 {
    if !viewport_width.is_finite()
        || !viewport_height.is_finite()
        || viewport_width <= 0.0
        || viewport_height <= 0.0
    {
        return ULMatrix4x4::default();
    }
    let sx = 2.0 / viewport_width;
    let sy = if flip_y { 2.0 } else { -2.0 } / viewport_height;
    // Orthographic(0, width, height, 0, -1, 1), column-major.
    let projection = [
        sx,
        0.0,
        0.0,
        0.0,
        0.0,
        sy,
        0.0,
        0.0,
        0.0,
        0.0,
        -1.0,
        0.0,
        -1.0,
        if flip_y { -1.0 } else { 1.0 },
        0.0,
        1.0,
    ];
    let mut output = [0.0; 16];
    for column in 0..4 {
        for row in 0..4 {
            output[column * 4 + row] = (0..4)
                .map(|k| projection[k * 4 + row] * transform.data[column * 4 + k])
                .sum();
        }
    }
    ULMatrix4x4 { data: output }
}

/// # Safety
/// This is the C entry point for `ulApplyProjection`; all arguments are values.
#[unsafe(no_mangle)]
pub extern "C" fn ulApplyProjection(
    transform: ULMatrix4x4,
    viewport_width: f32,
    viewport_height: f32,
    flip_y: bool,
) -> ULMatrix4x4 {
    apply_projection(transform, viewport_width, viewport_height, flip_y)
}

struct DriverTexture {
    texture: GpuTexture,
    view: wgpu::TextureView,
    bind_group: wgpu::BindGroup,
}

fn validate_indices(vertex_count: u32, indices: &[u8]) -> Result<u32, String> {
    if vertex_count == 0 || indices.is_empty() || !indices.len().is_multiple_of(4) {
        return Err("invalid vertex/index buffer lengths".into());
    }
    if let Some(index) = indices.chunks_exact(4).find_map(|bytes| {
        let index = u32::from_ne_bytes(bytes.try_into().expect("four-byte index"));
        (index >= vertex_count).then_some(index)
    }) {
        return Err(format!(
            "geometry index {index} exceeds its {vertex_count}-vertex buffer"
        ));
    }
    Ok((indices.len() / 4) as u32)
}

struct DriverGeometry {
    vertex: wgpu::Buffer,
    index: wgpu::Buffer,
    index_count: u32,
    format: ULVertexBufferFormat,
}

struct Pipelines {
    fill: [wgpu::RenderPipeline; 2],
    fill_path: [wgpu::RenderPipeline; 2],
    texture_layout: wgpu::BindGroupLayout,
    transform_layout: wgpu::BindGroupLayout,
}

pub(crate) struct WgpuDriver {
    context: GpuContext,
    // FillPath does not sample a texture, but its pipeline still declares the
    // shared texture layout at group 0. Keep a private neutral binding for it.
    white_texture: DriverTexture,
    textures: HashMap<u32, Option<DriverTexture>>,
    render_buffers: HashMap<u32, u32>,
    geometry: HashMap<u32, DriverGeometry>,
    pipelines: Pipelines,
    next_texture: u32,
    next_render_buffer: u32,
    next_geometry: u32,
}

fn gpu_buffer(
    device: &wgpu::Device,
    label: &str,
    bytes: &[u8],
    usage: wgpu::BufferUsages,
) -> wgpu::Buffer {
    // Uniform buffer bindings are 16-byte aligned; copying a 64-byte matrix
    // into an exactly-sized allocation triggers a wgpu validation error.
    let size = (bytes.len().max(4) as u64 + 15) & !15;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size,
        usage,
        mapped_at_creation: true,
    });
    buffer.slice(..).get_mapped_range_mut()[..bytes.len()].copy_from_slice(bytes);
    buffer.unmap();
    buffer
}

impl WgpuDriver {
    pub(crate) fn new() -> Result<Self, String> {
        let context = GpuContext::new().map_err(|error| error.message().to_owned())?;
        let device = context.device();
        let texture_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Ultralight texture bind group layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let transform_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Ultralight transform bind group layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: wgpu::BufferSize::new(64),
                },
                count: None,
            }],
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("Ultralight bilinear sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let fill_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Ultralight fill shader"),
            source: wgpu::ShaderSource::Wgsl(
                r#"
struct Transform { mvp: mat4x4<f32> };
@group(1) @binding(0) var<uniform> transform: Transform;
@group(0) @binding(0) var image: texture_2d<f32>;
@group(0) @binding(1) var image_sampler: sampler;
struct Input {
  @location(0) pos: vec2<f32>,
  @location(1) color: vec4<f32>,
  @location(2) tex: vec2<f32>,
  @location(3) obj: vec2<f32>,
};
struct Output {
  @builtin(position) pos: vec4<f32>,
  @location(0) color: vec4<f32>,
  @location(1) tex: vec2<f32>,
};
@vertex fn vs(input: Input) -> Output {
  var out: Output;
  out.pos = transform.mvp * vec4<f32>(input.pos, 0.0, 1.0);
  out.color = input.color;
  out.tex = input.tex;
  return out;
}
@fragment fn fs(input: Output) -> @location(0) vec4<f32> {
  return input.color * textureSample(image, image_sampler, input.tex);
}
"#
                .into(),
            ),
        });
        let path_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Ultralight path shader"),
            source: wgpu::ShaderSource::Wgsl(
                r#"
struct Transform { mvp: mat4x4<f32> };
@group(1) @binding(0) var<uniform> transform: Transform;
struct Input {
  @location(0) pos: vec2<f32>,
  @location(1) obj: vec2<u32>,
};
struct Output {
  @builtin(position) pos: vec4<f32>,
};
@vertex fn vs(input: Input) -> Output {
  var out: Output;
  out.pos = transform.mvp * vec4<f32>(input.pos, 0.0, 1.0);
  return out;
}
@fragment fn fs(input: Output) -> @location(0) vec4<f32> { return vec4<f32>(1.0); }
"#
                .into(),
            ),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Ultralight textured pipeline layout"),
            bind_group_layouts: &[&texture_layout, &transform_layout],
            push_constant_ranges: &[],
        });
        let path_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Ultralight path pipeline layout"),
            // Group 0 is deliberately unused: a solid FillPath has no texture.
            bind_group_layouts: &[&texture_layout, &transform_layout],
            push_constant_ranges: &[],
        });
        let blend = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                operation: wgpu::BlendOperation::Add,
            },
        };
        let make_pipeline = |shader: &wgpu::ShaderModule,
                             stride: u64,
                             attributes: &[wgpu::VertexAttribute],
                             blend_state: Option<wgpu::BlendState>| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("Ultralight render pipeline"),
                layout: Some(if stride == 16 {
                    &path_pipeline_layout
                } else {
                    &pipeline_layout
                }),
                vertex: wgpu::VertexState {
                    module: shader,
                    entry_point: Some("vs"),
                    compilation_options: Default::default(),
                    buffers: &[wgpu::VertexBufferLayout {
                        array_stride: stride,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes,
                    }],
                },
                fragment: Some(wgpu::FragmentState {
                    module: shader,
                    entry_point: Some("fs"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: wgpu::TextureFormat::Bgra8UnormSrgb,
                        blend: blend_state,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    cull_mode: None,
                    ..Default::default()
                },
                depth_stencil: None,
                multisample: Default::default(),
                multiview: None,
                cache: None,
            })
        };
        let quad_attributes = [
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x2,
                offset: 0,
                shader_location: 0,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Unorm8x4,
                offset: 8,
                shader_location: 1,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x2,
                offset: 12,
                shader_location: 2,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x2,
                offset: 20,
                shader_location: 3,
            },
        ];
        let path_attributes = [
            quad_attributes[0],
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Uint32x2,
                offset: 8,
                shader_location: 1,
            },
        ];
        let fill = [
            make_pipeline(&fill_shader, 140, &quad_attributes, None),
            make_pipeline(&fill_shader, 140, &quad_attributes, Some(blend)),
        ];
        let fill_path = [
            make_pipeline(&path_shader, 16, &path_attributes, None),
            make_pipeline(&path_shader, 16, &path_attributes, Some(blend)),
        ];
        // Keep the sampler alive through its bind groups. Bind groups retain the
        // sampler internally in wgpu, so dropping this local handle is valid.
        drop(sampler);
        let white_texture = Self::make_texture_with(&context, &texture_layout, 1, 1)
            .map_err(|error| format!("creating neutral GPU texture: {error}"))?;
        Ok(Self {
            context,
            white_texture,
            textures: HashMap::new(),
            render_buffers: HashMap::new(),
            geometry: HashMap::new(),
            pipelines: Pipelines {
                fill,
                fill_path,
                texture_layout,
                transform_layout,
            },
            next_texture: 1,
            next_render_buffer: 1,
            next_geometry: 1,
        })
    }

    fn next_id(counter: &mut u32) -> u32 {
        let id = (*counter).max(1);
        *counter = id.checked_add(1).unwrap_or(1);
        id
    }

    fn make_texture(&mut self, width: u32, height: u32) -> Result<DriverTexture, String> {
        Self::make_texture_with(&self.context, &self.pipelines.texture_layout, width, height)
    }

    fn make_texture_with(
        context: &GpuContext,
        texture_layout: &wgpu::BindGroupLayout,
        width: u32,
        height: u32,
    ) -> Result<DriverTexture, String> {
        let texture = context
            .create_texture(width, height)
            .map_err(|error| error.message().to_owned())?;
        let view = texture
            .wgpu_texture()
            .create_view(&wgpu::TextureViewDescriptor::default());
        let sampler = context.device().create_sampler(&wgpu::SamplerDescriptor {
            label: Some("Ultralight texture sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let bind_group = context
            .device()
            .create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("Ultralight texture bind group"),
                layout: texture_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&sampler),
                    },
                ],
            });
        Ok(DriverTexture {
            texture,
            view,
            bind_group,
        })
    }

    fn create_texture(&mut self, id: u32, bitmap: ULBitmap) -> Result<(), String> {
        if id == 0 {
            return Err("texture ID 0 is reserved".into());
        }
        // SAFETY: Ultralight keeps the bitmap alive for this synchronous callback.
        let empty = unsafe { crate::bitmap::ulBitmapIsEmpty(bitmap) };
        let value = if empty {
            None
        } else {
            // SAFETY: Same bitmap lifetime contract as above.
            let (width, height, format, row_bytes, size, pixels) = unsafe {
                (
                    crate::bitmap::ulBitmapGetWidth(bitmap),
                    crate::bitmap::ulBitmapGetHeight(bitmap),
                    crate::bitmap::ulBitmapGetFormat(bitmap),
                    crate::bitmap::ulBitmapGetRowBytes(bitmap),
                    crate::bitmap::ulBitmapGetSize(bitmap),
                    crate::bitmap::ulBitmapRawPixels(bitmap),
                )
            };
            if format != crate::types::ULBitmapFormat::Bgra8UnormSrgb {
                return Err(format!("unsupported GPUDriver bitmap format {format:?}"));
            }
            if pixels.is_null() {
                return Err("non-empty GPUDriver bitmap has null pixels".into());
            }
            let texture = self.make_texture(width, height)?;
            // SAFETY: Bitmap guarantees `size` readable bytes for this call.
            let pixels = unsafe { std::slice::from_raw_parts(pixels.cast::<u8>(), size) };
            texture
                .texture
                .upload_with_stride(pixels, row_bytes as usize)
                .map_err(|error| error.message().to_owned())?;
            Some(texture)
        };
        self.textures.insert(id, value);
        Ok(())
    }

    fn update_texture(&mut self, id: u32, bitmap: ULBitmap) -> Result<(), String> {
        // SAFETY: Ultralight bitmap callback lifetime.
        let (width, height, format, row_bytes, size, pixels) = unsafe {
            (
                crate::bitmap::ulBitmapGetWidth(bitmap),
                crate::bitmap::ulBitmapGetHeight(bitmap),
                crate::bitmap::ulBitmapGetFormat(bitmap),
                crate::bitmap::ulBitmapGetRowBytes(bitmap),
                crate::bitmap::ulBitmapGetSize(bitmap),
                crate::bitmap::ulBitmapRawPixels(bitmap),
            )
        };
        if format != crate::types::ULBitmapFormat::Bgra8UnormSrgb || pixels.is_null() {
            return Err("texture updates require non-null BGRA8 bitmap pixels".into());
        }
        let needs_recreate =
            self.textures
                .get(&id)
                .and_then(Option::as_ref)
                .is_none_or(|texture| {
                    texture.texture.width() != width || texture.texture.height() != height
                });
        if needs_recreate {
            return self.create_texture(id, bitmap);
        }
        let texture = self
            .textures
            .get(&id)
            .and_then(Option::as_ref)
            .ok_or_else(|| format!("unknown texture ID {id}"))?;
        // SAFETY: Bitmap guarantees `size` readable bytes for this call.
        let pixels = unsafe { std::slice::from_raw_parts(pixels.cast::<u8>(), size) };
        texture
            .texture
            .upload_with_stride(pixels, row_bytes as usize)
            .map_err(|error| error.message().to_owned())
    }

    fn create_render_buffer(&mut self, id: u32, buffer: ULRenderBuffer) -> Result<(), String> {
        if id == 0 || buffer.texture_id == 0 || buffer.width == 0 || buffer.height == 0 {
            return Err("invalid GPUDriver render-buffer description".into());
        }
        let recreate = self
            .textures
            .get(&buffer.texture_id)
            .and_then(Option::as_ref)
            .is_none_or(|texture| {
                texture.texture.width() != buffer.width || texture.texture.height() != buffer.height
            });
        if recreate {
            let texture = self.make_texture(buffer.width, buffer.height)?;
            self.textures.insert(buffer.texture_id, Some(texture));
        }
        self.render_buffers.insert(id, buffer.texture_id);
        Ok(())
    }

    fn geometry(
        &mut self,
        id: u32,
        vertices: ULVertexBuffer,
        indices: ULIndexBuffer,
    ) -> Result<(), String> {
        if id == 0 || vertices.data.is_null() || indices.data.is_null() {
            return Err("invalid GPUDriver geometry".into());
        }
        let stride = match vertices.format {
            VERTEX_BUFFER_FORMAT_2F_4UB_2F => 20,
            VERTEX_BUFFER_FORMAT_2F_4UB_2F_2F_28F => 140,
            VERTEX_BUFFER_FORMAT_2F_2UI => 16,
            other => return Err(format!("unknown vertex format {other}")),
        };
        if vertices.size == 0
            || indices.size == 0
            || !(vertices.size as usize).is_multiple_of(stride)
            || !(indices.size as usize).is_multiple_of(size_of::<ULIndexType>())
        {
            return Err("vertex/index byte counts do not match their formats".into());
        }
        let vertex_format = vertices.format;
        // SAFETY: The driver callback promises these buffers for its duration;
        // both are copied into owned GPU buffers before returning.
        let vertices = unsafe { std::slice::from_raw_parts(vertices.data, vertices.size as usize) };
        // SAFETY: Same callback lifetime and deep-copy contract.
        let indices = unsafe { std::slice::from_raw_parts(indices.data, indices.size as usize) };
        let index_count = validate_indices((vertices.len() / stride) as u32, indices)?;
        let vertex = gpu_buffer(
            self.context.device(),
            "Ultralight vertex buffer",
            vertices,
            wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        );
        let index = gpu_buffer(
            self.context.device(),
            "Ultralight index buffer",
            indices,
            wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
        );
        self.geometry.insert(
            id,
            DriverGeometry {
                vertex,
                index,
                index_count,
                format: vertex_format,
            },
        );
        Ok(())
    }

    fn execute(&mut self, commands: &[ULCommand]) -> Result<(), String> {
        let mut encoder =
            self.context
                .device()
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("Ultralight GPUDriver command encoder"),
                });
        for command in commands {
            let state = command.gpu_state;
            if command.command_type == COMMAND_TYPE_FLUSH {
                continue;
            }
            let render_buffer_id = state.render_buffer_id;
            let texture_id = *self
                .render_buffers
                .get(&render_buffer_id)
                .ok_or_else(|| format!("unknown render buffer {}", render_buffer_id))?;
            let target = self
                .textures
                .get(&texture_id)
                .and_then(Option::as_ref)
                .ok_or_else(|| format!("render-buffer texture {texture_id} is not initialized"))?;
            let load = if command.command_type == COMMAND_TYPE_CLEAR_RENDER_BUFFER {
                wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT)
            } else {
                wgpu::LoadOp::Load
            };
            if command.command_type == COMMAND_TYPE_FLUSH {
                // wgpu orders resource hazards within a submitted command buffer.
                continue;
            }
            if command.command_type == COMMAND_TYPE_CLEAR_RENDER_BUFFER {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("Ultralight clear render buffer"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &target.view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load,
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    ..Default::default()
                });
                pass.set_viewport(
                    0.0,
                    0.0,
                    target.texture.width() as f32,
                    target.texture.height() as f32,
                    0.0,
                    1.0,
                );
                continue;
            }
            if command.command_type != COMMAND_TYPE_DRAW_GEOMETRY {
                return Err(format!(
                    "unknown GPUDriver command {}",
                    command.command_type
                ));
            }
            let geometry_id = command.geometry_id;
            let geometry = self
                .geometry
                .get(&geometry_id)
                .ok_or_else(|| format!("unknown geometry {}", geometry_id))?;
            let expected_format = match state.shader_type {
                SHADER_TYPE_FILL => VERTEX_BUFFER_FORMAT_2F_4UB_2F_2F_28F,
                SHADER_TYPE_FILL_PATH => VERTEX_BUFFER_FORMAT_2F_2UI,
                other => return Err(format!("unsupported GPUDriver shader type {other}")),
            };
            // FillPath is a solid-color shader and does not sample a texture.
            // Only resolve texture 1 for shaders that actually consume it.
            let source = if state.shader_type == SHADER_TYPE_FILL {
                let source_texture_id = state.texture_1_id;
                let source = self
                    .textures
                    .get(&source_texture_id)
                    .and_then(Option::as_ref)
                    .ok_or_else(|| format!("unknown source texture {source_texture_id}"))?;
                if source_texture_id == texture_id {
                    return Err("a GPUDriver draw cannot sample its own render target".into());
                }
                Some(source)
            } else {
                None
            };
            let mvp = apply_projection(
                state.transform,
                state.viewport_width as f32,
                state.viewport_height as f32,
                false,
            );
            // SAFETY: A contiguous [f32; 16] has exactly 64 readable bytes.
            let transform_bytes = unsafe {
                std::slice::from_raw_parts(mvp.data.as_ptr().cast::<u8>(), size_of_val(&mvp.data))
            };
            let transform = gpu_buffer(
                self.context.device(),
                "Ultralight draw transform",
                transform_bytes,
                wgpu::BufferUsages::UNIFORM,
            );
            let transform_group =
                self.context
                    .device()
                    .create_bind_group(&wgpu::BindGroupDescriptor {
                        label: Some("Ultralight draw transform bind group"),
                        layout: &self.pipelines.transform_layout,
                        entries: &[wgpu::BindGroupEntry {
                            binding: 0,
                            resource: transform.as_entire_binding(),
                        }],
                    });
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Ultralight draw geometry"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target.view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_viewport(
                0.0,
                0.0,
                state.viewport_width as f32,
                state.viewport_height as f32,
                0.0,
                1.0,
            );
            if state.enable_scissor {
                let left = state
                    .scissor_rect
                    .left
                    .clamp(0, target.texture.width() as i32) as u32;
                let top = state
                    .scissor_rect
                    .top
                    .clamp(0, target.texture.height() as i32) as u32;
                let right = state
                    .scissor_rect
                    .right
                    .clamp(0, target.texture.width() as i32) as u32;
                let bottom = state
                    .scissor_rect
                    .bottom
                    .clamp(0, target.texture.height() as i32) as u32;
                if right <= left || bottom <= top {
                    continue;
                }
                pass.set_scissor_rect(left, top, right - left, bottom - top);
            }
            if geometry.format != expected_format {
                return Err(format!(
                    "geometry {geometry_id} format {} is incompatible with shader {}",
                    geometry.format, state.shader_type
                ));
            }
            let pipeline_index = usize::from(state.enable_blend);
            let pipeline = match state.shader_type {
                SHADER_TYPE_FILL => &self.pipelines.fill[pipeline_index],
                SHADER_TYPE_FILL_PATH => &self.pipelines.fill_path[pipeline_index],
                other => return Err(format!("unknown shader type {other}")),
            };
            pass.set_pipeline(pipeline);
            let texture_binding = source.map_or(&self.white_texture, |source| source);
            pass.set_bind_group(0, &texture_binding.bind_group, &[]);
            pass.set_bind_group(1, &transform_group, &[]);
            pass.set_vertex_buffer(0, geometry.vertex.slice(..));
            pass.set_index_buffer(geometry.index.slice(..), wgpu::IndexFormat::Uint32);
            let offset = command.indices_offset;
            let end = offset
                .checked_add(command.indices_count)
                .ok_or_else(|| "draw index range overflows".to_owned())?;
            if end > geometry.index_count {
                return Err(format!(
                    "draw index range {offset}..{end} exceeds {}",
                    geometry.index_count
                ));
            }
            pass.draw_indexed(offset..end, 0, 0..1);
        }
        self.context.queue().submit([encoder.finish()]);
        Ok(())
    }

    #[cfg(test)]
    fn read_texture(&self, id: u32) -> Result<Vec<u8>, String> {
        self.textures
            .get(&id)
            .and_then(Option::as_ref)
            .ok_or_else(|| format!("unknown texture ID {id}"))?
            .texture
            .readback()
            .map_err(|error| error.message().to_owned())
    }
}

#[derive(Clone, Copy, Default)]
struct ViewGpu {
    source_texture: u32,
    target_texture: u32,
    render_buffer: u32,
    geometry: u32,
    width: u32,
    height: u32,
}

struct ActiveDriver {
    callbacks: ULGPUDriver,
    native: Option<WgpuDriver>,
    views: HashMap<usize, ViewGpu>,
    pending_destroys: Vec<usize>,
    failure: Option<String>,
    synchronizing: bool,
}

impl ActiveDriver {
    fn empty() -> Self {
        Self {
            callbacks: ULGPUDriver {
                begin_synchronize: None,
                end_synchronize: None,
                next_texture_id: None,
                create_texture: None,
                update_texture: None,
                destroy_texture: None,
                next_render_buffer_id: None,
                create_render_buffer: None,
                destroy_render_buffer: None,
                next_geometry_id: None,
                create_geometry: None,
                update_geometry: None,
                destroy_geometry: None,
                update_command_list: None,
                get_device_caps: None,
            },
            native: None,
            views: HashMap::new(),
            pending_destroys: Vec::new(),
            failure: None,
            synchronizing: false,
        }
    }

    fn available(&self) -> bool {
        self.native.is_some() || self.callbacks.complete()
    }

    fn next(&mut self, kind: IdKind) -> Result<u32, String> {
        let native = self.native.as_mut();
        let external = match kind {
            IdKind::Texture => self.callbacks.next_texture_id,
            IdKind::RenderBuffer | IdKind::Geometry => {
                if matches!(kind, IdKind::RenderBuffer) {
                    self.callbacks.next_render_buffer_id
                } else {
                    self.callbacks.next_geometry_id
                }
            }
        };
        let id = if let Some(native) = native {
            WgpuDriver::next_id(match kind {
                IdKind::Texture => &mut native.next_texture,
                IdKind::RenderBuffer => &mut native.next_render_buffer,
                IdKind::Geometry => &mut native.next_geometry,
            })
        } else if let Some(callback) = external {
            let _external = ExternalCallback::enter();
            // SAFETY: Registration requires the official no-argument C callback.
            unsafe { callback() }
        } else {
            return Err("GPUDriver has no ID allocation callback".into());
        };
        if id == 0 {
            Err("GPUDriver returned reserved ID 0".into())
        } else {
            Ok(id)
        }
    }

    fn fail(&mut self, result: Result<(), String>) {
        if let Err(error) = result {
            if self.failure.is_none() {
                self.failure = Some(error);
            }
        }
    }

    fn create_texture(&mut self, id: u32, bitmap: ULBitmap, flags: u32) {
        let result = if let Some(native) = self.native.as_mut() {
            native.create_texture(id, bitmap)
        } else if let Some(callback) = self.callbacks.create_texture {
            let _external = ExternalCallback::enter();
            // SAFETY: The callback and bitmap follow the official synchronous contract.
            unsafe { callback(id, bitmap, flags) };
            Ok(())
        } else {
            Err("no GPUDriver create_texture callback".into())
        };
        self.fail(result);
    }

    fn update_texture(&mut self, id: u32, bitmap: ULBitmap) {
        let result = if let Some(native) = self.native.as_mut() {
            native.update_texture(id, bitmap)
        } else if let Some(callback) = self.callbacks.update_texture {
            let _external = ExternalCallback::enter();
            // SAFETY: The callback and bitmap follow the official synchronous contract.
            unsafe {
                callback(
                    id,
                    bitmap,
                    // SAFETY: The bitmap is live for this entire call.
                    crate::bitmap::ulBitmapGetBounds(bitmap),
                )
            };
            Ok(())
        } else {
            Err("no GPUDriver update_texture callback".into())
        };
        self.fail(result);
    }

    fn create_render_buffer(&mut self, id: u32, buffer: ULRenderBuffer) {
        let result = if let Some(native) = self.native.as_mut() {
            native.create_render_buffer(id, buffer)
        } else if let Some(callback) = self.callbacks.create_render_buffer {
            let _external = ExternalCallback::enter();
            // SAFETY: The registered callback receives the description by value.
            unsafe { callback(id, buffer) };
            Ok(())
        } else {
            Err("no GPUDriver create_render_buffer callback".into())
        };
        self.fail(result);
    }

    fn geometry(
        &mut self,
        id: u32,
        vertices: ULVertexBuffer,
        indices: ULIndexBuffer,
        update: bool,
    ) {
        let result = if let Some(native) = self.native.as_mut() {
            native.geometry(id, vertices, indices)
        } else {
            let callback = if update {
                self.callbacks.update_geometry
            } else {
                self.callbacks.create_geometry
            };
            if let Some(callback) = callback {
                let _external = ExternalCallback::enter();
                // SAFETY: Buffers remain live for this synchronous callback.
                unsafe { callback(id, vertices, indices) };
                Ok(())
            } else {
                Err("no GPUDriver geometry callback".into())
            }
        };
        self.fail(result);
    }

    fn commands(&mut self, commands: &mut [ULCommand]) {
        let result = if let Some(native) = self.native.as_mut() {
            native.execute(commands)
        } else if let Some(callback) = self.callbacks.update_command_list {
            let _external = ExternalCallback::enter();
            let list = ULCommandList {
                size: commands.len() as u32,
                commands: commands.as_mut_ptr(),
            };
            // SAFETY: The command list is live and copied/used synchronously.
            unsafe { callback(list) };
            Ok(())
        } else {
            Err("no GPUDriver update_command_list callback".into())
        };
        self.fail(result);
    }

    fn destroy_view(&mut self, key: usize) {
        let Some(view) = self.views.remove(&key) else {
            return;
        };
        if self.native.is_some() {
            if let Some(native) = self.native.as_mut() {
                native.textures.remove(&view.source_texture);
                native.textures.remove(&view.target_texture);
                native.render_buffers.remove(&view.render_buffer);
                native.geometry.remove(&view.geometry);
            }
            return;
        }
        for (callback, id) in [
            (self.callbacks.destroy_geometry, view.geometry),
            (self.callbacks.destroy_render_buffer, view.render_buffer),
            (self.callbacks.destroy_texture, view.source_texture),
            (self.callbacks.destroy_texture, view.target_texture),
        ] {
            // ID 0 is reserved and denotes a resource not yet allocated.
            if id != 0 {
                if let Some(callback) = callback {
                    let _external = ExternalCallback::enter();
                    // SAFETY: IDs were obtained from this registered driver.
                    unsafe { callback(id) };
                }
            }
        }
    }
}

#[derive(Clone, Copy)]
enum IdKind {
    Texture,
    RenderBuffer,
    Geometry,
}

// Callback re-entry observes the active driver for its entire synchronous call.
static DRIVER: LazyLock<Mutex<ActiveDriver>> = LazyLock::new(|| Mutex::new(ActiveDriver::empty()));
static DRIVER_GENERATION: AtomicU64 = AtomicU64::new(0);
static LEGACY_DISABLE_PENDING: AtomicBool = AtomicBool::new(false);
static DEFERRED_DESTROY: LazyLock<Mutex<Vec<(usize, u64)>>> =
    LazyLock::new(|| Mutex::new(Vec::new()));

fn synchronize(driver: &ActiveDriver, begin: bool) {
    let callback = if begin {
        driver.callbacks.begin_synchronize
    } else {
        driver.callbacks.end_synchronize
    };
    if let Some(callback) = callback {
        let _external = ExternalCallback::enter();
        // SAFETY: The active callback table remains installed throughout this call.
        unsafe { callback() };
    }
}

fn finish_synchronize(driver: &mut ActiveDriver) {
    // Resource destruction belongs inside the synchronization interval, even
    // when one destroy callback synchronously requests another View's removal.
    drain_deferred(driver);
    synchronize(driver, false);
    driver.synchronizing = false;
    // The caller still owns DRIVER. A re-entrant disable is retried by the
    // next public operation after this guard has been released.
}

fn defer_destroy(driver: &mut ActiveDriver, key: usize) {
    if !driver.pending_destroys.contains(&key) {
        driver.pending_destroys.push(key);
    }
}

fn view_destroy_requested(driver: &ActiveDriver, key: usize) -> bool {
    let generation = DRIVER_GENERATION.load(Ordering::Acquire);
    driver.pending_destroys.contains(&key)
        || DEFERRED_DESTROY
            .lock()
            .is_ok_and(|pending| pending.contains(&(key, generation)))
}

fn replace_driver(driver: &mut ActiveDriver, replacement: ActiveDriver) {
    driver.synchronizing = true;
    synchronize(driver, true);
    drain_deferred(driver);
    let keys: Vec<usize> = driver.views.keys().copied().collect();
    for key in keys {
        driver.destroy_view(key);
    }
    // Retire all resources and nested removal requests inside this interval.
    finish_synchronize(driver);
    DRIVER_GENERATION.fetch_add(1, Ordering::AcqRel);
    if let Ok(mut pending) = DEFERRED_DESTROY.lock() {
        pending.clear();
    }
    LEGACY_DISABLE_PENDING.store(false, Ordering::Release);
    let mut replacement = replacement;
    std::mem::swap(driver, &mut replacement);
}

fn drain_deferred(driver: &mut ActiveDriver) {
    loop {
        if let Ok(mut external) = DEFERRED_DESTROY.lock() {
            let generation = DRIVER_GENERATION.load(Ordering::Acquire);
            for (key, request_generation) in external.drain(..) {
                if request_generation == generation {
                    defer_destroy(driver, key);
                }
            }
        }
        let pending = std::mem::take(&mut driver.pending_destroys);
        if pending.is_empty() {
            break;
        }
        for key in pending {
            driver.destroy_view(key);
        }
    }
}

/// Register official callbacks. Passing a zeroed structure clears registration.
/// Install before creating renderers; replacing while rendering is not supported.
#[unsafe(no_mangle)]
pub extern "C" fn ulPlatformSetGPUDriver(gpu_driver: ULGPUDriver) {
    if in_external_callback() {
        // A callback may request replacement, but the current driver must stay
        // alive until its synchronous resources and listeners are complete.
        // Applying it on return would invalidate this operation's borrow, so
        // retain the current registration for this frame.
        return;
    }
    let mut driver = match DRIVER.lock() {
        Ok(driver) => driver,
        // Registration is a non-reentrant platform configuration operation.
        // Preserve the existing driver rather than silently ignoring a request.
        Err(_) => return,
    };
    let complete = gpu_driver.complete();
    replace_driver(
        &mut driver,
        ActiveDriver {
            callbacks: gpu_driver,
            native: None,
            failure: if complete {
                None
            } else {
                Some("incomplete external ULGPUDriver".into())
            },
            ..ActiveDriver::empty()
        },
    );
    drop(driver);
    // A later external registration must not leave the native backend selected.
    crate::gpu_native::legacy_changed();
}

/// Check the legacy registry without recursively querying native availability.
pub(crate) fn legacy_available() -> bool {
    // A busy mutex means an active synchronous callback, not a CPU-only View.
    DRIVER.try_lock().map_or(true, |driver| driver.available())
}

/// True when either a complete external driver or the built-in wgpu driver is active.
pub fn accelerated_available() -> bool {
    // A callback may query this while the driver's non-reentrant mutex is held.
    // The active driver remains installed for the entire synchronous render.
    DRIVER.try_lock().map_or(true, |driver| {
        driver.available() || crate::gpu_native::accelerated_available()
    })
}

fn create_bitmap(
    width: u32,
    height: u32,
    pixels: *const c_void,
    size: usize,
    row_bytes: u32,
) -> ULBitmap {
    // SAFETY: The caller's pixel contract is forwarded and the function copies them.
    unsafe {
        crate::bitmap::ulCreateBitmapFromPixels(
            width,
            height,
            crate::types::ULBitmapFormat::Bgra8UnormSrgb,
            row_bytes,
            pixels,
            size,
            true,
        )
    }
}

fn quad(width: u32, height: u32) -> ([ULVertex2f4ub2f2f28f; 4], [u32; 6]) {
    let w = width as f32;
    let h = height as f32;
    let vertex = |pos, tex| ULVertex2f4ub2f2f28f {
        pos,
        color: [255; 4],
        tex,
        obj: [0.0; 2],
        // kFillType_Image. The following components are image dimensions.
        data0: [1.0, w, h, 0.0],
        data1: [0.0; 4],
        data2: [0.0; 4],
        data3: [0.0; 4],
        data4: [0.0; 4],
        data5: [0.0; 4],
        data6: [0.0; 4],
    };
    (
        [
            vertex([0.0, 0.0], [0.0, 0.0]),
            vertex([w, 0.0], [1.0, 0.0]),
            vertex([w, h], [1.0, 1.0]),
            vertex([0.0, h], [0.0, 1.0]),
        ],
        [0, 1, 2, 0, 2, 3],
    )
}

fn view_state(view: ViewGpu) -> ULGPUState {
    ULGPUState {
        viewport_width: view.width,
        viewport_height: view.height,
        transform: ULMatrix4x4 {
            data: [
                1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
            ],
        },
        enable_texturing: true,
        enable_blend: true,
        blend_src_factor: BLEND_FACTOR_ONE,
        blend_dst_factor: BLEND_FACTOR_INV_SRC_ALPHA,
        blend_equation: BLEND_EQUATION_ADD,
        shader_type: SHADER_TYPE_FILL,
        render_buffer_id: view.render_buffer,
        texture_1_id: view.source_texture,
        texture_2_id: 0,
        texture_3_id: 0,
        ..Default::default()
    }
}

/// Render CPU-rasterized BGRA pixels into a distinct hardware target and emit
/// official GPUDriver creation/update/command callbacks. The caller integrates
/// this from `View::paint` after `surface.replace_pixels` for accelerated Views.
pub fn render_cpu_view(
    view_key: ULView,
    width: u32,
    height: u32,
    pixels: &[u8],
    row_bytes: usize,
) -> Result<ULRenderTarget, String> {
    if view_key.is_null() || pixels.is_empty() || width == 0 || height == 0 {
        return Err("render_cpu_view received a null handle/pixels or empty size".into());
    }
    let row_bytes =
        u32::try_from(row_bytes).map_err(|_| "view row stride exceeds u32".to_owned())?;
    let packed_row = (width as usize)
        .checked_mul(4)
        .ok_or_else(|| "view row size overflows".to_owned())?;
    let required = (row_bytes as usize)
        .checked_mul(height as usize - 1)
        .and_then(|prefix| prefix.checked_add(packed_row))
        .ok_or_else(|| "view pixel buffer size overflows".to_owned())?;
    if (row_bytes as usize) < packed_row || pixels.len() < required {
        return Err("View pixel buffer is smaller than its dimensions/stride require".into());
    }
    // Copy before the first callback: a host may resize or destroy the source
    // View from BeginSynchronize, invalidating its original pixel allocation.
    let pixels = pixels[..required].to_vec();
    let pixels = pixels.as_ptr().cast();
    let size = required;
    let key = view_key as usize;
    // External C callbacks may re-enter the View/GPU API. A blocking mutex
    // would deadlock in that case, so concurrent or recursive renders fail
    // promptly; the existing frame and callback registration remain valid.
    let mut driver = DRIVER
        .try_lock()
        .map_err(|_| "GPUDriver is busy or its lock was poisoned".to_owned())?;
    if !driver.available() || LEGACY_DISABLE_PENDING.load(Ordering::Acquire) {
        return Err("no complete GPUDriver is registered".into());
    }
    driver.failure = None;
    driver.synchronizing = true;
    synchronize(&driver, true);
    if view_destroy_requested(&driver, key) {
        drain_deferred(&mut driver);
        finish_synchronize(&mut driver);
        return Err("View was destroyed by a GPUDriver callback".into());
    }
    let old = driver.views.get(&key).copied();
    let create = old.is_none_or(|view| view.width != width || view.height != height);
    // Reserve all IDs before creating resources. Identifiers alone do not need
    // destruction; only IDs whose create callback was entered are registered.
    let mut allocated = ViewGpu {
        width,
        height,
        ..ViewGpu::default()
    };
    let view_result: Result<ViewGpu, String> = (|| {
        if let Some(view) = old.filter(|view| view.width == width && view.height == height) {
            Ok(view)
        } else {
            if old.is_some() {
                driver.destroy_view(key);
            }
            allocated.source_texture = driver.next(IdKind::Texture)?;
            if view_destroy_requested(&driver, key) {
                return Err("View was destroyed by a GPUDriver callback".into());
            }
            allocated.target_texture = driver.next(IdKind::Texture)?;
            if view_destroy_requested(&driver, key) {
                return Err("View was destroyed by a GPUDriver callback".into());
            }
            allocated.render_buffer = driver.next(IdKind::RenderBuffer)?;
            if view_destroy_requested(&driver, key) {
                return Err("View was destroyed by a GPUDriver callback".into());
            }
            allocated.geometry = driver.next(IdKind::Geometry)?;
            if view_destroy_requested(&driver, key) {
                return Err("View was destroyed by a GPUDriver callback".into());
            }
            Ok(allocated)
        }
    })();
    let view = match view_result {
        Ok(view) => view,
        Err(error) => {
            // next_*_id only reserves an identifier. None of these resources
            // has reached a create callback, so none may be destroyed here.
            drain_deferred(&mut driver);
            finish_synchronize(&mut driver);
            return Err(error);
        }
    };
    let bitmap = create_bitmap(width, height, pixels, size, row_bytes);
    if bitmap.is_null() {
        // No resource has reached a create callback at this point.
        drain_deferred(&mut driver);
        finish_synchronize(&mut driver);
        return Err("could not copy View pixels into a GPUDriver bitmap".into());
    }
    let mut destroy_requested = false;
    if create {
        // Register a record before callbacks, but expose each resource ID only
        // immediately before its create callback. A callback-driven teardown
        // must not destroy IDs that were merely reserved or never created.
        driver.views.insert(
            key,
            ViewGpu {
                width,
                height,
                ..ViewGpu::default()
            },
        );
        // The View source is refreshed on every frame; only the render target
        // is persistent. Immutable textures must never reach update_texture.
        if let Some(current) = driver.views.get_mut(&key) {
            current.source_texture = view.source_texture;
        }
        driver.create_texture(view.source_texture, bitmap, 0);
        destroy_requested |= view_destroy_requested(&driver, key);
        if !destroy_requested {
            // Ultralight identifies render-target textures by an empty bitmap.
            // Dimensions are supplied by the following ULRenderBuffer description.
            let target_bitmap = crate::bitmap::ulCreateEmptyBitmap();
            if let Some(current) = driver.views.get_mut(&key) {
                current.target_texture = view.target_texture;
            }
            driver.create_texture(
                view.target_texture,
                target_bitmap,
                GPU_TEXTURE_FLAG_RENDER_TARGET,
            );
            // SAFETY: The driver copies the description during its synchronous call.
            unsafe { crate::bitmap::ulDestroyBitmap(target_bitmap) };
            destroy_requested |= view_destroy_requested(&driver, key);
        }
        if !destroy_requested {
            if let Some(current) = driver.views.get_mut(&key) {
                current.render_buffer = view.render_buffer;
            }
            driver.create_render_buffer(
                view.render_buffer,
                ULRenderBuffer {
                    texture_id: view.target_texture,
                    width,
                    height,
                    has_stencil_buffer: false,
                    has_depth_buffer: false,
                },
            );
            destroy_requested |= view_destroy_requested(&driver, key);
        }
    } else {
        driver.update_texture(view.source_texture, bitmap);
        destroy_requested |= view_destroy_requested(&driver, key);
    }
    // SAFETY: The driver made its required copy/upload during the callback.
    unsafe { crate::bitmap::ulDestroyBitmap(bitmap) };
    destroy_requested |= view_destroy_requested(&driver, key);
    if !destroy_requested {
        let (vertices, indices) = quad(width, height);
        let vertex_buffer = ULVertexBuffer {
            format: VERTEX_BUFFER_FORMAT_2F_4UB_2F_2F_28F,
            size: size_of_val(&vertices) as u32,
            data: vertices.as_ptr().cast_mut().cast::<u8>(),
        };
        let index_buffer = ULIndexBuffer {
            size: size_of_val(&indices) as u32,
            data: indices.as_ptr().cast_mut().cast::<u8>(),
        };
        if create {
            if let Some(current) = driver.views.get_mut(&key) {
                current.geometry = view.geometry;
            }
        }
        driver.geometry(view.geometry, vertex_buffer, index_buffer, !create);
        destroy_requested |= view_destroy_requested(&driver, key);
        if !destroy_requested {
            let state = view_state(view);
            let mut commands = [
                ULCommand {
                    command_type: COMMAND_TYPE_CLEAR_RENDER_BUFFER,
                    gpu_state: state,
                    ..Default::default()
                },
                ULCommand {
                    command_type: COMMAND_TYPE_DRAW_GEOMETRY,
                    gpu_state: state,
                    geometry_id: view.geometry,
                    indices_count: 6,
                    indices_offset: 0,
                },
            ];
            driver.commands(&mut commands);
            destroy_requested |= view_destroy_requested(&driver, key);
        }
    }
    // A create callback may resize or destroy this View. Its deferred request
    // owns removal now; reinserting `view` would leak stale resource IDs.
    let failed = driver.failure.take();
    if failed.is_some() {
        driver.destroy_view(key);
    }
    // A host callback may synchronously destroy this View. Drain the deferred
    // request before returning, and never reinsert that stale resource record.
    drain_deferred(&mut driver);
    let destroyed = destroy_requested || !driver.views.contains_key(&key);
    finish_synchronize(&mut driver);
    // Do not emit resource callbacks after EndSynchronize. If that callback
    // requests destruction, the next synchronized operation drains it.
    let destroyed = destroyed
        || !driver.views.contains_key(&key)
        || DEFERRED_DESTROY.lock().is_ok_and(|pending| {
            pending.contains(&(key, DRIVER_GENERATION.load(Ordering::Acquire)))
        });
    if let Some(error) = failed {
        return Err(error);
    }
    if destroyed {
        return Err("View was destroyed by a GPUDriver callback".into());
    }
    Ok(ULRenderTarget {
        is_empty: false,
        width,
        height,
        texture_id: view.target_texture,
        texture_width: width,
        texture_height: height,
        texture_format: crate::types::ULBitmapFormat::Bgra8UnormSrgb as u32,
        uv_coords: crate::types::ULRect {
            left: 0.0,
            top: 0.0,
            right: 1.0,
            bottom: 1.0,
        },
        render_buffer_id: view.render_buffer,
    })
}

/// Release all GPU resources generated by `render_cpu_view` for a View.
pub fn destroy_cpu_view(view_key: ULView) {
    if view_key.is_null() {
        return;
    }
    match DRIVER.try_lock() {
        Ok(mut driver) if driver.synchronizing => {
            defer_destroy(&mut driver, view_key as usize);
        }
        Ok(mut driver) => {
            driver.synchronizing = true;
            synchronize(&driver, true);
            drain_deferred(&mut driver);
            driver.destroy_view(view_key as usize);
            drain_deferred(&mut driver);
            synchronize(&driver, false);
            driver.synchronizing = false;
            // LEGACY_DISABLE_PENDING is drained after releasing DRIVER by
            // the next availability check or public render/disable call.
        }
        Err(std::sync::TryLockError::WouldBlock) => {
            // A GPUDriver callback can destroy its View while this thread holds
            // DRIVER. The outer synchronized interval drains this queue.
            let request = (view_key as usize, DRIVER_GENERATION.load(Ordering::Acquire));
            let _ = DEFERRED_DESTROY.lock().map(|mut pending| {
                if !pending.contains(&request) {
                    pending.push(request);
                }
            });
        }
        Err(std::sync::TryLockError::Poisoned(_)) => {}
    }
}

fn write_error(error: *mut *mut c_char, message: String) {
    if error.is_null() {
        return;
    }
    let message = CString::new(message.replace('\0', "\\0"))
        .expect("NUL was escaped")
        .into_raw();
    // SAFETY: C caller supplies a writable error out-pointer.
    unsafe { error.write(message) };
}

fn ffi_result<T>(error: *mut *mut c_char, default: T, f: impl FnOnce() -> Result<T, String>) -> T {
    if !error.is_null() {
        // SAFETY: C caller supplies a writable error out-pointer.
        unsafe { error.write(ptr::null_mut()) };
    }
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(Ok(value)) => value,
        Ok(Err(message)) => {
            write_error(error, message);
            default
        }
        Err(_) => {
            write_error(error, "Rust panic in GPUDriver".into());
            default
        }
    }
}

/// Select the legacy DX12/wgpu implementation. The public C export lives in
/// `gpu_native` so all backends share one View generation.
pub(crate) fn use_wgpu() -> Result<(), String> {
    let native = WgpuDriver::new()?;
    let mut driver = DRIVER
        .try_lock()
        .map_err(|_| "GPUDriver lock was poisoned or busy".to_owned())?;
    replace_driver(
        &mut driver,
        ActiveDriver {
            native: Some(native),
            ..ActiveDriver::empty()
        },
    );
    Ok(())
}

pub(crate) fn retire_legacy_driver() -> Result<(), String> {
    LEGACY_DISABLE_PENDING.store(true, Ordering::Release);
    let mut driver = DRIVER
        .try_lock()
        .map_err(|_| "cannot switch GPU backend during a legacy callback/render".to_owned())?;
    replace_driver(&mut driver, ActiveDriver::empty());
    Ok(())
}

pub(crate) fn disable_legacy_driver() {
    LEGACY_DISABLE_PENDING.store(true, Ordering::Release);
    if in_external_callback() {
        return;
    }
    if let Ok(mut driver) = DRIVER.try_lock() {
        replace_driver(&mut driver, ActiveDriver::empty());
    }
}

pub use crate::gpu_native::{neoGpuDriverDisableWgpu, neoGpuDriverUseWgpu};

/// # Safety
/// `bgra_pixels` must be readable for `size` bytes with `row_bytes` stride.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn neoGpuDriverRenderView(
    view_key: usize,
    width: u32,
    height: u32,
    bgra_pixels: *const c_void,
    size: usize,
    row_bytes: usize,
    error: *mut *mut c_char,
) -> ULRenderTarget {
    ffi_result(
        error,
        ULRenderTarget {
            is_empty: true,
            ..Default::default()
        },
        || {
            if bgra_pixels.is_null() && size != 0 {
                return Err("pixel buffer is null".to_owned());
            }
            let pixels = if size == 0 {
                &[]
            } else {
                // SAFETY: Null was rejected above; the C caller supplies a readable buffer.
                unsafe { std::slice::from_raw_parts(bgra_pixels.cast::<u8>(), size) }
            };
            render_cpu_view(view_key as ULView, width, height, pixels, row_bytes)
        },
    )
}

#[unsafe(no_mangle)]
pub extern "C" fn neoGpuDriverDestroyView(view_key: usize) {
    destroy_cpu_view(view_key as ULView);
}

#[cfg(test)]
mod tests {
    use super::*;

    // ActiveDriver is process-global by C API design. Tests touching it must
    // not replace or lock the driver concurrently with one another.
    static TEST_DRIVER: Mutex<()> = Mutex::new(());

    fn test_driver() -> std::sync::MutexGuard<'static, ()> {
        TEST_DRIVER
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    #[test]
    fn projection_matches_pixel_coordinates() {
        let identity = ULMatrix4x4 {
            data: [
                1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
            ],
        };
        let matrix = apply_projection(identity, 200.0, 100.0, false);
        assert_eq!(matrix.data[0], 0.01);
        assert_eq!(matrix.data[5], -0.02);
        assert_eq!(matrix.data[12], -1.0);
        assert_eq!(matrix.data[13], 1.0);
        let flipped = apply_projection(identity, 200.0, 100.0, true);
        assert_eq!(flipped.data[5], 0.02);
        assert_eq!(flipped.data[13], -1.0);
    }

    #[test]
    fn quad_is_official_packed_layout() {
        let (vertices, indices) = quad(320, 200);
        assert_eq!(size_of_val(&vertices), 4 * 140);
        assert_eq!(indices, [0, 1, 2, 0, 2, 3]);
        let pos = vertices[2].pos;
        assert_eq!(pos, [320.0, 200.0]);
        let tex = vertices[2].tex;
        assert_eq!(tex, [1.0, 1.0]);
    }

    #[test]
    fn external_callbacks_receive_clear_and_indexed_draw() {
        let _test_driver = test_driver();
        use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
        static NEXT_TEXTURE: AtomicU32 = AtomicU32::new(1);
        static NEXT_RENDER_BUFFER: AtomicU32 = AtomicU32::new(1);
        static NEXT_GEOMETRY: AtomicU32 = AtomicU32::new(1);
        static BEGIN: AtomicUsize = AtomicUsize::new(0);
        static END: AtomicUsize = AtomicUsize::new(0);
        static COMMANDS: AtomicUsize = AtomicUsize::new(0);
        static DRAWS: AtomicUsize = AtomicUsize::new(0);
        unsafe extern "C" fn begin() {
            BEGIN.fetch_add(1, Ordering::SeqCst);
        }
        unsafe extern "C" fn end() {
            END.fetch_add(1, Ordering::SeqCst);
        }
        unsafe extern "C" fn texture_id() -> u32 {
            NEXT_TEXTURE.fetch_add(1, Ordering::SeqCst)
        }
        unsafe extern "C" fn render_buffer_id() -> u32 {
            NEXT_RENDER_BUFFER.fetch_add(1, Ordering::SeqCst)
        }
        unsafe extern "C" fn geometry_id() -> u32 {
            NEXT_GEOMETRY.fetch_add(1, Ordering::SeqCst)
        }
        unsafe extern "C" fn texture(_: u32, bitmap: ULBitmap, flags: u32) {
            if flags & GPU_TEXTURE_FLAG_RENDER_TARGET != 0 {
                assert!(unsafe { crate::bitmap::ulBitmapIsEmpty(bitmap) });
            }
            if !unsafe { crate::bitmap::ulBitmapIsEmpty(bitmap) } {
                assert_eq!(unsafe { crate::bitmap::ulBitmapGetWidth(bitmap) }, 2);
                assert_eq!(unsafe { crate::bitmap::ulBitmapGetHeight(bitmap) }, 2);
            }
        }
        unsafe extern "C" fn render_buffer(_: u32, buffer: ULRenderBuffer) {
            assert_eq!((buffer.width, buffer.height), (2, 2));
            assert_ne!(buffer.texture_id, 0);
        }
        unsafe extern "C" fn geometry(_: u32, vertices: ULVertexBuffer, indices: ULIndexBuffer) {
            assert_eq!(vertices.size, 4 * 140);
            assert_eq!(indices.size, 6 * 4);
        }
        unsafe extern "C" fn update_texture(_: u32, bitmap: ULBitmap, dirty: ULIntRect) {
            assert_eq!(unsafe { crate::bitmap::ulBitmapGetBounds(bitmap) }, dirty);
        }
        unsafe extern "C" fn destroy(_: u32) {}
        unsafe extern "C" fn command_list(list: ULCommandList) {
            assert_eq!(list.size, 2);
            let commands = unsafe { std::slice::from_raw_parts(list.commands, list.size as usize) };
            COMMANDS.fetch_add(list.size as usize, Ordering::SeqCst);
            assert_eq!(commands[0].command_type, COMMAND_TYPE_CLEAR_RENDER_BUFFER);
            assert_eq!(commands[1].command_type, COMMAND_TYPE_DRAW_GEOMETRY);
            let indices_count = commands[1].indices_count;
            assert_eq!(indices_count, 6);
            let state = commands[1].gpu_state;
            assert!(state.enable_texturing);
            let texture_1_id = state.texture_1_id;
            let render_buffer_id = state.render_buffer_id;
            assert_ne!(texture_1_id, 0);
            assert_ne!(texture_1_id, 2);
            assert_eq!(render_buffer_id, 1);
            DRAWS.fetch_add(1, Ordering::SeqCst);
        }
        let callbacks = ULGPUDriver {
            begin_synchronize: Some(begin),
            end_synchronize: Some(end),
            next_texture_id: Some(texture_id),
            create_texture: Some(texture),
            update_texture: Some(update_texture),
            destroy_texture: Some(destroy),
            next_render_buffer_id: Some(render_buffer_id),
            create_render_buffer: Some(render_buffer),
            destroy_render_buffer: Some(destroy),
            next_geometry_id: Some(geometry_id),
            create_geometry: Some(geometry),
            update_geometry: Some(geometry),
            destroy_geometry: Some(destroy),
            update_command_list: Some(command_list),
            get_device_caps: None,
        };
        ulPlatformSetGPUDriver(callbacks);
        let pixels = [255u8; 16];
        let target = render_cpu_view(2 as ULView, 2, 2, &pixels, 8).unwrap();
        assert!(!target.is_empty);
        assert_eq!(target.texture_id, 2);
        assert_eq!(target.render_buffer_id, 1);
        assert_eq!(COMMANDS.load(Ordering::SeqCst), 2);
        assert_eq!(DRAWS.load(Ordering::SeqCst), 1);
        assert_eq!(BEGIN.load(Ordering::SeqCst), END.load(Ordering::SeqCst));
        destroy_cpu_view(2 as ULView);
        ulPlatformSetGPUDriver(ULGPUDriver::default());
        assert!(render_cpu_view(2 as ULView, 2, 2, &pixels, 8).is_err());
    }

    #[test]
    fn synchronize_reentry_during_driver_teardown_does_not_deadlock() {
        let _test_driver = test_driver();
        static REPLACED: AtomicU64 = AtomicU64::new(0);
        static DESTROYED: AtomicU64 = AtomicU64::new(0);
        unsafe extern "C" fn replace() {
            ulPlatformSetGPUDriver(ULGPUDriver::default());
            neoGpuDriverDisableWgpu();
            REPLACED.fetch_add(1, Ordering::SeqCst);
        }
        unsafe extern "C" fn destroy(_: u32) {
            ulPlatformSetGPUDriver(ULGPUDriver::default());
            neoGpuDriverDisableWgpu();
            DESTROYED.fetch_add(1, Ordering::SeqCst);
        }
        ulPlatformSetGPUDriver(ULGPUDriver {
            begin_synchronize: Some(replace),
            end_synchronize: Some(replace),
            ..ULGPUDriver::default()
        });
        DRIVER.lock().unwrap().views.insert(
            9,
            ViewGpu {
                source_texture: 1,
                target_texture: 2,
                render_buffer: 1,
                geometry: 1,
                width: 2,
                height: 2,
            },
        );
        // Exercise replacement with both Begin/End re-entering replacement.
        ulPlatformSetGPUDriver(ULGPUDriver {
            destroy_geometry: Some(destroy),
            destroy_render_buffer: Some(destroy),
            destroy_texture: Some(destroy),
            ..ULGPUDriver::default()
        });
        assert_eq!(REPLACED.load(Ordering::SeqCst), 2);
        assert!(DRIVER.lock().unwrap().views.is_empty());

        // Exercise the standalone destroy_cpu_view path with an actual resource.
        DRIVER.lock().unwrap().views.insert(
            10,
            ViewGpu {
                source_texture: 1,
                target_texture: 2,
                render_buffer: 1,
                geometry: 1,
                width: 2,
                height: 2,
            },
        );
        destroy_cpu_view(10 as ULView);
        assert_eq!(DESTROYED.load(Ordering::SeqCst), 4);
        assert!(!DRIVER.lock().unwrap().views.contains_key(&10));
        ulPlatformSetGPUDriver(ULGPUDriver::default());
    }

    #[test]
    fn callback_resize_does_not_reinsert_stale_view_resources() {
        let _test_driver = test_driver();
        use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
        static VIEW: AtomicU64 = AtomicU64::new(0);
        static NEXT_TEXTURE: AtomicU32 = AtomicU32::new(1);
        static NEXT_RENDER_BUFFER: AtomicU32 = AtomicU32::new(1);
        static NEXT_GEOMETRY: AtomicU32 = AtomicU32::new(1);
        static RESIZED: AtomicUsize = AtomicUsize::new(0);
        static DESTROYED: AtomicUsize = AtomicUsize::new(0);
        unsafe extern "C" fn next_texture() -> u32 {
            NEXT_TEXTURE.fetch_add(1, Ordering::SeqCst)
        }
        unsafe extern "C" fn next_render_buffer() -> u32 {
            NEXT_RENDER_BUFFER.fetch_add(1, Ordering::SeqCst)
        }
        unsafe extern "C" fn next_geometry() -> u32 {
            NEXT_GEOMETRY.fetch_add(1, Ordering::SeqCst)
        }
        unsafe extern "C" fn create_texture(_: u32, _: ULBitmap, _: u32) {
            if RESIZED.load(Ordering::SeqCst) == 0 {
                RESIZED.fetch_add(1, Ordering::SeqCst);
                unsafe { crate::view::ulViewResize(VIEW.load(Ordering::SeqCst) as ULView, 3, 2) };
            }
        }
        unsafe extern "C" fn update_texture(_: u32, _: ULBitmap, _: ULIntRect) {}
        unsafe extern "C" fn destroy(_: u32) {
            DESTROYED.fetch_add(1, Ordering::SeqCst);
        }
        unsafe extern "C" fn create_render_buffer(_: u32, _: ULRenderBuffer) {}
        unsafe extern "C" fn geometry(_: u32, _: ULVertexBuffer, _: ULIndexBuffer) {}
        unsafe extern "C" fn commands(_: ULCommandList) {}
        unsafe extern "C" fn synchronize() {}
        ulPlatformSetGPUDriver(ULGPUDriver {
            begin_synchronize: Some(synchronize),
            end_synchronize: Some(synchronize),
            next_texture_id: Some(next_texture),
            create_texture: Some(create_texture),
            update_texture: Some(update_texture),
            destroy_texture: Some(destroy),
            next_render_buffer_id: Some(next_render_buffer),
            create_render_buffer: Some(create_render_buffer),
            destroy_render_buffer: Some(destroy),
            next_geometry_id: Some(next_geometry),
            create_geometry: Some(geometry),
            update_geometry: Some(geometry),
            destroy_geometry: Some(destroy),
            update_command_list: Some(commands),
            ..ULGPUDriver::default()
        });
        let renderer = crate::view::ulCreateRenderer(ptr::null_mut());
        let config = crate::config::ulCreateViewConfig();
        crate::config::ulViewConfigSetIsAccelerated(config, true);
        let view = unsafe { crate::view::ulCreateView(renderer, 2, 2, config, ptr::null_mut()) };
        VIEW.store(view as u64, Ordering::SeqCst);
        let pixels = [255u8; 16];
        assert!(render_cpu_view(view, 2, 2, &pixels, 8).is_err());
        assert_eq!(RESIZED.load(Ordering::SeqCst), 1);
        // Only the source texture reached its create callback before resize.
        assert_eq!(DESTROYED.load(Ordering::SeqCst), 1);
        assert!(!DRIVER.lock().unwrap().views.contains_key(&(view as usize)));
        let resized_pixels = [255u8; 24];
        let target = render_cpu_view(view, 3, 2, &resized_pixels, 12).unwrap();
        assert_eq!((target.width, target.height), (3, 2));
        assert_eq!(NEXT_TEXTURE.load(Ordering::SeqCst), 5);
        assert_eq!(NEXT_RENDER_BUFFER.load(Ordering::SeqCst), 3);
        assert_eq!(NEXT_GEOMETRY.load(Ordering::SeqCst), 3);
        unsafe {
            crate::view::ulDestroyView(view);
            crate::view::ulDestroyRenderer(renderer);
            crate::config::ulDestroyViewConfig(config);
        }
        ulPlatformSetGPUDriver(ULGPUDriver::default());
    }

    #[test]
    fn geometry_rejects_indices_beyond_the_vertex_buffer() {
        assert!(validate_indices(4, &3u32.to_ne_bytes()).is_ok());
        assert!(validate_indices(4, &4u32.to_ne_bytes()).is_err());
        assert!(validate_indices(4, &u32::MAX.to_ne_bytes()).is_err());
        assert!(validate_indices(4, &[0; 3]).is_err());
    }

    #[test]
    fn destruction_during_synchronization_is_drained_inside_the_interval() {
        let _test_driver = test_driver();
        use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
        static SYNCHRONIZED: AtomicBool = AtomicBool::new(false);
        static DESTRUCTIONS: AtomicUsize = AtomicUsize::new(0);
        unsafe extern "C" fn destroy(_: u32) {
            assert!(SYNCHRONIZED.load(Ordering::SeqCst));
            DESTRUCTIONS.fetch_add(1, Ordering::SeqCst);
        }
        SYNCHRONIZED.store(true, Ordering::SeqCst);
        let mut active = ActiveDriver {
            synchronizing: true,
            ..ActiveDriver::empty()
        };
        active.callbacks.destroy_geometry = Some(destroy);
        active.callbacks.destroy_render_buffer = Some(destroy);
        active.callbacks.destroy_texture = Some(destroy);
        active.views.insert(
            3,
            ViewGpu {
                source_texture: 1,
                target_texture: 2,
                render_buffer: 1,
                geometry: 1,
                ..ViewGpu::default()
            },
        );
        *DRIVER.lock().unwrap() = active;
        destroy_cpu_view(3 as ULView);
        assert_eq!(DESTRUCTIONS.load(Ordering::SeqCst), 0);
        drain_deferred(&mut DRIVER.lock().unwrap());
        assert_eq!(DESTRUCTIONS.load(Ordering::SeqCst), 4);
        SYNCHRONIZED.store(false, Ordering::SeqCst);
        DRIVER.lock().unwrap().synchronizing = false;
    }

    #[test]
    fn hardware_quad_render_readback() {
        let _test_driver = test_driver();
        let native = match WgpuDriver::new() {
            Ok(native) => native,
            Err(error) if error.contains("adapter") => {
                eprintln!("skipping GPUDriver hardware test: {error}");
                return;
            }
            Err(error) => panic!("could not initialize GPUDriver: {error}"),
        };
        {
            let mut driver = DRIVER.lock().unwrap();
            *driver = ActiveDriver {
                native: Some(native),
                ..ActiveDriver::empty()
            };
        }
        let pixels = [255u8; 4 * 4 * 4];
        let target = render_cpu_view(1 as ULView, 4, 4, &pixels, 16).unwrap();
        assert!(!target.is_empty);
        assert_ne!(target.texture_id, 0);
        let driver = DRIVER.lock().unwrap();
        let output = driver
            .native
            .as_ref()
            .unwrap()
            .read_texture(target.texture_id)
            .unwrap();
        assert_eq!(output, pixels);
        drop(driver);

        // A solid FillPath draw has no source texture (ID 0 is valid here).
        {
            let mut driver = DRIVER.lock().unwrap();
            let native = driver.native.as_mut().unwrap();
            let vertices = [
                ULVertex2f2ui {
                    pos: [0.0, 0.0],
                    header_addr: 0,
                    path_slot: 0,
                },
                ULVertex2f2ui {
                    pos: [4.0, 0.0],
                    header_addr: 0,
                    path_slot: 0,
                },
                ULVertex2f2ui {
                    pos: [4.0, 4.0],
                    header_addr: 0,
                    path_slot: 0,
                },
                ULVertex2f2ui {
                    pos: [0.0, 4.0],
                    header_addr: 0,
                    path_slot: 0,
                },
            ];
            let indices = [0u32, 1, 2, 0, 2, 3];
            native
                .geometry(
                    100,
                    ULVertexBuffer {
                        format: VERTEX_BUFFER_FORMAT_2F_2UI,
                        size: size_of_val(&vertices) as u32,
                        data: vertices.as_ptr().cast_mut().cast(),
                    },
                    ULIndexBuffer {
                        size: size_of_val(&indices) as u32,
                        data: indices.as_ptr().cast_mut().cast(),
                    },
                )
                .unwrap();
            let mut state = view_state(ViewGpu {
                source_texture: 0,
                target_texture: target.texture_id,
                render_buffer: target.render_buffer_id,
                geometry: 100,
                width: 4,
                height: 4,
            });
            state.texture_1_id = 0;
            state.shader_type = SHADER_TYPE_FILL_PATH;
            native
                .execute(&[ULCommand {
                    command_type: COMMAND_TYPE_DRAW_GEOMETRY,
                    gpu_state: state,
                    geometry_id: 100,
                    indices_count: 6,
                    indices_offset: 0,
                }])
                .unwrap();
            assert_eq!(native.read_texture(target.texture_id).unwrap(), pixels);
            native.geometry.remove(&100);
        }
        destroy_cpu_view(1 as ULView);
        neoGpuDriverDisableWgpu();
    }
}
