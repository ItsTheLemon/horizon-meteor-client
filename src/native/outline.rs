// Meteor's outline shader (`EntityOutlineShader`, `StorageOutlineShader`): the silhouettes of `esp::Outline`
// in a texture of their own, without depth, then `outline.fsh` over the frame (horizon-mod.toml,
// [[native.module]] "meteor_outline"). `mixin/render/world_drawn.rs` and `hand_drawn.rs` are compiled in another
// crate, which cannot name this module: they call it through `esp::WORLD_DRAWN` and `esp::HAND_DRAWN`.
use mod_meteor_client::modules::render::esp::{self, Outline, Point};
use std::sync::{Mutex, PoisonError};

const SHADER: &str = r#"
@group(0) @binding(0) var<uniform> clip: mat4x4<f32>;
@group(0) @binding(1) var atlas: texture_2d<f32>;
@group(0) @binding(2) var atlas_sampler: sampler;
struct Out {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) @interpolate(flat) solid: u32,
};
@vertex fn vs(
    @location(0) p: vec3<f32>, @location(1) uv: vec2<f32>, @location(2) layer: u32, @location(3) color: vec4<f32>,
) -> Out {
    var o: Out;
    o.pos = clip * vec4<f32>(p, 1.0);
    o.uv = uv;
    o.color = color;
    // 49 and 50: a texture of its own, which is not in the atlas
    let overlay = layer & 0xffffu;
    o.solid = select(0u, 1u, overlay == 49u || overlay == 50u);
    return o;
}
// rendertype_outline.fsh
@fragment fn entity(in: Out) -> @location(0) vec4<f32> {
    if in.solid == 0u && textureSampleLevel(atlas, atlas_sampler, in.uv, 0.0).a == 0.0 { discard; }
    return vec4<f32>(in.color.rgb, 1.0);
}
// pos_color.fsh
@fragment fn plain(in: Out) -> @location(0) vec4<f32> { return in.color; }
"#;

const POST: &str = r#"
struct U { width: i32, fill_opacity: f32, shape_mode: i32, glow_multiplier: f32 };
@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var tex: texture_2d<f32>;
@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(f32((i << 1u) & 2u) * 2.0 - 1.0, 1.0 - f32(i & 2u) * 2.0, 0.0, 1.0);
}
// outline.fsh; y goes down here, up there
@fragment fn outline(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let at = vec2<i32>(pos.xy);
    let last = vec2<i32>(textureDimensions(tex)) - 1;
    var center = textureLoad(tex, clamp(at, vec2<i32>(0), last), 0);
    if center.a != 0.0 {
        if u.shape_mode == 0 { discard; }
        return vec4<f32>(center.rgb, center.a * u.fill_opacity);
    }
    if u.shape_mode == 1 { discard; }
    let min_dist = f32(u.width * u.width);
    var dist = min_dist * 4.0;
    for (var x = -u.width; x <= u.width; x++) {
        for (var y = -u.width; y <= u.width; y++) {
            let offset = textureLoad(tex, clamp(at + vec2<i32>(x, -y), vec2<i32>(0), last), 0);
            if offset.a != 0.0 {
                dist = min(f32(x * x + y * y) - 1.0, dist);
                center = offset;
            }
        }
    }
    if dist > min_dist {
        center.a = 0.0;
    } else {
        center.a = min((1.0 - dist / min_dist) * u.glow_multiplier, 1.0);
    }
    return center;
}
"#;

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

struct Gpu {
    layout: wgpu::BindGroupLayout,
    entity: wgpu::RenderPipeline,
    plain: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
    post_layout: wgpu::BindGroupLayout,
    post_shader: wgpu::ShaderModule,
    post: Option<(wgpu::TextureFormat, wgpu::RenderPipeline)>,
    /// The entities' framebuffer and the storage blocks'.
    targets: [Option<(wgpu::TextureView, [u32; 2])>; 2],
}
static GPU: Mutex<Option<Gpu>> = Mutex::new(None);
/// The entities' silhouettes of this frame, until the hand is drawn.
static WAITING: Mutex<Option<(wgpu::TextureView, Outline)>> = Mutex::new(None);

