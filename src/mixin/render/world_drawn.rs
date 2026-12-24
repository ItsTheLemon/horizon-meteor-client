// The world is drawn: Chams' silhouettes (`EntityShader`'s framebuffer) of the chosen entities, without
// depth, into a texture of their own. `hand_drawn.rs` draws the picture where they are. ESP's and StorageESP's
// outlines are in `native/outline.rs`.
fn world_drawn(world: &mut WorldDrawn<'_>) {
    use mod_meteor_client::modules::render::chams;
    fn outline(world: &mut WorldDrawn<'_>) {
        type Drawn = fn(
            &wgpu::Device,
            &mut wgpu::CommandEncoder,
            (&wgpu::TextureView, wgpu::TextureFormat),
            Option<&wgpu::Texture>,
            glam::Mat4,
            [u32; 2],
        );
        let f = mod_meteor_client::modules::render::esp::WORLD_DRAWN.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(f) = f.as_ref().and_then(|f| f.downcast_ref::<Drawn>()) {
            f(world.device, &mut *world.encoder, (world.color_view, world.color_format), world.atlas, world.view_proj, world.size);
        }
    }
    const SHADER: &str = r#"
@group(0) @binding(0) var<uniform> clip: mat4x4<f32>;
@group(0) @binding(1) var atlas: texture_2d<f32>;
@group(0) @binding(2) var atlas_sampler: sampler;
struct Out {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) solid: u32,
};
@vertex fn vs(@location(0) p: vec3<f32>, @location(1) uv: vec2<f32>, @location(2) layer: u32) -> Out {
    var o: Out;
    o.pos = clip * vec4<f32>(p, 1.0);
    o.uv = uv;
    // 49 and 50: a texture of its own, which is not in the atlas
    let overlay = layer & 0xffffu;
    o.solid = select(0u, 1u, overlay == 49u || overlay == 50u);
    return o;
}
@fragment fn fs(in: Out) -> @location(0) vec4<f32> {
    if in.solid == 0u && textureSampleLevel(atlas, atlas_sampler, in.uv, 0.0).a < 0.1 { discard; }
    return vec4<f32>(1.0);
}
"#;
    struct Gpu {
        pipeline: wgpu::RenderPipeline,
        layout: wgpu::BindGroupLayout,
        sampler: wgpu::Sampler,
        target: Option<(wgpu::TextureView, [u32; 2])>,
    }
    fn name_id(name: &str) -> i32 {
        // the id a span carries for an entity type (FNV-1a of its name)
        name.bytes().fold(0x811c_9dc5_u32, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193)) as i32
    }
    fn new_gpu(device: &wgpu::Device) -> Gpu {
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty,
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Meteor chams bindings"),
            entries: &[
                entry(
                    0,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
                entry(
                    1,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(2, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
            ],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Meteor chams silhouettes"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Meteor chams layout"),
            bind_group_layouts: &[Some(&layout)],
            ..Default::default()
        });
        let attributes = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x2, 2 => Uint32];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Meteor chams silhouettes"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<Vertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &attributes,
                })],
            },
            primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::TextureFormat::Rgba8Unorm.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("Meteor chams atlas"),
            ..Default::default()
        });
        Gpu { pipeline, layout, sampler, target: None }
    }

    outline(world);
    let mut mask = chams::MASK.lock().unwrap_or_else(|e| e.into_inner());
    *mask = None;
    let (Some(through), Some(atlas)) = (chams::through(), world.atlas) else { return };
    let kinds: Vec<i32> = through.kinds.iter().map(|k| name_id(k)).collect();
    let on_fire = |quad: &[Vertex]| {
        through.fire.iter().any(|r| {
            quad.iter().all(|v| v.uv[0] >= r[0] && v.uv[0] <= r[2] && v.uv[1] >= r[1] && v.uv[1] <= r[3])
        })
    };
    let mut vertices: Vec<Vertex> = Vec::new();
    for (i, span) in world.spans.iter().enumerate() {
        if span.hidden || span.translucent || !kinds.contains(&span.id) || (span.player && !through.own) {
            continue;
        }
        let start = (span.start as usize).min(world.entities.len());
        let end = world.spans.get(i + 1).map_or(world.entities.len(), |s| s.start as usize);
        let run = &world.entities[start..end.clamp(start, world.entities.len())];
        if span.player {
            for quad in run.chunks_exact(4).filter(|q| !on_fire(q)) {
                vertices.extend_from_slice(quad);
            }
        } else {
            vertices.extend_from_slice(run);
        }
    }
    if vertices.is_empty() {
        return;
    }
    let mut slot = chams::MASK_GPU.lock().unwrap_or_else(|e| e.into_inner());
    if slot.as_ref().is_none_or(|b| !b.is::<Gpu>()) {
        *slot = Some(Box::new(new_gpu(world.device)));
    }
    let Some(gpu) = slot.as_mut().and_then(|b| b.downcast_mut::<Gpu>()) else { return };
    let size = [world.size[0].max(1), world.size[1].max(1)];
    if gpu.target.as_ref().is_none_or(|(_, s)| *s != size) {
        let texture = world.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Meteor chams silhouettes"),
            size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        gpu.target = Some((texture.create_view(&Default::default()), size));
    }
    let Some((target, _)) = &gpu.target else { return };
    let buffer = |contents: &[u8], usage| {
        wgpu::util::DeviceExt::create_buffer_init(
            world.device,
            &wgpu::util::BufferInitDescriptor { label: Some("Meteor chams"), contents, usage },
        )
    };
    let clip = buffer(bytemuck::cast_slice(&world.view_proj.to_cols_array()), wgpu::BufferUsages::UNIFORM);
    let count = (vertices.len() / 4 * 6) as u32;
    let vertices = buffer(bytemuck::cast_slice(&vertices), wgpu::BufferUsages::VERTEX);
    let atlas = atlas.create_view(&Default::default());
    let group = world.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("Meteor chams"),
        layout: &gpu.layout,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: clip.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&atlas) },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&gpu.sampler) },
        ],
    });
    let mut pass = world.encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("Meteor chams silhouettes"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: target,
            resolve_target: None,
            depth_slice: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                store: wgpu::StoreOp::Store,
            },
        })],
        ..Default::default()
    });
    pass.set_pipeline(&gpu.pipeline);
    pass.set_bind_group(0, &group, &[]);
    pass.set_index_buffer(world.quad_indices.slice(..), wgpu::IndexFormat::Uint32);
    pass.set_vertex_buffer(0, vertices.slice(..));
    pass.draw_indexed(0..count, 0, 0..1);
    drop(pass);
    *mask = Some(Box::new(target.clone()));
}
