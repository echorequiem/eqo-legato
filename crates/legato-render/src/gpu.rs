//! Ekran kartı bağlamı: uygun arka ucu seçer, olmazsa OpenGL'e düşer.

use std::sync::{Arc, Mutex};

use crate::RenderError;

/// Ekran kartı bağlantısı (cihaz + komut kuyruğu).
#[derive(Debug)]
pub struct Gpu {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub info: wgpu::AdapterInfo,
    pub limits: wgpu::Limits,
    /// Sahnenin çizildiği ara doku biçimi: mümkünse 16 bit kayan nokta (HDR),
    /// değilse (bazı eski OpenGL sürücüleri) 8 bit.
    pub hdr_format: wgpu::TextureFormat,
    /// Yakalanmamış son GPU hatası. wgpu'nun varsayılanı bu durumda programı
    /// çökertmektir; Eqo Legato hatayı saklar ve anlaşılır bir hata olarak döndürür.
    last_error: Arc<Mutex<Option<String>>>,
}

impl Gpu {
    /// `f` çalışırken oluşan GPU doğrulama / bellek hatalarını yakalar ve
    /// panik yerine [`RenderError`] olarak döndürür (boru hattı, doku kurulumu).
    pub fn catch<T>(&self, f: impl FnOnce() -> Result<T, RenderError>) -> Result<T, RenderError> {
        let oom = self.device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let validation = self.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let result = f();
        let v = pollster::block_on(validation.pop());
        let o = pollster::block_on(oom.pop());
        match (v.or(o), result) {
            (Some(e), _) => Err(RenderError::Device(e.to_string())),
            (None, r) => r,
        }
    }

    /// Kare çizimi sırasında oluşmuş yakalanmamış GPU hatasını alır (bir kez).
    pub fn take_error(&self) -> Option<String> {
        self.last_error.lock().ok().and_then(|mut e| e.take())
    }
    /// Pencere olmadan (video çıktısı için) bir ekran kartı açar.
    ///
    /// Sıra: Windows'ta DX12 → Vulkan → OpenGL; diğerlerinde Vulkan/Metal →
    /// OpenGL. Her arka uç seçilmeden önce küçük bir kare çizip okuyarak
    /// sınanır; çalışmayan atlanır. `EQO_LEGATO_BACKEND` (`dx12`, `vulkan`, `gl`)
    /// ile zorlanabilir.
    pub fn headless() -> Result<Self, RenderError> {
        let forced = std::env::var("EQO_LEGATO_BACKEND").ok().map(|s| s.to_ascii_lowercase());
        let attempts: Vec<wgpu::Backends> = match forced.as_deref() {
            Some("dx12") => vec![wgpu::Backends::DX12],
            Some("vulkan") => vec![wgpu::Backends::VULKAN],
            Some("gl") => vec![wgpu::Backends::GL],
            _ if cfg!(windows) => vec![wgpu::Backends::DX12, wgpu::Backends::VULKAN, wgpu::Backends::GL],
            _ => vec![wgpu::Backends::PRIMARY, wgpu::Backends::GL],
        };

        let mut errors = Vec::new();
        for backends in attempts {
            match Self::try_open(backends).and_then(|gpu| gpu.smoke_test().map(|()| gpu)) {
                Ok(gpu) => return Ok(gpu),
                Err(e) => errors.push(format!("{backends:?}: {e}")),
            }
        }
        Err(RenderError::NoAdapter(errors.join("; ")))
    }

