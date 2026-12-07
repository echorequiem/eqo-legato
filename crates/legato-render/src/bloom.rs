//! Işıma (bloom) zinciri: HDR sahneden parlak kısımları alır, yarım
//! çözünürlükten başlayarak küçültüp bulanıklaştırır, geri büyütür ve sahneyle
//! birleştirir. Bütün bağlamalar başta kurulur; render sırasında bellek ayrılmaz.

use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;

use crate::Gpu;

/// En fazla küçültme seviyesi.
const MAX_LEVELS: usize = 6;
/// En küçük seviyenin kısa kenarı bundan küçük olmaz.
const MIN_LEVEL_SIZE: u32 = 8;

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct Params {
    texel: [f32; 2],
    threshold: f32,
    knee: f32,
    intensity: f32,
    _pad: [f32; 3],
}

#[derive(Debug)]
struct Level {
    view: wgpu::TextureView,
}

#[derive(Debug)]
struct Pass {
    pipeline_index: usize,
    bind_group: wgpu::BindGroup,
    target: usize,
    /// `true`: hedefin içeriği korunur ve üzerine eklenir (büyütme).
    additive: bool,
}

/// Işıma ve son birleştirme geçişleri.
#[derive(Debug)]
pub struct Bloom {
    levels: Vec<Level>,
    pipelines: Vec<wgpu::RenderPipeline>,
    passes: Vec<Pass>,
    composite_pipeline: wgpu::RenderPipeline,
    composite_group: wgpu::BindGroup,
    /// Birleştirmenin parametreleri (ışıma şiddeti sonradan değiştirilebilir).
    composite_buf: wgpu::Buffer,
    composite_params: Params,
}

const PREFILTER: usize = 0;
const DOWN: usize = 1;
const UP: usize = 2;

impl Bloom {
    /// `hdr`: sahnenin çizildiği HDR doku. `output_format`: birleştirmenin yazacağı hedef.
    #[must_use]
    pub fn new(
        gpu: &Gpu,
        hdr: &wgpu::TextureView,
        size: (u32, u32),
        output_format: wgpu::TextureFormat,
        intensity: f32,
    ) -> Self {
        let device = &gpu.device;
        let hdr_format = gpu.hdr_format;
        let shader = device.create_shader_module(wgpu::include_wgsl!("shaders/bloom.wgsl"));
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("ışıma"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        // --- Seviyeler: yarım çözünürlükten başlayarak.
        let mut dims: Vec<(u32, u32)> = Vec::new();
        let (mut w, mut h) = (size.0 / 2, size.1 / 2);
        while dims.len() < MAX_LEVELS && w.min(h) >= MIN_LEVEL_SIZE {
            dims.push((w, h));
            (w, h) = (w / 2, h / 2);
        }
        if dims.is_empty() {
            dims.push((size.0.max(1), size.1.max(1)));
        }
        let levels: Vec<Level> = dims
            .iter()
            .map(|&(w, h)| {
                let tex = device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("ışıma seviyesi"),
                    size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: hdr_format,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                });
                Level { view: tex.create_view(&wgpu::TextureViewDescriptor::default()) }
            })
            .collect();

