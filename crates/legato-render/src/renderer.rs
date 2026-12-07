//! Sahne çizici: notaları bir kez GPU'ya yükler, her karede yalnızca zamanı ve
//! tuş durumlarını günceller.

use bytemuck::{Pod, Zeroable};
use legato_core::keyboard::{self, KeyKind};
use legato_core::{Note, Timeline};
use wgpu::util::DeviceExt;

use crate::bloom::Bloom;
use crate::layout::Layout;
use crate::overlay::Overlay;
use crate::sparks::{self, SparkField, SparkInstance};
use crate::style::{Rgb, lead_in, normalize_light};
use crate::{Gpu, RenderError, Style};

/// Sahnenin renk hedefi biçimi. sRGB: karışım doğrusal uzayda yapılır,
/// okunan baytlar videoya doğrudan uygun sRGB değerleridir.
pub const TARGET_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct Globals {
    screen: [f32; 2],
    time: f32,
    px_per_sec: f32,
    keyboard_y: f32,
    white_w: f32,
    key_h: f32,
    black_h: f32,
    /// Klavye çizgisinin rengi (doğrusal, ışık çarpanı dahil); a = 0 ise çizilmez.
    line_color: [f32; 4],
    /// Nota içi beyazlığı, köşe yuvarlaklığı, buğu, (ayrılmış).
    look: [f32; 4],
    /// Tuş arası boşluk (piksel), 1080p'ye göre ölçek, tuş ışık çarpanı, nota halesi.
    misc: [f32; 4],
    /// Görünen ilk beyaz tuşun A0'dan uzaklığı (beyaz tuş biriminde), (ayrılmış ×3).
    keys: [f32; 4],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct NoteInstance {
    times: [f32; 2],
    xw: [f32; 2],
    color: [f32; 4],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct KeyInstance {
    /// sol, üst, genişlik, yükseklik (piksel)
    rect: [f32; 4],
    info: [u32; 2],
}

const KEY_WHITE: u32 = 0;
const KEY_BLACK: u32 = 1;
const KEY_LINE: u32 = 3;
const KEY_GLOW: u32 = 4;
const KEY_SHADOW: u32 = 5;
const KEY_HAZE: u32 = 6;
const KEY_PLUME: u32 = 7;
const KEY_LANES: u32 = 8;

/// Vuruş anındaki parlamanın ek şiddeti ve sönme hızı (1/sn).
const FLASH_STRENGTH: f32 = 1.5;
const FLASH_DECAY: f64 = 7.0;
/// Son notadan sonra başlık katmanının hesaba kattığı süre.
const OVERLAY_TAIL: f64 = 2.0;

/// Bir eseri çizen GPU sahnesi.
#[derive(Debug)]
pub struct Renderer {
    size: (u32, u32),
    style: Style,
    layout: Layout,
    timeline: Timeline,
    /// Her notanın doğrusal rengi (`timeline.notes()` ile aynı sırada).
    note_colors: Vec<[f32; 4]>,
    background: wgpu::Color,
    line_color: [f32; 4],
    look: [f32; 4],
    misc: [f32; 4],

    /// Sahnenin çizildiği HDR ara doku ve ışıma zinciri.
    hdr_view: wgpu::TextureView,
    bloom: Bloom,
    /// Arka plan görseli ve başlık kartı.
    overlay: Overlay,

    spark_pipeline: wgpu::RenderPipeline,
    spark_buf: wgpu::Buffer,
    spark_field: Option<SparkField>,
    spark_count: u32,

    scene_layout: wgpu::BindGroupLayout,
    globals_buf: wgpu::Buffer,
    keys_buf: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    note_pipeline: wgpu::RenderPipeline,
    key_pipeline: wgpu::RenderPipeline,
    note_buf: wgpu::Buffer,
    key_buf: wgpu::Buffer,
    key_count: u32,

    /// Her karede yeniden kullanılan tuş durumu (bellek ayırma yok).
    key_states: Box<[[f32; 4]; 128]>,
}

impl Renderer {
    /// Sahneyi kurar. `width`×`height` hedef çözünürlüktür. Yalnızca arka plan
    /// görseli açılamazsa hata döner.
    /// GPU kurulum hataları (ör. bir sürücünün derleyemediği gölgelendirici) panik
    /// yerine hata olarak döner.
    pub fn new(gpu: &Gpu, timeline: &Timeline, style: &Style, width: u32, height: u32) -> Result<Self, RenderError> {
        gpu.catch(|| Self::build(gpu, timeline, style, width, height))
    }

    fn build(gpu: &Gpu, timeline: &Timeline, style: &Style, width: u32, height: u32) -> Result<Self, RenderError> {
        let device = &gpu.device;
        let size = (width.max(1), height.max(1));
        let layout = layout_for(size, style, timeline);

        // --- Nota örnekleri: bir kez yüklenir (görünüm değişince yerinde güncellenir).
        let (note_colors, notes) = note_data(timeline, style, &layout);
        let note_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("notalar"),
            contents: bytemuck::cast_slice(&notes),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });
        let keys = key_data(&layout);
        let key_count = keys.len() as u32;
        let key_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("tuşlar"),
            contents: bytemuck::cast_slice(&keys),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });

        // --- Ortak uniform'lar.
        let globals_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("globals"),
            size: std::mem::size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let keys_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("tuş durumları"),
            size: std::mem::size_of::<[[f32; 4]; 128]>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let uniform_entry = |binding: u32| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let scene_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("sahne"),
            entries: &[uniform_entry(0), uniform_entry(1)],
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("sahne"),
            layout: &scene_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: globals_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: keys_buf.as_entire_binding() },
            ],
        });

        // --- Boru hatları.
        let shader = device.create_shader_module(wgpu::include_wgsl!("shaders/scene.wgsl"));
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("sahne"),
            bind_group_layouts: &[Some(&scene_layout)],
            immediate_size: 0,
        });
        let note_attrs = wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Float32x4];
        let key_attrs = wgpu::vertex_attr_array![0 => Float32x4, 1 => Uint32x2];
        let spark_attrs = wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4];
        let premultiplied = wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING;

        let pipeline = |label: &str, vs: &str, fs: &str, stride: usize, attrs: &[wgpu::VertexAttribute]| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(vs),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: stride as u64,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: attrs,
                    })],
                },
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleStrip,
                    ..Default::default()
                },
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fs),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: gpu.hdr_format,
                        blend: Some(premultiplied),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let note_pipeline = pipeline("notalar", "vs_note", "fs_note", std::mem::size_of::<NoteInstance>(), &note_attrs);
        let key_pipeline = pipeline("klavye", "vs_key", "fs_key", std::mem::size_of::<KeyInstance>(), &key_attrs);
        let spark_pipeline =
            pipeline("parçacıklar", "vs_spark", "fs_spark", std::mem::size_of::<SparkInstance>(), &spark_attrs);
        // Parçacık tamponu en kötü duruma göre baştan ayrılır; render sırasında büyümez.
        let spark_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("parçacıklar"),
            size: (std::mem::size_of::<SparkInstance>() * sparks::CAPACITY) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        // --- HDR ara doku ve ışıma.
        let hdr = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("HDR sahne"),
            size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: gpu.hdr_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let hdr_view = hdr.create_view(&wgpu::TextureViewDescriptor::default());
        let bloom = Bloom::new(gpu, &hdr_view, size, TARGET_FORMAT, style.bloom.max(0.0));
        let mut overlay = overlay_for(gpu, &scene_layout, size, style, timeline)?;
        overlay.set_labels(gpu, style.key_labels.then_some(&layout));

        Ok(Self {
            size,
            style: style.clone(),
            layout,
            timeline: timeline.clone(),
            note_colors,
            background: background(style),
            line_color: line_color(style),
            look: look(style),
            misc: misc(style, &layout),
            hdr_view,
            bloom,
            overlay,
            spark_pipeline,
            spark_buf,
            spark_field: spark_field(style),
            spark_count: 0,
            scene_layout,
            globals_buf,
            keys_buf,
            bind_group,
            note_pipeline,
            key_pipeline,
            note_buf,
            key_buf,
            key_count,
            key_states: Box::new([[0.0; 4]; 128]),
        })
    }

    #[must_use]
    pub fn layout(&self) -> &Layout {
        &self.layout
    }

    /// Görünümü değiştirir. Boru hatları, dokular ve ışıma zinciri yeniden
    /// kurulmaz: yalnızca nota/tuş verisi ve ışık değerleri güncellenir (ayar
    /// sürgüsü sürüklenirken önizleme takılmaz). Arka plan görseli ya da başlık
    /// değiştiyse yalnızca o katman yeniden hazırlanır.
    pub fn restyle(&mut self, gpu: &Gpu, style: &Style) -> Result<(), RenderError> {
        gpu.catch(|| self.apply_style(gpu, style))
    }

    fn apply_style(&mut self, gpu: &Gpu, style: &Style) -> Result<(), RenderError> {
        let old = &self.style;
        // Başlığın vurgu rengi ilk el rengidir; başlık yoksa renk değişimi katmanı etkilemez.
        let has_title = style.title.as_ref().is_some_and(crate::style::TitleCard::is_visible);
        let overlay_changed = style.background_image != old.background_image
            || style.title != old.title
            || (has_title && style.hand_colors.first() != old.hand_colors.first())
            || (lead_in(style) - lead_in(old)).abs() > 1e-9;
        if overlay_changed {
            self.overlay = overlay_for(gpu, &self.scene_layout, self.size, style, &self.timeline)?;
        }
        let layout = layout_for(self.size, style, &self.timeline);
        if overlay_changed || layout != self.layout || style.key_labels != old.key_labels {
            self.overlay.set_labels(gpu, style.key_labels.then_some(&layout));
        }
        if style.sparks != old.sparks || style.line_color != old.line_color {
            self.spark_field = spark_field(style);
        }
        if layout != self.layout {
            gpu.queue.write_buffer(&self.key_buf, 0, bytemuck::cast_slice(&key_data(&layout)));
        }
        let (note_colors, notes) = note_data(&self.timeline, style, &layout);
        gpu.queue.write_buffer(&self.note_buf, 0, bytemuck::cast_slice(&notes));
        self.bloom.set_intensity(gpu, style.bloom.max(0.0));

        self.note_colors = note_colors;
        self.layout = layout;
        self.background = background(style);
        self.line_color = line_color(style);
        self.look = look(style);
        self.misc = misc(style, &layout);
        self.style = style.clone();
        Ok(())
    }

    /// `t` anını (eser zamanı, saniye) `target` üzerine çizen komutları kaydeder.
    pub fn render(&mut self, gpu: &Gpu, encoder: &mut wgpu::CommandEncoder, target: &wgpu::TextureView, t: f64) {
        let l = self.layout;
        let globals = Globals {
            screen: [l.width, l.height],
            time: t as f32,
            px_per_sec: l.px_per_sec,
            keyboard_y: l.keyboard_y,
            white_w: l.white_w,
            key_h: l.key_h,
            black_h: l.black_h,
            line_color: self.line_color,
            look: self.look,
            misc: self.misc,
            keys: [l.first_white, 0.0, 0.0, 0.0],
        };
        gpu.queue.write_buffer(&self.globals_buf, 0, bytemuck::bytes_of(&globals));

        // Ekranda görünebilecek notalar: şimdiden, notanın ekranın üstüne ulaştığı ana kadar.
        let lookahead = f64::from(l.keyboard_y / l.px_per_sec) + 0.05;
        let range = self.timeline.visible_range(t, t + lookahead);

        // Basılı tuşlar: şu an çalan notalar (aynı perdede sonraki nota öne geçer).
        // w = 1 + vuruş parlaması (nota başladığında güçlü, hızla söner).
        self.key_states.fill([0.0; 4]);
        let notes: &[Note] = self.timeline.notes();
        for (n, color) in notes
            .get(range.clone())
            .unwrap_or_default()
            .iter()
            .zip(self.note_colors.get(range.clone()).unwrap_or_default())
        {
            if n.start <= t
                && t < n.end
                && let Some(slot) = self.key_states.get_mut(usize::from(n.pitch))
            {
                let flash = FLASH_STRENGTH * (-(t - n.start) * FLASH_DECAY).exp() as f32;
                *slot = [color[0], color[1], color[2], 1.0 + flash];
            }
        }
        gpu.queue.write_buffer(&self.keys_buf, 0, bytemuck::cast_slice(self.key_states.as_slice()));

        // Parçacıklar: zamanın saf fonksiyonu; yalnızca bu karede yaşayanlar yüklenir.
        self.spark_count = 0;
        if let Some(field) = &mut self.spark_field {
            let sparks = field.fill(t, &self.timeline, &self.note_colors, &self.layout);
            if !sparks.is_empty() {
                gpu.queue.write_buffer(&self.spark_buf, 0, bytemuck::cast_slice(sparks));
                self.spark_count = sparks.len() as u32;
            }
        }

        self.overlay.update(gpu, t);
        self.draw_scene(encoder, range);
        self.bloom.run(encoder, target);
    }

    /// Notaları ve klavyeyi HDR ara dokuya çizer.
    fn draw_scene(&self, encoder: &mut wgpu::CommandEncoder, range: std::ops::Range<usize>) {
        let notes = self.timeline.notes();
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: None,
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &self.hdr_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(self.background), store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_bind_group(0, &self.bind_group, &[]);
        self.overlay.draw_background(&mut pass);

        // 3B yol çizgileri notaların altında (tuş tamponunun ilk örneği).
        pass.set_pipeline(&self.key_pipeline);
        pass.set_vertex_buffer(0, self.key_buf.slice(..));
        pass.draw(0..4, 0..1);

        // Notalar: görünür aralık, tampon diliminden (her arka uçta çalışır).
        if !range.is_empty() && !notes.is_empty() {
            let stride = std::mem::size_of::<NoteInstance>() as u64;
            let (a, b) = (range.start as u64 * stride, range.end as u64 * stride);
            pass.set_pipeline(&self.note_pipeline);
            pass.set_vertex_buffer(0, self.note_buf.slice(a..b));
            pass.draw(0..4, 0..(range.end - range.start) as u32);
        }

        // Klavye notaların üstüne çizilir; klavyeye ulaşmış notaları örter.
        pass.set_pipeline(&self.key_pipeline);
        pass.set_vertex_buffer(0, self.key_buf.slice(..));
        pass.draw(0..4, 1..self.key_count);
        self.overlay.draw_labels(&mut pass);

        if self.spark_count > 0 {
            pass.set_pipeline(&self.spark_pipeline);
            pass.set_vertex_buffer(0, self.spark_buf.slice(..));
            pass.draw(0..4, 0..self.spark_count);
        }

        self.overlay.draw_title(&mut pass);
    }
}

