// The world and the hand are drawn: Blur (`RenderAfterWorldEvent`), then Chams' picture over the
// silhouettes of `world_drawn.rs` (`ChamsShader.render`, before the HUD) and ESP's outline.
fn hand_drawn(hand: &mut HandDrawn<'_>) {
    use mod_meteor_client::modules::render::{blur, chams};
    fn outline(hand: &mut HandDrawn<'_>) {
        type Drawn = fn(
            &wgpu::Device,
            &mut wgpu::CommandEncoder,
            (&wgpu::TextureView, wgpu::TextureFormat),
            Option<&wgpu::Texture>,
            glam::Mat4,
            [u32; 2],
        );
        let f = mod_meteor_client::modules::render::esp::HAND_DRAWN.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(f) = f.as_ref().and_then(|f| f.downcast_ref::<Drawn>()) {
            f(hand.device, &mut *hand.encoder, (hand.color_view, hand.color_format), hand.atlas, hand.view_proj, hand.size);
        }
    }
    const SHADER: &str = r#"
struct U { half_texel: vec2<f32>, offset: f32, pad: f32, color: vec4<f32> };
@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var tex: texture_2d<f32>;
@group(0) @binding(2) var tex_sampler: sampler;
@group(0) @binding(3) var picture: texture_2d<f32>;
struct Out { @builtin(position) pos: vec4<f32>, @location(0) uv: vec2<f32> };
@vertex fn vs(@builtin(vertex_index) i: u32) -> Out {
    let at = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    var o: Out;
    o.pos = vec4<f32>(at.x * 2.0 - 1.0, 1.0 - at.y * 2.0, 0.0, 1.0);
    o.uv = at;
    return o;
}
fn tap(uv: vec2<f32>) -> vec4<f32> { return textureSampleLevel(tex, tex_sampler, uv, 0.0); }
@fragment fn down(in: Out) -> @location(0) vec4<f32> {
    let h = u.half_texel * u.offset;
    let c = (tap(in.uv) * 4.0 + tap(in.uv - h) + tap(in.uv + h)
        + tap(in.uv + vec2<f32>(h.x, -h.y)) + tap(in.uv - vec2<f32>(h.x, -h.y))) / 8.0;
    return vec4<f32>(c.rgb, 1.0);
}
@fragment fn up(in: Out) -> @location(0) vec4<f32> {
    let h = u.half_texel * u.offset;
    let c = (tap(in.uv + vec2<f32>(-h.x * 2.0, 0.0)) + tap(in.uv + vec2<f32>(-h.x, h.y)) * 2.0
        + tap(in.uv + vec2<f32>(0.0, h.y * 2.0)) + tap(in.uv + h) * 2.0
        + tap(in.uv + vec2<f32>(h.x * 2.0, 0.0)) + tap(in.uv + vec2<f32>(h.x, -h.y)) * 2.0
        + tap(in.uv + vec2<f32>(0.0, -h.y * 2.0)) + tap(in.uv - h) * 2.0) / 12.0;
    return vec4<f32>(c.rgb, 1.0);
}
@fragment fn pass_through(in: Out) -> @location(0) vec4<f32> { return tap(in.uv); }
@fragment fn image(in: Out) -> @location(0) vec4<f32> {
    if tap(in.uv).a == 0.0 { discard; }
    return textureSampleLevel(picture, tex_sampler, in.uv, 0.0) * u.color;
}
"#;
    const LEVELS: usize = 6;
    struct Gpu {
        format: wgpu::TextureFormat,
        layout: wgpu::BindGroupLayout,
        down: wgpu::RenderPipeline,
        up: wgpu::RenderPipeline,
        pass_through: wgpu::RenderPipeline,
        image: wgpu::RenderPipeline,
        linear: wgpu::Sampler,
        nearest: wgpu::Sampler,
        blank: wgpu::TextureView,
        picture: Option<wgpu::TextureView>,
        /// The frame's own picture, copied out, and the blur's targets, each half the last one's size.
        targets: Option<Targets>,
    }
    struct Targets {
        size: [u32; 2],
        copied: wgpu::TextureFormat,
        source: wgpu::Texture,
        source_view: wgpu::TextureView,
        levels: Vec<(wgpu::TextureView, [u32; 2])>,
    }
    fn texture(
        device: &wgpu::Device,
        label: &str,
        size: [u32; 2],
        format: wgpu::TextureFormat,
        usage: wgpu::TextureUsages,
    ) -> wgpu::Texture {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d { width: size[0].max(1), height: size[1].max(1), depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: usage | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
    }
    fn new_gpu(device: &wgpu::Device, format: wgpu::TextureFormat) -> Gpu {
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty,
            count: None,
        };
        let sampled = wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Meteor screen bindings"),
            entries: &[
                entry(
                    0,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
                entry(1, sampled),
                entry(2, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
                entry(3, sampled),
            ],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Meteor screen shader"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Meteor screen layout"),
            bind_group_layouts: &[Some(&layout)],
            ..Default::default()
        });
        let pipeline = |fragment: &str, format| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("Meteor screen"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fragment),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let sampler = |filter| {
            device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("Meteor screen"),
                mag_filter: filter,
                min_filter: filter,
                ..Default::default()
            })
        };
        let small = wgpu::TextureFormat::Rgba8Unorm;
        Gpu {
            format,
            down: pipeline("down", small),
            up: pipeline("up", small),
            pass_through: pipeline("pass_through", format),
            image: pipeline("image", format),
            linear: sampler(wgpu::FilterMode::Linear),
            nearest: sampler(wgpu::FilterMode::Nearest),
            blank: texture(device, "Meteor blank", [1, 1], small, wgpu::TextureUsages::COPY_DST)
                .create_view(&Default::default()),
            picture: None,
            targets: None,
            layout,
        }
    }
    /// One pass over all of `target`: `source` through `pipeline`.
    fn draw(
        hand: &mut HandDrawn<'_>,
        gpu: &Gpu,
        pipeline: &wgpu::RenderPipeline,
        target: Option<&wgpu::TextureView>,
        source: &wgpu::TextureView,
        sampler: &wgpu::Sampler,
        uniform: [f32; 8],
    ) {
        let uniform = wgpu::util::DeviceExt::create_buffer_init(
            hand.device,
            &wgpu::util::BufferInitDescriptor {
                label: Some("Meteor screen"),
                contents: bytemuck::cast_slice(&uniform),
                usage: wgpu::BufferUsages::UNIFORM,
            },
        );
        let picture = gpu.picture.as_ref().unwrap_or(&gpu.blank);
        let group = hand.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Meteor screen"),
            layout: &gpu.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(source) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(sampler) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(picture) },
            ],
        });
        let load = match target {
            Some(_) => wgpu::LoadOp::Clear(wgpu::Color::BLACK),
            None => wgpu::LoadOp::Load,
        };
        let mut pass = hand.encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Meteor screen"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target.unwrap_or(hand.color_view),
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations { load, store: wgpu::StoreOp::Store },
            })],
            ..Default::default()
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
    }

    let levels = blur::levels();
    let mask = chams::MASK.lock().unwrap_or_else(|e| e.into_inner()).take();
    let mask = mask.and_then(|b| b.downcast::<wgpu::TextureView>().ok()).zip(chams::through());
    if levels.is_none() && mask.is_none() {
        outline(hand);
        return;
    }
    let mut slot = chams::SCREEN_GPU.lock().unwrap_or_else(|e| e.into_inner());
    if slot.as_ref().and_then(|b| b.downcast_ref::<Gpu>()).is_none_or(|g| g.format != hand.color_format) {
        *slot = Some(Box::new(new_gpu(hand.device, hand.color_format)));
    }
    let Some(gpu) = slot.as_mut().and_then(|b| b.downcast_mut::<Gpu>()) else { return };

    if let Some((iterations, offset)) = levels {
        let size = [hand.size[0].max(1), hand.size[1].max(1)];
        let copied = hand.color.format().remove_srgb_suffix();
        if gpu.targets.as_ref().is_none_or(|t| t.size != size || t.copied != copied) {
            let source = texture(hand.device, "Meteor blur source", size, copied, wgpu::TextureUsages::COPY_DST);
            let levels = (0..LEVELS).map(|i| {
                let size = size.map(|s| (s >> i).max(1));
                let usage = wgpu::TextureUsages::RENDER_ATTACHMENT;
                let t = texture(hand.device, "Meteor blur", size, wgpu::TextureFormat::Rgba8Unorm, usage);
                (t.create_view(&Default::default()), size)
            });
            let levels = levels.collect();
            let source_view = source.create_view(&Default::default());
            gpu.targets = Some(Targets { size, copied, source, source_view, levels });
        }
        let gpu = &*gpu;
        if let Some(t) = &gpu.targets {
            hand.encoder.copy_texture_to_texture(
                hand.color.as_image_copy(),
                t.source.as_image_copy(),
                wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
            );
            let uniform = |i: usize| {
                let [w, h] = t.levels[i].1;
                [0.5 / w as f32, 0.5 / h as f32, offset, 0.0, 0.0, 0.0, 0.0, 0.0]
            };
            draw(hand, gpu, &gpu.down, Some(&t.levels[0].0), &t.source_view, &gpu.linear, uniform(0));
            for i in 0..iterations {
                draw(hand, gpu, &gpu.down, Some(&t.levels[i + 1].0), &t.levels[i].0, &gpu.linear, uniform(i + 1));
            }
            for i in (1..=iterations).rev() {
                draw(hand, gpu, &gpu.up, Some(&t.levels[i - 1].0), &t.levels[i].0, &gpu.linear, uniform(i - 1));
            }
            draw(hand, gpu, &gpu.pass_through, None, &t.levels[0].0, &gpu.linear, [0.0; 8]);
        }
    }
    if let Some((mask, through)) = mask {
        if gpu.picture.is_none()
            && let Some((pixels, size)) = chams::picture()
        {
            let usage = wgpu::TextureUsages::COPY_DST;
            let t = texture(hand.device, "Meteor chams picture", *size, wgpu::TextureFormat::Rgba8Unorm, usage);
            hand.queue.write_texture(
                t.as_image_copy(),
                pixels,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(size[0] * 4),
                    rows_per_image: None,
                },
                wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
            );
            gpu.picture = Some(t.create_view(&Default::default()));
        }
        let gpu = &*gpu;
        let [r, g, b, a] = through.color;
        if gpu.picture.is_some() {
            draw(hand, gpu, &gpu.image, None, &mask, &gpu.nearest, [0.0, 0.0, 0.0, 0.0, r, g, b, a]);
        }
    }
    outline(hand);
}