fn bindings(device: &wgpu::Device, types: &[wgpu::BindingType]) -> wgpu::BindGroupLayout {
    let entries: Vec<_> = types
        .iter()
        .enumerate()
        .map(|(i, ty)| wgpu::BindGroupLayoutEntry {
            binding: i as u32,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: *ty,
            count: None,
        })
        .collect();
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("Meteor outline"), entries: &entries })
}

fn pipeline(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    shader: &wgpu::ShaderModule,
    fragment: &str,
    format: wgpu::TextureFormat,
    blend: Option<wgpu::BlendState>,
    buffers: &[Option<wgpu::VertexBufferLayout<'_>>],
) -> wgpu::RenderPipeline {
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("Meteor outline"),
        bind_group_layouts: &[Some(layout)],
        ..Default::default()
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("Meteor outline"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs"),
            compilation_options: Default::default(),
            buffers,
        },
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(fragment),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::ALL })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

const UNIFORM: wgpu::BindingType =
    wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None };

fn new_gpu(device: &wgpu::Device) -> Gpu {
    let texture = |filterable| wgpu::BindingType::Texture {
        sample_type: wgpu::TextureSampleType::Float { filterable },
        view_dimension: wgpu::TextureViewDimension::D2,
        multisampled: false,
    };
    let module = |source: &'static str| {
        device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Meteor outline"),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        })
    };
    let layout =
        bindings(device, &[UNIFORM, texture(true), wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)]);
    let shader = module(SHADER);
    let attributes = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x2, 2 => Uint32, 3 => Unorm8x4];
    let buffers = [Some(wgpu::VertexBufferLayout {
        array_stride: size_of::<Point>() as u64,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &attributes,
    })];
    let blend = Some(wgpu::BlendState::ALPHA_BLENDING);
    Gpu {
        entity: pipeline(device, &layout, &shader, "entity", FORMAT, None, &buffers),
        plain: pipeline(device, &layout, &shader, "plain", FORMAT, blend, &buffers),
        sampler: device.create_sampler(&wgpu::SamplerDescriptor { label: Some("Meteor outline"), ..Default::default() }),
        post_layout: bindings(device, &[UNIFORM, texture(false)]),
        post_shader: module(POST),
        post: None,
        targets: [None, None],
        layout,
    }
}

fn buffer(device: &wgpu::Device, contents: &[u8], usage: wgpu::BufferUsages) -> wgpu::Buffer {
    let descriptor = wgpu::util::BufferInitDescriptor { label: Some("Meteor outline"), contents, usage };
    wgpu::util::DeviceExt::create_buffer_init(device, &descriptor)
}

/// The outline's silhouettes, cleared and drawn.
fn silhouettes(
    gpu: &mut Gpu,
    device: &wgpu::Device,
    encoder: &mut wgpu::CommandEncoder,
    atlas: &wgpu::Texture,
    clip: glam::Mat4,
    size: [u32; 2],
    points: &[Point],
    which: usize,
) -> wgpu::TextureView {
    let size = size.map(|s| s.max(1));
    let target = match &gpu.targets[which] {
        Some((view, s)) if *s == size => view.clone(),
        _ => {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("Meteor outline"),
                size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            let view = texture.create_view(&Default::default());
            gpu.targets[which] = Some((view.clone(), size));
            view
        }
    };
    let quads = (points.len() / 4) as u32;
    let indices: Vec<u32> = (0..quads).flat_map(|q| [0, 1, 2, 0, 2, 3].map(|i| q * 4 + i)).collect();
    let clip = buffer(device, bytemuck::cast_slice(&clip.to_cols_array()), wgpu::BufferUsages::UNIFORM);
    let atlas = atlas.create_view(&Default::default());
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("Meteor outline"),
        layout: &gpu.layout,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: clip.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&atlas) },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&gpu.sampler) },
        ],
    });
    let buffers = (quads > 0).then(|| {
        (
            buffer(device, bytemuck::cast_slice(points), wgpu::BufferUsages::VERTEX),
            buffer(device, bytemuck::cast_slice(&indices), wgpu::BufferUsages::INDEX),
        )
    });
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("Meteor outline silhouettes"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: &target,
            resolve_target: None,
            depth_slice: None,
            ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
        })],
        ..Default::default()
    });
    if let Some((vertices, indices)) = &buffers {
        pass.set_pipeline(if points[0][5] == esp::PLAIN { &gpu.plain } else { &gpu.entity });
        pass.set_bind_group(0, &group, &[]);
        pass.set_vertex_buffer(0, vertices.slice(..));
        pass.set_index_buffer(indices.slice(..), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(0..quads * 6, 0, 0..1);
    }
    drop(pass);
    target
}