/// Notaların doğrusal renkleri ve GPU örnekleri. Renkler (iz, kanal) gruplarına
/// sırayla el renklerinden atanır; nota rengi ışık çarpanıyla HDR'a taşınır.
fn note_data(timeline: &Timeline, style: &Style, layout: &Layout) -> (Vec<[f32; 4]>, Vec<NoteInstance>) {
    let mut groups: Vec<(u16, u8)> = timeline.notes().iter().map(|n| (n.track, n.channel)).collect();
    groups.sort_unstable();
    groups.dedup();
    let palette: Vec<[f32; 4]> = style.hand_colors.iter().map(|c| c.to_linear()).collect();
    let colors: Vec<[f32; 4]> = timeline
        .notes()
        .iter()
        .map(|n| {
            let group = groups.binary_search(&(n.track, n.channel)).unwrap_or(0);
            let base = palette.get(group % palette.len().max(1)).copied().unwrap_or([1.0, 1.0, 1.0, 1.0]);
            // Rengin tonu korunur, parlaklığı eşitlenir: koyu bir renk seçilse de nota aynı güçte ışır.
            let base = normalize_light(base);
            // Vuruş gücü parlaklığı hafifçe etkiler.
            let k = 0.72 + 0.28 * f32::from(n.velocity) / 127.0;
            [base[0] * k, base[1] * k, base[2] * k, 1.0]
        })
        .collect();
    let e = style.note_emission.max(0.0);
    let instances: Vec<NoteInstance> = timeline
        .notes()
        .iter()
        .zip(&colors)
        .map(|(n, &c)| {
            let (x, w) = layout.note_column(n.pitch);
            NoteInstance {
                times: [n.start as f32, n.end as f32],
                xw: [x, w],
                color: [c[0] * e, c[1] * e, c[2] * e, 1.0],
            }
        })
        .collect();
    // Boş tampon oluşturulamaz; en az bir öğe.
    let instances = if instances.is_empty() { vec![NoteInstance::zeroed()] } else { instances };
    (colors, instances)
}

