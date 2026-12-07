//! Ekransız render ve GPU'dan kare okuma.
//!
//! Okuma bir halka üzerinden yapılır: GPU N. kareyi çizerken N-1 ve N-2'nin
//! kopyaları tamamlanır. Böylece GPU ile işlemci birbirini beklemez.
//!
//! Video için kareler GPU'da NV12'ye (BT.709) çevrilir: işlemcide renk
//! dönüşümü gerekmez, okunan ve kodlayıcıya giden veri 2,7 kat küçülür.

use std::collections::VecDeque;
use std::sync::mpsc;
use std::time::Duration;

use crate::renderer::TARGET_FORMAT;
use crate::{Gpu, RenderError, Renderer};

/// GPU'nun bir kareyi bitirmesi için beklenecek en uzun süre.
const GPU_TIMEOUT: Duration = Duration::from_secs(60);

type MapResult = Result<(), wgpu::BufferAsyncError>;

/// Okunan karenin piksel biçimi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PixelFormat {
    /// 4 bayt/piksel, sRGB. Testler ve görüntü dışa aktarımı için.
    Rgba,
    /// Y düzlemi + yarım çözünürlüklü UV düzlemi (1,5 bayt/piksel), BT.709 sınırlı aralık.
    Nv12,
}

/// GPU'dan okunan bir düzlem (doku → okuma tamponundaki yeri).
#[derive(Debug)]
struct Plane {
    texture: wgpu::Texture,
    width: u32,
    height: u32,
    /// Bir satırın gerçek bayt sayısı.
    row_bytes: u32,
    /// Okuma tamponundaki satır adımı (256'ya hizalı).
    padded_row: u32,
    /// Okuma tamponundaki başlangıç.
    offset: u64,
}

/// NV12 dönüştürücü: sahne dokusundan Y ve UV düzlemlerini çizer.
#[derive(Debug)]
struct Nv12 {
    pipeline_y: wgpu::RenderPipeline,
    pipeline_uv: wgpu::RenderPipeline,
    bind_group: wgpu::BindGroup,
    y_view: wgpu::TextureView,
    uv_view: wgpu::TextureView,
}

#[derive(Debug)]
struct InFlight {
    slot: usize,
    submission: wgpu::SubmissionIndex,
    mapped: mpsc::Receiver<MapResult>,
}

/// Ekransız render hedefi + kare okuma halkası.
#[derive(Debug)]
pub struct FrameReader {
    view: wgpu::TextureView,
    nv12: Option<Nv12>,
    planes: Vec<Plane>,
    buffers: Vec<wgpu::Buffer>,
    in_flight: VecDeque<InFlight>,
    next_slot: usize,
    /// Sıkı paketlenmiş kare (yeniden kullanılır).
    packed: Vec<u8>,
}

fn align_row(bytes: u32) -> u32 {
    let a = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    bytes.div_ceil(a) * a
}

impl FrameReader {
    /// `slots`: aynı anda yolda olabilecek kare sayısı (3 önerilir).
    pub fn new(gpu: &Gpu, width: u32, height: u32, slots: usize, format: PixelFormat) -> Result<Self, RenderError> {
        gpu.catch(|| Self::build(gpu, width, height, slots, format))
    }