/// `PostProcessShader.render`.
fn post(
    gpu: &mut Gpu,
    device: &wgpu::Device,
    encoder: &mut wgpu::CommandEncoder,
    frame: (&wgpu::TextureView, wgpu::TextureFormat),
    silhouettes: &wgpu::TextureView,
    outline: &Outline,
) {
    if gpu.post.as_ref().is_none_or(|(f, _)| *f != frame.1) {
        let blend = Some(wgpu::BlendState::ALPHA_BLENDING);
        let made = pipeline(device, &gpu.post_layout, &gpu.post_shader, "outline", frame.1, blend, &[]);
        gpu.post = Some((frame.1, made));
    }
    let Some((_, pipeline)) = &gpu.post else { return };
    let uniform = [
        outline.width.cast_unsigned(),
        outline.fill_opacity.to_bits(),
        outline.shape_mode.cast_unsigned(),
        outline.glow_multiplier.to_bits(),
    ];
    let uniform = buffer(device, bytemuck::cast_slice(&uniform), wgpu::BufferUsages::UNIFORM);
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("Meteor outline"),
        layout: &gpu.post_layout,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(silhouettes) },
        ],
    });
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("Meteor outline"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: frame.0,
            resolve_target: None,
            depth_slice: None,
            ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
        })],
        ..Default::default()
    });
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, &group, &[]);
    pass.draw(0..3, 0..1);
}

/// What a mixin helper hands over of `WorldDrawn` or `HandDrawn`: the device, the frame's commands, its
/// target and format, the atlas, the world's clip matrix and the size.
type Drawn = fn(
    &wgpu::Device,
    &mut wgpu::CommandEncoder,
    (&wgpu::TextureView, wgpu::TextureFormat),
    Option<&wgpu::Texture>,
    glam::Mat4,
    [u32; 2],
);

/// Once, before the first frame that has something to draw.
pub fn start() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        *esp::WORLD_DRAWN.lock().unwrap_or_else(PoisonError::into_inner) = Some(Box::new(world as Drawn));
        *esp::HAND_DRAWN.lock().unwrap_or_else(PoisonError::into_inner) = Some(Box::new(hand as Drawn));
    });
}

/// The world is drawn: the entities' silhouettes, and StorageESP's whole outline (`Render3DEvent`).
fn world(
    device: &wgpu::Device,
    encoder: &mut wgpu::CommandEncoder,
    frame: (&wgpu::TextureView, wgpu::TextureFormat),
    atlas: Option<&wgpu::Texture>,
    clip: glam::Mat4,
    size: [u32; 2],
) {
    let mut waiting = WAITING.lock().unwrap_or_else(PoisonError::into_inner);
    *waiting = None;
    let entities = esp::outline(&esp::ENTITIES).filter(|o| !o.points.is_empty());
    let storage = esp::outline(&esp::STORAGE).filter(|o| !o.points.is_empty());
    let Some(atlas) = atlas else { return };
    if entities.is_none() && storage.is_none() {
        return;
    }
    let mut gpu = GPU.lock().unwrap_or_else(PoisonError::into_inner);
    let gpu = gpu.get_or_insert_with(|| new_gpu(device));
    if let Some(o) = storage {
        let view = silhouettes(gpu, device, encoder, atlas, clip, size, &o.points, 1);
        post(gpu, device, encoder, frame, &view, &o);
    }
    if let Some(o) = entities {
        let view = silhouettes(gpu, device, encoder, atlas, clip, size, &o.points, 0);
        *waiting = Some((view, o));
    }
}

/// The world and the hand are drawn: ESP's outline (`Render2DEvent`, before the HUD).
fn hand(
    device: &wgpu::Device,
    encoder: &mut wgpu::CommandEncoder,
    frame: (&wgpu::TextureView, wgpu::TextureFormat),
    _: Option<&wgpu::Texture>,
    _: glam::Mat4,
    _: [u32; 2],
) {
    let Some((view, o)) = WAITING.lock().unwrap_or_else(PoisonError::into_inner).take() else { return };
    let mut gpu = GPU.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(gpu) = gpu.as_mut() else { return };
    post(gpu, device, encoder, frame, &view, &o);
}