/// Klavye örnekleri (çizim sırası önemli): beyazlar, siyah tuş gölgeleri, siyahlar,
/// buğu, parlak çizgi ve en son çarpma ışıkları (toplamsal). Tuşlar tam piksellere oturur.
fn key_data(layout: &Layout) -> Vec<KeyInstance> {
    let ky = layout.keyboard_y;
    let ww = layout.white_w;
    let mut keys: Vec<KeyInstance> = Vec::with_capacity(3 * 88 + 4);
    // İlk örnek: 3B yol çizgileri; notalardan önce, ayrı çizilir (bkz. draw_scene).
    keys.push(KeyInstance { rect: [0.0, 0.0, layout.width, ky], info: [KEY_LANES, 0] });
    for k in keyboard::all_keys().filter(|k| k.kind == KeyKind::White) {
        let (x, w) = layout.key_span(&k);
        keys.push(KeyInstance { rect: [x, ky, w, layout.key_h], info: [KEY_WHITE, u32::from(k.pitch)] });
    }
    for k in keyboard::all_keys().filter(|k| k.kind == KeyKind::Black) {
        // Işık sol üstten: gölge biraz sağa ve aşağı düşer.
        let (x, w) = layout.key_span(&k);
        keys.push(KeyInstance {
            rect: [x + w * 0.12, ky, w * 1.35, layout.black_h + layout.key_h * 0.07],
            info: [KEY_SHADOW, u32::from(k.pitch)],
        });
    }
    for k in keyboard::all_keys().filter(|k| k.kind == KeyKind::Black) {
        let (x, w) = layout.key_span(&k);
        keys.push(KeyInstance { rect: [x, ky, w, layout.black_h], info: [KEY_BLACK, u32::from(k.pitch)] });
    }
    let haze_h = ky * 0.32;
    keys.push(KeyInstance { rect: [0.0, ky - haze_h, layout.width, haze_h + 1.0], info: [KEY_HAZE, 0] });
    // Basılı tuşların üstündeki ışık sütunları (buğunun canlandığı yerler).
    let plume_h = ky * 0.3;
    for k in keyboard::all_keys() {
        let (x, w) = layout.key_span(&k);
        let cx = x + w * 0.5;
        keys.push(KeyInstance {
            rect: [cx - ww * 2.0, ky - plume_h, ww * 4.0, plume_h + 1.0],
            info: [KEY_PLUME, u32::from(k.pitch)],
        });
    }
    let line_h = (120.0 * layout.scale).max(16.0);
    keys.push(KeyInstance { rect: [0.0, ky - line_h * 0.5, layout.width, line_h], info: [KEY_LINE, 0] });
    for k in keyboard::all_keys() {
        let (gw, gh) = (ww * 3.0, ww * 3.0);
        let (x, w) = layout.key_span(&k);
        let cx = x + w * 0.5;
        // Işığın merkezi (uv.y = 0.65) klavye çizgisine denk gelir.
        keys.push(KeyInstance { rect: [cx - gw * 0.5, ky - gh * 0.65, gw, gh], info: [KEY_GLOW, u32::from(k.pitch)] });
    }
    // Klavyenin görünmeyen bölümündeki tuşlar sıfır boyutlu kalır (örnek sayısı hep aynı;
    // tampon görünüm değişince yerinde güncellenir).
    for k in &mut keys {
        let [kind, pitch] = k.info;
        let per_key = matches!(kind, KEY_WHITE | KEY_BLACK | KEY_SHADOW | KEY_PLUME | KEY_GLOW);
        if per_key && !layout.shows(pitch as u8) {
            k.rect = [0.0; 4];
        }
    }
    keys
}