    fn try_open(backends: wgpu::Backends) -> Result<Self, RenderError> {
        let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
        desc.backends = backends;
        // Hata ayıklama / doğrulama katmanları kapalı: bazı eski sürücüler bu
        // eklentileri bildirip fonksiyonlarını sağlamıyor ve çöküyor.
        desc.flags = if std::env::var_os("EQO_LEGATO_GPU_DEBUG").is_some() {
            wgpu::InstanceFlags::debugging()
        } else {
            wgpu::InstanceFlags::empty()
        };
        let instance = wgpu::Instance::new(desc);

        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: false,
            compatible_surface: None,
            ..Default::default()
        }))
        .map_err(|e| RenderError::NoAdapter(e.to_string()))?;

        let limits = Self::required_limits(&adapter);
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("eqo-legato"),
            required_features: wgpu::Features::empty(),
            required_limits: limits,
            ..Default::default()
        }))
        .map_err(|e| RenderError::Device(e.to_string()))?;

        Ok(Self::from_device(&adapter, device, queue))
    }

    /// İstenecek cihaz sınırları: en düşük ortak sınırlar (eski kartlarda da
    /// açılır), doku boyutu için kartın gerçek sınırı (4K için 8192 gerekir).
    #[must_use]
    pub fn required_limits(adapter: &wgpu::Adapter) -> wgpu::Limits {
        let supported = adapter.limits();
        wgpu::Limits {
            max_texture_dimension_2d: supported.max_texture_dimension_2d,
            max_buffer_size: supported.max_buffer_size,
            ..wgpu::Limits::downlevel_webgl2_defaults()
        }
    }

    /// Başka bir bileşenin (ör. arayüz penceresi) açtığı cihazı paylaşır.
    /// Önizleme böylece arayüzle aynı cihazda, kopyasız çizilir.
    #[must_use]
    pub fn from_device(adapter: &wgpu::Adapter, device: wgpu::Device, queue: wgpu::Queue) -> Self {
        let hdr = adapter.get_texture_format_features(wgpu::TextureFormat::Rgba16Float);
        let hdr_ok =
            hdr.allowed_usages.contains(wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING)
                && hdr
                    .flags
                    .contains(wgpu::TextureFormatFeatureFlags::FILTERABLE | wgpu::TextureFormatFeatureFlags::BLENDABLE);
        let hdr_format = if hdr_ok { wgpu::TextureFormat::Rgba16Float } else { wgpu::TextureFormat::Rgba8Unorm };
        let limits = device.limits();
        let last_error = Arc::new(Mutex::new(None));
        let sink = Arc::clone(&last_error);
        device.on_uncaptured_error(Arc::new(move |e: wgpu::Error| {
            let text = e.to_string();
            eprintln!("GPU hatası: {text}");
            if let Ok(mut slot) = sink.lock() {
                slot.get_or_insert(text);
            }
        }));
        Self { device, queue, info: adapter.get_info(), limits, hdr_format, last_error }
    }

    /// Windows'ta DX12'yi, diğerlerinde Vulkan/Metal'i öne alan bağdaştırıcı sırası.
    /// Pencereli uygulama da aynı tercihi kullanır.
    #[must_use]
    pub fn backend_rank(backend: wgpu::Backend) -> u8 {
        match backend {
            wgpu::Backend::Dx12 if cfg!(windows) => 0,
            wgpu::Backend::Vulkan | wgpu::Backend::Metal => 1,
            wgpu::Backend::Dx12 => 2,
            wgpu::Backend::Gl => 3,
            _ => 4,
        }
    }

    /// Küçük bir dokuyu temizleyip geri okuyarak cihazın uçtan uca çalıştığını doğrular.
    fn smoke_test(&self) -> Result<(), RenderError> {
        const SIZE: u32 = 64; // 64 × 4 bayt = 256: satır hizalaması gerekmez
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width: SIZE, height: SIZE, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: crate::TARGET_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(SIZE * SIZE * 4),
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        drop(encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: None,
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::WHITE), store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        }));
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(SIZE * 4),
                    rows_per_image: Some(SIZE),
                },
            },
            wgpu::Extent3d { width: SIZE, height: SIZE, depth_or_array_layers: 1 },
        );
        let submission = self.queue.submit([encoder.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        buffer.map_async(wgpu::MapMode::Read, .., move |r| {
            let _ = tx.send(r);
        });
        self.device
            .poll(wgpu::PollType::Wait {
                submission_index: Some(submission),
                timeout: Some(std::time::Duration::from_secs(10)),
            })
            .map_err(|e| RenderError::Device(e.to_string()))?;
        rx.recv_timeout(std::time::Duration::from_secs(10))
            .map_err(|e| RenderError::Device(e.to_string()))?
            .map_err(|e| RenderError::Device(e.to_string()))?;
        let ok = buffer
            .get_mapped_range(..)
            .map(|data| data.iter().all(|&b| b == 255))
            .map_err(|e| RenderError::Device(e.to_string()))?;
        buffer.unmap();
        if ok { Ok(()) } else { Err(RenderError::Device("deneme karesi yanlış okundu".into())) }
    }

    /// Kullanıcıya gösterilecek kısa açıklama: "AMD Radeon R5 (Dx12)".
    #[must_use]
    pub fn describe(&self) -> String {
        format!("{} ({:?})", self.info.name, self.info.backend)
    }
}
