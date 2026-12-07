//! Canlı önizleme: render motoru, arayüzle aynı GPU cihazında bir dokuya çizer;
//! egui bu dokuyu kopyalamadan gösterir.

use eframe::egui;
use eframe::egui_wgpu::RenderState;
use eframe::wgpu;
use legato_core::Timeline;
use legato_render::{Gpu, RenderError, Renderer, Style, TARGET_FORMAT};

#[derive(Debug)]
pub struct Preview {
    renderer: Renderer,
    view: wgpu::TextureView,
    pub texture_id: egui::TextureId,
    /// Son çizilen an; aynı an tekrar çizilmez (GPU boşa çalışmaz).
    last_time: Option<f64>,
}

impl Preview {
    pub fn new(
        gpu: &Gpu,
        render_state: &RenderState,
        timeline: &Timeline,
        style: &Style,
        size: (u32, u32),
    ) -> Result<Self, RenderError> {
        let renderer = Renderer::new(gpu, timeline, style, size.0, size.1)?;

        // egui kayıtlı dokulardaki değerleri gama kodlu kabul eder. Sahne sRGB
        // dokuya yazılır; egui'ye aynı dokunun sRGB *olmayan* görünümü verilir ki
        // değerler ikinci kez doğrusala çevrilmesin (yoksa önizleme videodan koyu
        // görünür). Bu yeniden yorumlamayı desteklemeyen eski OpenGL'de sRGB görünüm kalır.
        let reinterpret =
            render_state.adapter.get_downlevel_capabilities().flags.contains(wgpu::DownlevelFlags::VIEW_FORMATS);
        let raw_format = wgpu::TextureFormat::Rgba8Unorm;
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("önizleme"),
            size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: TARGET_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: if reinterpret { &[wgpu::TextureFormat::Rgba8Unorm] } else { &[] },
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let display_view = if reinterpret {
            texture.create_view(&wgpu::TextureViewDescriptor { format: Some(raw_format), ..Default::default() })
        } else {
            view.clone()
        };
        let texture_id =
            render_state.renderer.write().register_native_texture(&gpu.device, &display_view, wgpu::FilterMode::Linear);
        Ok(Self { renderer, view, texture_id, last_time: None })
    }

    /// Görünümü yerinde değiştirir (önizleme yeniden kurulmaz).
    pub fn restyle(&mut self, gpu: &Gpu, style: &Style) -> Result<(), RenderError> {
        self.renderer.restyle(gpu, style)?;
        self.last_time = None;
        Ok(())
    }

    /// `t` anını çizer (değişmediyse hiçbir şey yapmaz).
    pub fn render(&mut self, gpu: &Gpu, t: f64) {
        if self.last_time == Some(t) {
            return;
        }
        self.last_time = Some(t);
        let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        self.renderer.render(gpu, &mut encoder, &self.view, t);
        gpu.queue.submit([encoder.finish()]);
    }

    /// egui'deki doku kaydını siler.
    pub fn release(self, render_state: &RenderState) {
        render_state.renderer.write().free_texture(&self.texture_id);
    }
}