/// Videonun boyutuna ve ayara göre klavyenin tamamını ya da çalınan bölümünü gösteren yerleşim.
fn layout_for(size: (u32, u32), style: &Style, timeline: &Timeline) -> Layout {
    if style.key_range.fits_played(size.0, size.1) {
        let keys = crate::layout::played_keys(timeline.notes().iter().map(|n| n.pitch));
        Layout::with_keys(size.0, size.1, style, keys)
    } else {
        Layout::new(size.0, size.1, style)
    }
}

fn background(style: &Style) -> wgpu::Color {
    let bg = style.background.to_linear();
    wgpu::Color { r: f64::from(bg[0]), g: f64::from(bg[1]), b: f64::from(bg[2]), a: 1.0 }
}

fn line_color(style: &Style) -> [f32; 4] {
    style.line_color.map_or([0.0; 4], |c| {
        let l = normalize_light(c.to_linear());
        [l[0] * 1.25, l[1] * 1.25, l[2] * 1.25, 1.0]
    })
}

fn look(style: &Style) -> [f32; 4] {
    [
        style.note_core.clamp(0.0, 1.0),
        style.note_roundness.clamp(0.0, 0.5),
        style.haze.clamp(0.0, 4.0) * if style.line_color.is_some() { 1.0 } else { 0.0 },
        style.perspective.clamp(0.0, 4.0),
    ]
}