    fn build(gpu: &Gpu, width: u32, height: u32, slots: usize, format: PixelFormat) -> Result<Self, RenderError> {
        let max = gpu.limits.max_texture_dimension_2d;
        if width == 0
            || height == 0
            || width > max
            || height > max
            || !width.is_multiple_of(2)
            || !height.is_multiple_of(2)
        {
            return Err(RenderError::BadSize(width, height, max));
        }
        let device = &gpu.device;
        let texture = |label: &str, w: u32, h: u32, fmt: wgpu::TextureFormat, extra: wgpu::TextureUsages| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: fmt,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC | extra,
                view_formats: &[],
            })
        };

        let scene = texture("sahne", width, height, TARGET_FORMAT, wgpu::TextureUsages::TEXTURE_BINDING);
        let view = scene.create_view(&wgpu::TextureViewDescriptor::default());

        let (planes, nv12) = match format {
            PixelFormat::Rgba => {
                let row_bytes = width * 4;
                let plane =
                    Plane { texture: scene, width, height, row_bytes, padded_row: align_row(row_bytes), offset: 0 };
                (vec![plane], None)
            }
            PixelFormat::Nv12 => {
                let y = texture("Y", width, height, wgpu::TextureFormat::R8Unorm, wgpu::TextureUsages::empty());
                let uv =
                    texture("UV", width / 2, height / 2, wgpu::TextureFormat::Rg8Unorm, wgpu::TextureUsages::empty());
                let converter = Nv12::new(gpu, &view, &y, &uv);
                let padded = align_row(width);
                let planes = vec![
                    Plane { texture: y, width, height, row_bytes: width, padded_row: padded, offset: 0 },
                    Plane {
                        texture: uv,
                        width: width / 2,
                        height: height / 2,
                        row_bytes: width,
                        padded_row: padded,
                        offset: u64::from(padded) * u64::from(height),
                    },
                ];
                (planes, Some(converter))
            }
        };

        let buffer_size: u64 =
            planes.iter().map(|p| p.offset + u64::from(p.padded_row) * u64::from(p.height)).max().unwrap_or(0);
        let buffers = (0..slots.max(1))
            .map(|i| {
                device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some(&format!("okuma {i}")),
                    size: buffer_size,
                    usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                })
            })
            .collect();
        let frame_bytes: usize = planes.iter().map(|p| p.row_bytes as usize * p.height as usize).sum();

        Ok(Self { view, nv12, planes, buffers, in_flight: VecDeque::new(), next_slot: 0, packed: vec![0; frame_bytes] })
    }

    /// Bir karenin bayt sayısı (sıkı paketlenmiş).
    #[must_use]
    pub fn frame_bytes(&self) -> usize {
        self.packed.len()
    }

    /// `t` anını çizer ve okumayı başlatır. Halka doluysa en eski kare
    /// tamamlanıp `sink`'e verilir (kareler her zaman sırayla gelir).
    pub fn push(
        &mut self,
        gpu: &Gpu,
        renderer: &mut Renderer,
        t: f64,
        sink: &mut dyn FnMut(&[u8]) -> Result<(), RenderError>,
    ) -> Result<(), RenderError> {
        if self.in_flight.len() >= self.buffers.len() {
            self.complete_oldest(gpu, sink)?;
        }
        let slot = self.next_slot;
        self.next_slot = (self.next_slot + 1) % self.buffers.len();
        let Some(buffer) = self.buffers.get(slot) else {
            return Err(RenderError::Readback("okuma yuvası yok".into()));
        };

        let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        renderer.render(gpu, &mut encoder, &self.view, t);
        if let Some(nv12) = &self.nv12 {
            nv12.convert(&mut encoder);
        }
        for p in &self.planes {
            encoder.copy_texture_to_buffer(
                wgpu::TexelCopyTextureInfo {
                    texture: &p.texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::TexelCopyBufferInfo {
                    buffer,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: p.offset,
                        bytes_per_row: Some(p.padded_row),
                        rows_per_image: Some(p.height),
                    },
                },
                wgpu::Extent3d { width: p.width, height: p.height, depth_or_array_layers: 1 },
            );
        }
        let submission = gpu.queue.submit([encoder.finish()]);

        let (tx, rx) = mpsc::channel();
        buffer.map_async(wgpu::MapMode::Read, .., move |r| {
            let _ = tx.send(r);
        });
        self.in_flight.push_back(InFlight { slot, submission, mapped: rx });
        Ok(())
    }

    /// Yoldaki bütün kareleri sırayla tamamlar.
    pub fn flush(
        &mut self,
        gpu: &Gpu,
        sink: &mut dyn FnMut(&[u8]) -> Result<(), RenderError>,
    ) -> Result<(), RenderError> {
        while !self.in_flight.is_empty() {
            self.complete_oldest(gpu, sink)?;
        }
        Ok(())
    }

    fn complete_oldest(
        &mut self,
        gpu: &Gpu,
        sink: &mut dyn FnMut(&[u8]) -> Result<(), RenderError>,
    ) -> Result<(), RenderError> {
        let Some(job) = self.in_flight.pop_front() else { return Ok(()) };
        gpu.device
            .poll(wgpu::PollType::Wait { submission_index: Some(job.submission), timeout: Some(GPU_TIMEOUT) })
            .map_err(|e| RenderError::Readback(format!("ekran kartı yanıt vermiyor: {e}")))?;
        if let Some(e) = gpu.take_error() {
            return Err(RenderError::Device(e));
        }
        match job.mapped.recv_timeout(GPU_TIMEOUT) {
            Ok(Ok(())) => {}
            Ok(Err(e)) => return Err(RenderError::Readback(e.to_string())),
            Err(e) => return Err(RenderError::Readback(e.to_string())),
        }
        let Some(buffer) = self.buffers.get(job.slot) else {
            return Err(RenderError::Readback("okuma yuvası yok".into()));
        };

        let result = match buffer.get_mapped_range(..) {
            Err(e) => Err(RenderError::Readback(e.to_string())),
            Ok(data) => {
                // Satır dolgularını atarak düzlemleri art arda paketle.
                let mut out = 0usize;
                for p in &self.planes {
                    let row = p.row_bytes as usize;
                    let start = usize::try_from(p.offset).unwrap_or(usize::MAX);
                    let src = data.get(start..).unwrap_or_default();
                    for line in src.chunks(p.padded_row as usize).take(p.height as usize) {
                        if let (Some(dst), Some(s)) = (self.packed.get_mut(out..out + row), line.get(..row)) {
                            dst.copy_from_slice(s);
                        }
                        out += row;
                    }
                }
                sink(&self.packed)
            }
        };
        buffer.unmap();
        result
    }
}

impl Nv12 {
    fn new(gpu: &Gpu, scene: &wgpu::TextureView, y: &wgpu::Texture, uv: &wgpu::Texture) -> Self {
        let device = &gpu.device;
        let shader = device.create_shader_module(wgpu::include_wgsl!("shaders/nv12.wgsl"));
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("nv12"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            }],
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("nv12"),
            layout: &bgl,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(scene) }],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("nv12"),
            bind_group_layouts: &[Some(&bgl)],
            immediate_size: 0,
        });
        let pipeline = |fs: &str, format: wgpu::TextureFormat| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(fs),
                layout: Some(&layout),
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
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        Self {
            pipeline_y: pipeline("fs_y", wgpu::TextureFormat::R8Unorm),
            pipeline_uv: pipeline("fs_uv", wgpu::TextureFormat::Rg8Unorm),
            bind_group,
            y_view: y.create_view(&wgpu::TextureViewDescriptor::default()),
            uv_view: uv.create_view(&wgpu::TextureViewDescriptor::default()),
        }
    }

    fn convert(&self, encoder: &mut wgpu::CommandEncoder) {
        for (view, pipeline) in [(&self.y_view, &self.pipeline_y), (&self.uv_view, &self.pipeline_uv)] {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &self.bind_group, &[]);
            pass.draw(0..3, 0..1);
        }
    }
}