        // --- Bağlama düzenleri.
        let tex_entry = |binding: u32| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let sampler_entry = wgpu::BindGroupLayoutEntry {
            binding: 1,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            count: None,
        };
        let uniform_entry = wgpu::BindGroupLayoutEntry {
            binding: 2,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let pass_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ışıma geçişi"),
            entries: &[tex_entry(0), sampler_entry, uniform_entry],
        });
        let composite_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("birleştirme"),
            entries: &[tex_entry(0), sampler_entry, uniform_entry, tex_entry(3)],
        });

        let hdr_capable = hdr_format == wgpu::TextureFormat::Rgba16Float;
        let params = |texel: (u32, u32)| Params {
            texel: [1.0 / texel.0.max(1) as f32, 1.0 / texel.1.max(1) as f32],
            // HDR yoksa (eski OpenGL) değerler 1'de kırpılır; eşik biraz aşağı çekilir.
            threshold: if hdr_capable { 1.0 } else { 0.85 },
            knee: 0.15,
            intensity,
            _pad: [0.0; 3],
        };
        let uniform = |p: Params| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("ışıma parametreleri"),
                contents: bytemuck::bytes_of(&p),
                usage: wgpu::BufferUsages::UNIFORM,
            })
        };
        let pass_group = |src: &wgpu::TextureView, p: Params| {
            let buf = uniform(p);
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("ışıma geçişi"),
                layout: &pass_bgl,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(src) },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&sampler) },
                    wgpu::BindGroupEntry { binding: 2, resource: buf.as_entire_binding() },
                ],
            })
        };

        // --- Boru hatları.
        let make_pipeline = |layout: &wgpu::BindGroupLayout, fs: &str, format: wgpu::TextureFormat, additive: bool| {
            let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(fs),
                bind_group_layouts: &[Some(layout)],
                immediate_size: 0,
            });
            let blend = additive.then_some(wgpu::BlendState {
                color: wgpu::BlendComponent {
                    src_factor: wgpu::BlendFactor::One,
                    dst_factor: wgpu::BlendFactor::One,
                    operation: wgpu::BlendOperation::Add,
                },
                alpha: wgpu::BlendComponent::REPLACE,
            });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(fs),
                layout: Some(&pl),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_full"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &[],
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fs),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &[Some(wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::ALL })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let pipelines = vec![
            make_pipeline(&pass_bgl, "fs_prefilter", hdr_format, false),
            make_pipeline(&pass_bgl, "fs_down", hdr_format, false),
            make_pipeline(&pass_bgl, "fs_up", hdr_format, true),
        ];
        let composite_pipeline = make_pipeline(&composite_bgl, "fs_composite", output_format, false);

        // --- Geçiş listesi: eşikli küçültme, küçültmeler, büyütmeler.
        let mut passes = Vec::new();
        passes.push(Pass {
            pipeline_index: PREFILTER,
            bind_group: pass_group(hdr, params(size)),
            target: 0,
            additive: false,
        });
        for i in 1..levels.len() {
            if let (Some(src), Some(&d)) = (levels.get(i - 1), dims.get(i - 1)) {
                passes.push(Pass {
                    pipeline_index: DOWN,
                    bind_group: pass_group(&src.view, params(d)),
                    target: i,
                    additive: false,
                });
            }
        }
        for i in (1..levels.len()).rev() {
            if let (Some(src), Some(&d)) = (levels.get(i), dims.get(i)) {
                passes.push(Pass {
                    pipeline_index: UP,
                    bind_group: pass_group(&src.view, params(d)),
                    target: i - 1,
                    additive: true,
                });
            }
        }

        let composite_params = params(size);
        let composite_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("birleştirme parametreleri"),
            contents: bytemuck::bytes_of(&composite_params),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let glow_view = levels.first().map(|l| &l.view).unwrap_or(hdr);
        let composite_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("birleştirme"),
            layout: &composite_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(hdr) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&sampler) },
                wgpu::BindGroupEntry { binding: 2, resource: composite_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(glow_view) },
            ],
        });

        Self { levels, pipelines, passes, composite_pipeline, composite_group, composite_buf, composite_params }
    }

    /// Işıma şiddetini değiştirir (zincir yeniden kurulmaz).
    pub fn set_intensity(&mut self, gpu: &Gpu, intensity: f32) {
        self.composite_params.intensity = intensity;
        gpu.queue.write_buffer(&self.composite_buf, 0, bytemuck::bytes_of(&self.composite_params));
    }

    /// Işıma geçişlerini ve birleştirmeyi `target` üzerine kaydeder.
    pub fn run(&self, encoder: &mut wgpu::CommandEncoder, target: &wgpu::TextureView) {
        for pass in &self.passes {
            let (Some(level), Some(pipeline)) = (self.levels.get(pass.target), self.pipelines.get(pass.pipeline_index))
            else {
                continue;
            };
            let load = if pass.additive { wgpu::LoadOp::Load } else { wgpu::LoadOp::Clear(wgpu::Color::BLACK) };
            draw_fullscreen(encoder, &level.view, load, pipeline, &pass.bind_group);
        }
        draw_fullscreen(
            encoder,
            target,
            wgpu::LoadOp::Clear(wgpu::Color::BLACK),
            &self.composite_pipeline,
            &self.composite_group,
        );
    }
}

fn draw_fullscreen(
    encoder: &mut wgpu::CommandEncoder,
    view: &wgpu::TextureView,
    load: wgpu::LoadOp<wgpu::Color>,
    pipeline: &wgpu::RenderPipeline,
    group: &wgpu::BindGroup,
) {
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: None,
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations { load, store: wgpu::StoreOp::Store },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, group, &[]);
    pass.draw(0..3, 0..1);
}