fn misc(style: &Style, layout: &Layout) -> [f32; 4] {
    [layout.gap, layout.scale, style.key_emission.max(0.0), style.note_glow.clamp(0.0, 3.0)]
}

/// Işık tozu; vurgu rengi ayarda verilmemişse klavye çizgisinin rengidir.
fn spark_field(style: &Style) -> Option<SparkField> {
    let accent = style.line_color.map_or([1.0, 1.0, 1.0, 1.0], |c| normalize_light(c.to_linear()));
    style.sparks.map(|cfg| SparkField::new(cfg, accent))
}

/// Arka plan görseli ve başlık kartı katmanı. Başlığın alt satırı ilk el renginde (vurgu).
fn overlay_for(
    gpu: &Gpu,
    scene_layout: &wgpu::BindGroupLayout,
    size: (u32, u32),
    style: &Style,
    timeline: &Timeline,
) -> Result<Overlay, RenderError> {
    let accent = style.hand_colors.first().copied().unwrap_or(Rgb(0xE9, 0xCC, 0xFB));
    Overlay::new(
        gpu,
        scene_layout,
        size,
        style.background_image.as_ref(),
        style.title.as_ref(),
        accent,
        (-lead_in(style), timeline.duration() + OVERLAY_TAIL),
    )
}
