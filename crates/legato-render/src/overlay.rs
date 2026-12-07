//! Arka plan görseli ve başlık kartı.
//!
//! İkisi de render başlamadan önce **bir kez** hazırlanır (görsel ölçeklenip
//! bulanıklaştırılır, yazı Montserrat ile rasterleştirilir) ve GPU'ya yüklenir.
//! Her karede yalnızca başlığın saydamlığı ve arka planın yakınlaşması
//! güncellenir (birkaç baytlık uniform).

use std::path::Path;

use ab_glyph::{Font, FontRef, PxScale, ScaleFont, VariableFont, point};
use bytemuck::{Pod, Zeroable};
use image::RgbaImage;
use wgpu::util::DeviceExt;

use crate::layout::Layout;
use crate::style::{
    BackgroundImage, Rgb, TITLE_FADE_IN, TITLE_FADE_OUT, TITLE_HOLD, TitleAlign, TitleCard, TitleTemplate,
};
use crate::{Gpu, RenderError};

/// Montserrat (markanın tek yazı tipi), değişken kalınlıklı: başlık ince (300), diğerleri normal (400).
const FONT_REGULAR: &[u8] = include_bytes!("../../../assets/fonts/Montserrat-Variable.ttf");
const FONT_ITALIC: &[u8] = include_bytes!("../../../assets/fonts/Montserrat-Italic-Variable.ttf");

/// Değişken yazı tipini istenen kalınlıkta açar.
fn font_at(data: &[u8], weight: f32) -> Result<FontRef<'_>, RenderError> {
    let mut f = FontRef::try_from_slice(data).map_err(|e| RenderError::Asset(e.to_string()))?;
    f.set_variation(b"wght", weight);
    Ok(f)
}

/// Başlık yazısının rengi: sıcak krem (koyu ve renkli zeminlerde okunur).
const TITLE_COLOR: Rgb = Rgb(0xF5, 0xEA, 0xCF);

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct SpriteUniform {
    rect: [f32; 4],
    tint: [f32; 4],
    /// x: vinyet şiddeti
    params: [f32; 4],
}

/// GPU'ya yüklenmiş bir doku ve çizim konumu.
#[derive(Debug)]
struct Sprite {
    bind_group: wgpu::BindGroup,
    uniform: wgpu::Buffer,
    data: SpriteUniform,
}

/// Başlık kartının zamanlaması (eser zamanı, saniye) ve dinlenme konumu.
#[derive(Debug, Clone, Copy)]
struct TitleTiming {
    fade_in_start: f64,
    fade_out_start: f64,
    /// Durağan konumdaki üst kenar (piksel) ve kalkış mesafesi.
    rest_y: f32,
    lift: f32,
}

/// Arka planın video boyunca yavaş yakınlaşması.
#[derive(Debug, Clone, Copy)]
struct Zoom {
    amount: f32,
    start: f64,
    end: f64,
    size: (f32, f32),
}

#[derive(Debug)]
pub struct Overlay {
    pipeline: wgpu::RenderPipeline,
    sprite_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    background: Option<(Sprite, Option<Zoom>)>,
    title: Option<(Sprite, TitleTiming)>,
    /// Beyaz tuşların üstündeki oktav adları (C1–C8); klavyeden sonra çizilir.
    labels: Option<Sprite>,
}

impl Overlay {
    /// `scene_layout`: sahnenin grup 0 düzeni (ekran boyutu için).
    /// `start`/`end`: videonun başladığı ve bittiği eser zamanı.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        gpu: &Gpu,
        scene_layout: &wgpu::BindGroupLayout,
        size: (u32, u32),
        background: Option<&BackgroundImage>,
        title: Option<&TitleCard>,
        title_accent: Rgb,
        (start, end): (f64, f64),
    ) -> Result<Self, RenderError> {
        let device = &gpu.device;
        let shader = device.create_shader_module(wgpu::include_wgsl!("shaders/sprite.wgsl"));
        let sprite_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("sprite"),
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
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("sprite"),
            bind_group_layouts: &[Some(scene_layout), Some(&sprite_layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("sprite"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_sprite"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleStrip, ..Default::default() },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_sprite"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: gpu.hdr_format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("sprite"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let upload = |img: &RgbaImage, data: SpriteUniform| -> Sprite {
            upload_sprite(gpu, &sprite_layout, &sampler, img, data)
        };

        let (w, h) = (size.0 as f32, size.1 as f32);
        let max_tex = gpu.limits.max_texture_dimension_2d;

        let background = match background {
            Some(bg) => {
                let zoom = bg.zoom.clamp(0.0, 0.5);
                // Yakınlaşınca bulanıklaşmasın diye görsel en büyük haliyle hazırlanır.
                let prep = ((w * (1.0 + zoom)) as u32, (h * (1.0 + zoom)) as u32);
                let img = prepare_background(&bg.path, prep, bg.blur, max_tex)?;
                // Parlaklık algısal ölçekte verilir; doğrusal çarpana çevrilir (0.4 → %13).
                let b = bg.brightness.clamp(0.0, 2.0).powf(2.2);
                let data = SpriteUniform {
                    rect: [0.0, 0.0, w, h],
                    tint: [b, b, b, 1.0],
                    params: [bg.vignette.clamp(0.0, 1.0), 0.0, 0.0, 0.0],
                };
                let z = (zoom > 0.0 && end > start).then_some(Zoom { amount: zoom, start, end, size: (w, h) });
                Some((upload(&img, data), z))
            }
            None => None,
        };

        let title = match title {
            Some(card) if card.is_visible() => {
                let img = rasterize_title(card, title_accent, (w, h))?;
                let (tw, th) = (img.width() as f32, img.height() as f32);
                // Notaların düştüğü alanın ortasına yakın, dikeyde %42.
                let x = match card.align {
                    TitleAlign::Center => (w - tw) * 0.5,
                    TitleAlign::Left => w * 0.055,
                    TitleAlign::Right => w * (1.0 - 0.055) - tw,
                };
                let rest_y = (h * 0.42 - th * 0.5).max(0.0);
                let rect = [x, rest_y, tw, th];
                // Hafifçe 1'in üstünde: yazı çok az ışır.
                let data = SpriteUniform { rect, tint: [1.08, 1.08, 1.08, 0.0], params: [0.0; 4] };
                // Başlık videonun başında tek başına görünür ve notalar ekrana girmeden
                // tamamen söner (bkz. `style::lead_in`): yazı ile notalar asla üst üste gelmez.
                let timing = TitleTiming {
                    fade_in_start: start,
                    fade_out_start: start + TITLE_FADE_IN + TITLE_HOLD,
                    rest_y,
                    lift: h * 0.045,
                };
                Some((upload(&img, data), timing))
            }
            _ => None,
        };

        Ok(Self { pipeline, sprite_layout, sampler, background, title, labels: None })
    }

    /// Tuş adlarını (C1–C8) yeniden hazırlar; `None` ise kaldırır.
    pub fn set_labels(&mut self, gpu: &Gpu, layout: Option<&Layout>) {
        self.labels = layout.and_then(|l| {
            let (img, rect) = rasterize_labels(l)?;
            let data = SpriteUniform { rect, tint: [1.0, 1.0, 1.0, 1.0], params: [0.0, 1.0, 0.0, 0.0] };
            Some(upload_sprite(gpu, &self.sprite_layout, &self.sampler, &img, data))
        });
    }

    /// Tuş adlarını çizer (klavyenin üstüne).
    pub fn draw_labels<'a>(&'a self, pass: &mut wgpu::RenderPass<'a>) {
        if let Some(sprite) = &self.labels {
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(1, &sprite.bind_group, &[]);
            pass.draw(0..4, 0..1);
        }
    }

    /// Bu karenin saydamlık ve yakınlaşma değerlerini GPU'ya yazar.
    pub fn update(&mut self, gpu: &Gpu, t: f64) {
        if let Some((sprite, timing)) = &mut self.title {
            let smooth = |x: f64| (x * x * (3.0 - 2.0 * x)) as f32;
            let fade_in = smooth(((t - timing.fade_in_start) / TITLE_FADE_IN).clamp(0.0, 1.0));
            let out = smooth(((t - timing.fade_out_start) / TITLE_FADE_OUT).clamp(0.0, 1.0));
            let a = fade_in.min(1.0 - out);
            // Girişte hafifçe aşağıdan yerine oturur, çıkışta yukarı doğru kalkarak söner.
            let y = timing.rest_y + timing.lift * 0.35 * (1.0 - fade_in) - timing.lift * out;
            if (sprite.data.tint[3] - a).abs() > f32::EPSILON || (sprite.data.rect[1] - y).abs() > 0.01 {
                sprite.data.tint[3] = a;
                sprite.data.rect[1] = y;
                gpu.queue.write_buffer(&sprite.uniform, 0, bytemuck::bytes_of(&sprite.data));
            }
        }
        if let Some((sprite, Some(z))) = &mut self.background {
            let p = ((t - z.start) / (z.end - z.start)).clamp(0.0, 1.0) as f32;
            // Yumuşak başlayıp yumuşak biten yakınlaşma, merkeze doğru.
            let s = 1.0 + z.amount * (p * p * (3.0 - 2.0 * p));
            let (w, h) = (z.size.0 * s, z.size.1 * s);
            sprite.data.rect = [(z.size.0 - w) * 0.5, (z.size.1 - h) * 0.5, w, h];
            gpu.queue.write_buffer(&sprite.uniform, 0, bytemuck::bytes_of(&sprite.data));
        }
    }

    /// Arka planı çizer (notalardan önce).
    pub fn draw_background<'a>(&'a self, pass: &mut wgpu::RenderPass<'a>) {
        if let Some((bg, _)) = &self.background {
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(1, &bg.bind_group, &[]);
            pass.draw(0..4, 0..1);
        }
    }

    /// Başlığı çizer (her şeyin üstüne).
    pub fn draw_title<'a>(&'a self, pass: &mut wgpu::RenderPass<'a>) {
        if let Some((sprite, _)) = &self.title
            && sprite.data.tint[3] > 0.0
        {
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(1, &sprite.bind_group, &[]);
            pass.draw(0..4, 0..1);
        }
    }
}

/// Bir görseli GPU'ya yükler.
fn upload_sprite(
    gpu: &Gpu,
    sprite_layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    img: &RgbaImage,
    data: SpriteUniform,
) -> Sprite {
    let device = &gpu.device;
    let texture = device.create_texture_with_data(
        &gpu.queue,
        &wgpu::TextureDescriptor {
            label: Some("sprite"),
            size: wgpu::Extent3d { width: img.width(), height: img.height(), depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        },
        wgpu::util::TextureDataOrder::LayerMajor,
        img.as_raw(),
    );
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("sprite"),
        contents: bytemuck::bytes_of(&data),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    });
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("sprite"),
        layout: sprite_layout,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(sampler) },
            wgpu::BindGroupEntry { binding: 2, resource: uniform.as_entire_binding() },
        ],
    });
    Sprite { bind_group, uniform, data }
}

/// Beyaz tuşların altına yakın oktav adları ("C1" … "C8"): yarı kalın Montserrat, yumuşak gri.
/// Görsel tüm klavye genişliğinde, klavye yüksekliğindedir: (görsel, ekrandaki dikdörtgen).
fn rasterize_labels(l: &Layout) -> Option<(RgbaImage, [f32; 4])> {
    use legato_core::keyboard::{self, KeyKind};
    let font = font_at(FONT_REGULAR, 600.0).ok()?;
    let (w, h) = (l.width.round().max(1.0) as usize, l.key_h.round().max(1.0) as usize);
    let px = (l.white_w * 0.4).min(l.key_h * 0.1);
    if px < 6.0 {
        return None;
    }
    let mut canvas = Canvas::new(w, h);
    // Taban çizgisi: ön dudağın biraz üstü.
    let baseline = l.key_h * (1.0 - 0.026) - l.key_h * 0.055;
    for k in keyboard::all_keys().filter(|k| k.kind == KeyKind::White && k.pitch % 12 == 0 && l.shows(k.pitch)) {
        let (x, kw) = l.key_span(&k);
        let octave = i32::from(k.pitch) / 12 - 1;
        let run = Run::new(&font, px, format!("C{octave}"));
        let tw = run_width(&run);
        let cx = x + l.gap + (kw - l.gap) * 0.5;
        canvas.text(&run, cx - tw * 0.5, baseline);
    }
    // Yazı rengi: tuş yüzeyinde okunur ama göze batmayan gri.
    let mut img = RgbaImage::new(w as u32, h as u32);
    for (p, a) in img.pixels_mut().zip(&canvas.masks[0]) {
        *p = image::Rgba([0x6E, 0x6C, 0x72, (a * 235.0) as u8]);
    }
    Some((img, [0.0, l.keyboard_y, w as f32, h as f32]))
}

/// Görseli ekranı dolduracak şekilde ölçekler (taşan kısım ortadan kırpılır) ve
/// isteğe bağlı bulanıklaştırır. Bulanıklık 1080p'ye göre piksel cinsindendir.
fn prepare_background(path: &Path, size: (u32, u32), blur: f32, max_tex: u32) -> Result<RgbaImage, RenderError> {
    let img = image::open(path)
        .map_err(|e| RenderError::Asset(format!("arka plan görseli açılamadı ({}): {e}", path.display())))?;
    let (w, h) = (size.0.clamp(1, max_tex), size.1.clamp(1, max_tex));
    let mut img = img.resize_to_fill(w, h, image::imageops::FilterType::Triangle).to_rgba8();
    if blur > 0.0 {
        let sigma = blur * h as f32 / 1080.0;
        img = image::imageops::fast_blur(&img, sigma);
    }
    Ok(img)
}

// ---------------------------------------------------------------------------
// Başlık tipografisi
// ---------------------------------------------------------------------------

/// Başlıkta italik ve küçük yazılan bağlaçlar (ilk kelime değilse).
const CONNECTORS: &[&str] = &[
    "of", "the", "and", "a", "an", "in", "on", "at", "to", "for", "from", "by", "with", "or", "ve", "ile", "ya", "da",
    "de", "ki", "için", "la", "le", "les", "des", "du", "di", "del", "della", "von", "und", "der", "die", "das", "y",
    "et", "en",
];

/// Yazının mürekkebi: başlık rengi, vurgu rengi (ilk el rengi) ya da soluk başlık rengi.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Ink {
    Main,
    Accent,
    Muted,
}

impl Ink {
    fn index(self) -> usize {
        match self {
            Self::Main => 0,
            Self::Accent => 1,
            Self::Muted => 2,
        }
    }
}

/// Aynı yazı tipi, boyut ve mürekkepteki metin parçası.
struct Run<'f> {
    font: &'f FontRef<'f>,
    px: f32,
    text: String,
    /// Harfler arası ek boşluk (piksel).
    tracking: f32,
    ink: Ink,
}

impl<'f> Run<'f> {
    fn new(font: &'f FontRef<'f>, px: f32, text: impl Into<String>) -> Self {
        Self { font, px, text: text.into(), tracking: 0.0, ink: Ink::Main }
    }
    fn tracked(mut self, em: f32) -> Self {
        self.tracking = em * self.px;
        self
    }
    fn ink(mut self, ink: Ink) -> Self {
        self.ink = ink;
        self
    }
}

/// Satırın yanındaki süs.
#[derive(Clone, Copy, PartialEq)]
enum Ornament {
    None,
    /// "— Echo Requiem —": kısa çizgiler.
    Dashes,
    /// Yazının çevresinde ince kapsül çerçeve.
    Pill,
}

/// Tek satır: yazı parçaları ya da yalnızca yatay bir çizgi.
struct Line<'f> {
    runs: Vec<Run<'f>>,
    /// Satır yüksekliği (piksel).
    height: f32,
    ornament: Ornament,
    /// Çizgi satırı: (uzunluk; 0 = başlık bloğu genişliği, kalınlık, mürekkep, biçim).
    rule: Option<(f32, f32, Ink, RuleStyle)>,
}

/// Çizgi satırının biçimi.
#[derive(Clone, Copy, PartialEq)]
enum RuleStyle {
    /// Düz çizgi.
    Plain,
    /// İki ucu yumuşakça sönen çizgi (sinema şeridi).
    Fade,
    /// Ortasında küçük elmas, iki yana sönen çizgiler: "——◆——".
    Divider,
}

impl<'f> Line<'f> {
    fn text(runs: Vec<Run<'f>>, height: f32) -> Self {
        Self { runs, height, ornament: Ornament::None, rule: None }
    }
    fn with(mut self, ornament: Ornament) -> Self {
        self.ornament = ornament;
        self
    }
    fn rule(len: f32, thick: f32, ink: Ink, height: f32) -> Self {
        Self { runs: Vec::new(), height, ornament: Ornament::None, rule: Some((len, thick, ink, RuleStyle::Plain)) }
    }
    fn styled_rule(len: f32, thick: f32, ink: Ink, height: f32, style: RuleStyle) -> Self {
        Self { runs: Vec::new(), height, ornament: Ornament::None, rule: Some((len, thick, ink, style)) }
    }
}

/// Kartın tamamına uygulanan süs.
#[derive(Clone, Copy, PartialEq)]
enum Decor {
    None,
    /// Bloğun yanında ince dikey vurgu çubuğu (ortalı kartta üstte kısa yatay çubuk olur).
    SideBar,
    /// Konser programı gibi ince çift çerçeve: dışta vurgu renginde kılçizgi, içte soluk ikinci çizgi.
    Frame,
}

fn run_width(run: &Run<'_>) -> f32 {
    let f = run.font.as_scaled(PxScale::from(run.px));
    let mut x = 0.0;
    let mut prev = None;
    let mut n = 0;
    for c in run.text.chars() {
        let id = f.glyph_id(c);
        if let Some(p) = prev {
            x += f.kern(p, id);
        }
        x += f.h_advance(id);
        prev = Some(id);
        n += 1;
    }
    x + run.tracking * (n.max(1) - 1) as f32
}

fn line_width(line: &Line<'_>) -> f32 {
    line.runs.iter().map(run_width).sum()
}

/// Kelimeleri `max_w` genişliğine sığacak şekilde satırlara böler (kelime
/// indeksleri). Önce gereken en az satır sayısı bulunur, sonra bu sayıyı
/// koruyan en dar genişlik aranır: satırlar birbirine yakın uzunlukta olur.
#[cfg(test)]
fn balanced_lines(words: &[(&FontRef<'_>, f32, &str)], max_w: f32) -> Vec<Vec<usize>> {
    balanced_lines_tracked(words, max_w, 0.0)
}

fn balanced_lines_tracked(words: &[(&FontRef<'_>, f32, &str)], max_w: f32, tracking_em: f32) -> Vec<Vec<usize>> {
    let width = |w: usize, first: bool| {
        words.get(w).map_or(0.0, |&(font, px, text)| {
            let t = if first { text.to_owned() } else { format!(" {text}") };
            run_width(&Run::new(font, px, t).tracked(tracking_em)) + if first { 0.0 } else { tracking_em * px }
        })
    };
    let greedy = |limit: f32| -> Vec<Vec<usize>> {
        let mut lines: Vec<Vec<usize>> = Vec::new();
        let mut current: Vec<usize> = Vec::new();
        let mut used = 0.0;
        for i in 0..words.len() {
            let w = width(i, current.is_empty());
            if !current.is_empty() && used + w > limit {
                lines.push(std::mem::take(&mut current));
                used = width(i, true);
            } else {
                used += w;
            }
            current.push(i);
        }
        if !current.is_empty() {
            lines.push(current);
        }
        lines
    };
    let target = greedy(max_w).len();
    if target <= 1 {
        return greedy(max_w);
    }
    let widest = (0..words.len()).map(|i| width(i, true)).fold(0.0_f32, f32::max);
    let (mut lo, mut hi) = (widest, max_w.max(widest));
    for _ in 0..24 {
        let mid = (lo + hi) * 0.5;
        if greedy(mid).len() <= target { hi = mid } else { lo = mid }
    }
    greedy(hi)
}

/// Rasterleştirme tuvali: her mürekkep için ayrı kapsama (alfa) maskesi.
struct Canvas {
    w: usize,
    h: usize,
    masks: [Vec<f32>; 3],
    ink: Ink,
}

impl Canvas {
    fn new(w: usize, h: usize) -> Self {
        Self { w, h, masks: [vec![0.0; w * h], vec![0.0; w * h], vec![0.0; w * h]], ink: Ink::Main }
    }

    fn put(&mut self, x: i32, y: i32, a: f32) {
        if x < 0 || y < 0 {
            return;
        }
        let (x, y) = (x as usize, y as usize);
        if x < self.w
            && y < self.h
            && let Some(p) = self.masks.get_mut(self.ink.index()).and_then(|m| m.get_mut(y * self.w + x))
        {
            *p = p.max(a.clamp(0.0, 1.0));
        }
    }

    /// Kenarları yumuşatılmış eksene paralel dikdörtgen (çizgiler, çubuklar).
    fn rect(&mut self, x0: f32, y0: f32, x1: f32, y1: f32) {
        for py in (y0 - 1.0).floor() as i32..=(y1 + 1.0).ceil() as i32 {
            let cy = py as f32 + 0.5;
            let cov_y = (cy - y0 + 0.5).clamp(0.0, 1.0).min((y1 - cy + 0.5).clamp(0.0, 1.0));
            if cov_y <= 0.0 {
                continue;
            }
            for px in (x0 - 1.0).floor() as i32..=(x1 + 1.0).ceil() as i32 {
                let cx = px as f32 + 0.5;
                let cov_x = (cx - x0 + 0.5).clamp(0.0, 1.0).min((x1 - cx + 0.5).clamp(0.0, 1.0));
                self.put(px, py, cov_y * cov_x);
            }
        }
    }

    /// Kenarları yumuşatılmış yatay çizgi (süsler için).
    fn hline(&mut self, x0: f32, x1: f32, y: f32, thickness: f32) {
        let half = thickness * 0.5;
        self.rect(x0, y - half, x1, y + half);
    }

    /// Uçlara doğru yumuşakça sönen yatay çizgi. `fade_in` / `fade_out`: hangi uç söner.
    fn hline_fade(&mut self, x0: f32, x1: f32, y: f32, thickness: f32, fade_in: bool, fade_out: bool) {
        let half = thickness * 0.5;
        let (y0, y1) = (y - half, y + half);
        let len = (x1 - x0).max(1.0);
        for py in (y0 - 1.0).floor() as i32..=(y1 + 1.0).ceil() as i32 {
            let cy = py as f32 + 0.5;
            let cov_y = (cy - y0 + 0.5).clamp(0.0, 1.0).min((y1 - cy + 0.5).clamp(0.0, 1.0));
            if cov_y <= 0.0 {
                continue;
            }
            for px in x0.floor() as i32..=x1.ceil() as i32 {
                let cx = px as f32 + 0.5;
                let u = ((cx - x0) / len).clamp(0.0, 1.0);
                let smooth = |v: f32| v * v * (3.0 - 2.0 * v);
                let mut k = 1.0;
                if fade_in {
                    k *= smooth((u / 0.45).min(1.0));
                }
                if fade_out {
                    k *= smooth(((1.0 - u) / 0.45).min(1.0));
                }
                let cov_x = (cx - x0 + 0.5).clamp(0.0, 1.0).min((x1 - cx + 0.5).clamp(0.0, 1.0));
                self.put(px, py, cov_y * cov_x * k);
            }
        }
    }

    /// Küçük elmas (süs ucu).
    fn diamond(&mut self, cx: f32, cy: f32, r: f32) {
        for py in (cy - r - 1.0) as i32..=(cy + r + 1.0) as i32 {
            for px in (cx - r - 1.0) as i32..=(cx + r + 1.0) as i32 {
                let d = (px as f32 + 0.5 - cx).abs() + (py as f32 + 0.5 - cy).abs();
                self.put(px, py, (r - d + 0.5).clamp(0.0, 1.0));
            }
        }
    }

    /// İnce kapsül çerçeve (yuvarlatılmış dikdörtgenin kenarı).
    fn pill(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, thickness: f32) {
        let r = (y1 - y0) * 0.5;
        let (cx, cy) = ((x0 + x1) * 0.5, (y0 + y1) * 0.5);
        let half = ((x1 - x0) * 0.5, r);
        for py in (y0 - 2.0) as i32..=(y1 + 2.0) as i32 {
            for px in (x0 - 2.0) as i32..=(x1 + 2.0) as i32 {
                let (qx, qy) =
                    ((px as f32 + 0.5 - cx).abs() - (half.0 - r), (py as f32 + 0.5 - cy).abs() - (half.1 - r));
                let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - r;
                self.put(px, py, (thickness * 0.5 + 0.5 - outside.abs()).clamp(0.0, 1.0));
            }
        }
    }

    fn text(&mut self, run: &Run<'_>, mut x: f32, baseline: f32) -> f32 {
        let f = run.font.as_scaled(PxScale::from(run.px));
        let mut prev = None;
        self.ink = run.ink;
        for c in run.text.chars() {
            let id = f.glyph_id(c);
            if let Some(p) = prev {
                x += f.kern(p, id) + run.tracking;
            }
            if let Some(outline) = run.font.outline_glyph(id.with_scale_and_position(run.px, point(x, baseline))) {
                let b = outline.px_bounds();
                outline.draw(|gx, gy, cov| self.put(b.min.x as i32 + gx as i32, b.min.y as i32 + gy as i32, cov));
            }
            x += f.h_advance(id);
            prev = Some(id);
        }
        self.ink = Ink::Main;
        x
    }
}

/// Şablonların kullandığı Montserrat ağırlıkları (değişken yazı tipinden).
struct Fonts<'a> {
    thin: FontRef<'a>,
    light: FontRef<'a>,
    regular: FontRef<'a>,
    medium: FontRef<'a>,
    semibold: FontRef<'a>,
    bold: FontRef<'a>,
    light_italic: FontRef<'a>,
    italic: FontRef<'a>,
}

impl Fonts<'static> {
    fn load() -> Result<Self, RenderError> {
        Ok(Self {
            thin: font_at(FONT_REGULAR, 200.0)?,
            light: font_at(FONT_REGULAR, 300.0)?,
            regular: font_at(FONT_REGULAR, 400.0)?,
            medium: font_at(FONT_REGULAR, 500.0)?,
            semibold: font_at(FONT_REGULAR, 600.0)?,
            bold: font_at(FONT_REGULAR, 700.0)?,
            light_italic: font_at(FONT_ITALIC, 300.0)?,
            italic: font_at(FONT_ITALIC, 400.0)?,
        })
    }
}

/// Başlık satırları: kelimeler dengeli satırlara bölünür ("Waltz of / Broken Clocks").
/// `connectors`: bağlaçlar italik ve küçük yazılır (yalnızca küçük harfli şablonlarda).
#[allow(clippy::too_many_arguments)]
fn title_lines<'f>(
    text: &str,
    font: &'f FontRef<'f>,
    connector_font: Option<&'f FontRef<'f>>,
    px: f32,
    tracking_em: f32,
    upper: bool,
    max_w: f32,
    line_h: f32,
) -> Vec<Line<'f>> {
    let text = if upper { text.to_uppercase() } else { text.to_owned() };
    let words: Vec<(&FontRef<'_>, f32, &str)> = text
        .split_whitespace()
        .enumerate()
        .map(|(i, word)| match connector_font {
            Some(cf) if i > 0 && CONNECTORS.contains(&word.to_lowercase().as_str()) => (cf, px * 0.72, word),
            _ => (font, px, word),
        })
        .collect();
    balanced_lines_tracked(&words, max_w, tracking_em)
        .into_iter()
        .map(|group| {
            let runs = group
                .iter()
                .enumerate()
                .filter_map(|(j, &w)| words.get(w).map(|&(f, p, t)| (j, f, p, t)))
                .map(|(j, f, p, t)| {
                    let text = if j == 0 { t.to_owned() } else { format!(" {t}") };
                    let mut run = Run::new(f, p, text).tracked(tracking_em);
                    // Kelime arasındaki boşluk da harf aralığı kadar genişler.
                    if j > 0 {
                        run.tracking = tracking_em * px;
                    }
                    run
                })
                .collect();
            Line::text(runs, line_h)
        })
        .collect()
}

/// Şablona göre satırlar ve kart süsü. Her şablon net bir hiyerarşi kurar: tek bir
/// büyük başlık, ona eşlik eden küçük, aralıklı bir üst/alt satır ve tek bir süs öğesi.
fn template_lines<'f>(card: &TitleCard, fonts: &'f Fonts<'static>, unit: f32, max_w: f32) -> (Vec<Line<'f>>, Decor) {
    let title = card.title.trim();
    let opus = card.opus.trim();
    let sub = card.subtitle.trim();
    let mut lines: Vec<Line<'f>> = Vec::new();
    let hair = (unit * 0.0016).max(1.0);
    let caps = |font: &'f FontRef<'f>, p: f32, text: &str, track: f32, ink: Ink| {
        Run::new(font, p, text.to_uppercase()).tracked(track).ink(ink)
    };
    match card.template {
        // Klasik: konser programı. İnce başlık, ortası elmaslı sönen ayraç, italik besteci,
        // en altta küçük ve aralıklı opus.
        TitleTemplate::Classic => {
            let px = unit * 0.112;
            lines.extend(title_lines(
                title,
                &fonts.light,
                Some(&fonts.light_italic),
                px,
                -0.005,
                false,
                max_w,
                px * 1.06,
            ));
            if !title.is_empty() && (!sub.is_empty() || !opus.is_empty()) {
                lines.push(Line::styled_rule(unit * 0.3, hair, Ink::Accent, unit * 0.062, RuleStyle::Divider));
            }
            if !sub.is_empty() {
                let p = unit * 0.044;
                lines.push(Line::text(vec![Run::new(&fonts.light_italic, p, sub)], p * 1.75));
            }
            if !opus.is_empty() {
                let p = unit * 0.024;
                lines.push(Line::text(vec![caps(&fonts.medium, p, opus, 0.34, Ink::Muted)], p * 2.4));
            }
            (lines, Decor::None)
        }
        // Zarif: üstte vurgu renginde aralıklı opus, büyük ince italik başlık, kısa kılçizgi,
        // altta aralıklı besteci.
        TitleTemplate::Elegant => {
            if !opus.is_empty() {
                let p = unit * 0.026;
                lines.push(Line::text(vec![caps(&fonts.medium, p, opus, 0.42, Ink::Accent)], p * 2.6));
            }
            let px = unit * 0.118;
            lines.extend(title_lines(title, &fonts.light_italic, None, px, -0.01, false, max_w, px * 1.1));
            if !title.is_empty() && !sub.is_empty() {
                lines.push(Line::rule(unit * 0.05, hair, Ink::Accent, unit * 0.058));
            }
            if !sub.is_empty() {
                let p = unit * 0.027;
                lines.push(Line::text(vec![caps(&fonts.regular, p, sub, 0.36, Ink::Muted)], p * 2.2));
            }
            (lines, Decor::None)
        }
        // Modern: vurgu renginde küçük üst başlık (besteci), sıkı aralıklı kalın büyük başlık,
        // altında soluk opus. Süssüz, tipografinin kendisi.
        TitleTemplate::Modern => {
            if !sub.is_empty() {
                let p = unit * 0.027;
                lines.push(Line::text(vec![caps(&fonts.semibold, p, sub, 0.28, Ink::Accent)], p * 2.3));
            }
            let px = unit * 0.118;
            lines.extend(title_lines(title, &fonts.bold, None, px, -0.025, false, max_w, px * 1.0));
            if !opus.is_empty() {
                let p = unit * 0.034;
                lines.push(Line::text(vec![Run::new(&fonts.regular, p, opus).ink(Ink::Muted)], p * 1.9));
            }
            (lines, Decor::None)
        }
        // Konser: ince çift çerçeve içinde aralıklı büyük harfli başlık; üstte besteci,
        // altta kısa çizgiler arasında italik opus.
        TitleTemplate::Concert => {
            if !sub.is_empty() {
                let p = unit * 0.025;
                lines.push(Line::text(vec![caps(&fonts.medium, p, sub, 0.4, Ink::Muted)], p * 2.7));
            }
            let px = unit * 0.08;
            lines.extend(title_lines(title, &fonts.regular, None, px, 0.16, true, max_w * 0.9, px * 1.3));
            if !opus.is_empty() {
                let p = unit * 0.036;
                lines.push(
                    Line::text(vec![Run::new(&fonts.light_italic, p, opus).ink(Ink::Accent)], p * 2.3)
                        .with(Ornament::Dashes),
                );
            }
            (lines, Decor::Frame)
        }
        // Sinema: iki ucu sönen ince şeritler arasında çok ince, geniş aralıklı başlık.
        TitleTemplate::Cinema => {
            let px = unit * 0.088;
            let rows = title_lines(title, &fonts.thin, None, px, 0.34, true, max_w, px * 1.22);
            if !rows.is_empty() {
                lines.push(Line::styled_rule(0.0, hair, Ink::Main, unit * 0.05, RuleStyle::Fade));
                lines.extend(rows);
                lines.push(Line::styled_rule(0.0, hair, Ink::Main, unit * 0.05, RuleStyle::Fade));
            }
            if !sub.is_empty() {
                let p = unit * 0.027;
                lines.push(Line::text(vec![caps(&fonts.medium, p, sub, 0.5, Ink::Accent)], p * 2.5));
            }
            if !opus.is_empty() {
                let p = unit * 0.023;
                lines.push(Line::text(vec![caps(&fonts.light, p, opus, 0.32, Ink::Muted)], p * 2.0));
            }
            (lines, Decor::None)
        }
        // Yalın: yanında ince vurgu çubuğu; ince başlık, soluk besteci, küçük opus.
        TitleTemplate::Minimal => {
            let px = unit * 0.1;
            lines.extend(title_lines(title, &fonts.light, None, px, -0.015, false, max_w, px * 1.08));
            if !sub.is_empty() {
                let p = unit * 0.036;
                lines.push(Line::text(vec![Run::new(&fonts.regular, p, sub).ink(Ink::Muted)], p * 1.75));
            }
            if !opus.is_empty() {
                let p = unit * 0.024;
                lines.push(Line::text(vec![caps(&fonts.semibold, p, opus, 0.26, Ink::Accent)], p * 2.2));
            }
            (lines, Decor::SideBar)
        }
        // Rozet: kapsül içinde opus, yarı kalın başlık, italik besteci.
        TitleTemplate::Badge => {
            if !opus.is_empty() {
                let p = unit * 0.024;
                lines.push(
                    Line::text(vec![caps(&fonts.semibold, p, opus, 0.26, Ink::Accent)], p * 3.8).with(Ornament::Pill),
                );
            }
            let px = unit * 0.104;
            lines.extend(title_lines(title, &fonts.semibold, None, px, -0.02, false, max_w, px * 1.1));
            if !sub.is_empty() {
                let p = unit * 0.04;
                lines.push(Line::text(vec![Run::new(&fonts.italic, p, sub).ink(Ink::Muted)], p * 1.8));
            }
            (lines, Decor::None)
        }
    }
}

/// Başlık kartını seçili şablonla rasterleştirir; altında okunabilirlik için yumuşak gölge.
/// Başlık kartının yalnızca yazı bloğu (şeffaf zemin, düz renk): arayüzdeki şablon
/// seçicinin küçük önizlemeleri için. `screen`: kartın yerleşeceği video boyutu.
///
/// # Errors
/// Yazı tipi yüklenemezse.
pub fn title_preview(card: &TitleCard, accent: Rgb, screen: (f32, f32)) -> Result<RgbaImage, RenderError> {
    rasterize_title(card, accent, screen)
}

fn rasterize_title(card: &TitleCard, accent: Rgb, screen: (f32, f32)) -> Result<RgbaImage, RenderError> {
    let fonts = Fonts::load()?;
    // Ölçü: dikey ve kare videolarda ekran genişliğine göre küçülür.
    let unit = screen.1.min(screen.0 * 0.5625);
    let max_w = screen.0 * if card.align == TitleAlign::Center { 0.82 } else { 0.5 };
    let (lines, decor) = template_lines(card, &fonts, unit, max_w);

    // Süslerin ölçüleri.
    let first_px = |l: &Line<'_>| l.runs.first().map_or(unit * 0.05, |r| r.px);
    let ornament_extra = |l: &Line<'_>| {
        let px = first_px(l);
        match l.ornament {
            Ornament::None => 0.0,
            Ornament::Dashes => 2.0 * (px * 1.1 + px * 0.5),
            Ornament::Pill => 2.0 * px * 1.2,
        }
    };
    let is_title_row = |l: &Line<'_>| l.rule.is_none() && l.ornament == Ornament::None;
    let title_block_w = lines.iter().filter(|l| is_title_row(l)).map(line_width).fold(0.0_f32, f32::max);
    let row_w = |l: &Line<'_>| match l.rule {
        Some((len, _, _, _)) => {
            if len > 0.0 {
                len
            } else {
                title_block_w
            }
        }
        None => line_width(l) + ornament_extra(l),
    };
    let content_w = lines.iter().map(row_w).fold(0.0_f32, f32::max);
    let content_h: f32 = lines.iter().map(|l| l.height).sum();

    // Kart süsleri için ek boşluk.
    let bar_w = (unit * 0.005).max(2.0);
    let bar_gap = unit * 0.035;
    let side = decor == Decor::SideBar && card.align != TitleAlign::Center;
    let top_bar = decor == Decor::SideBar && card.align == TitleAlign::Center;
    let corner_pad = match decor {
        Decor::Frame => unit * 0.075,
        _ => 0.0,
    };
    let pad = (unit * 0.03).ceil() + corner_pad;
    let side_extra = if side { bar_w + bar_gap } else { 0.0 };
    let top_extra = if top_bar { unit * 0.06 } else { 0.0 };
    let (cw, ch) = (
        (content_w + side_extra + 2.0 * pad).ceil().clamp(1.0, 8192.0),
        (content_h + top_extra + 2.0 * pad).ceil().clamp(1.0, 8192.0),
    );
    let mut canvas = Canvas::new(cw as usize, ch as usize);

    // Blok sınırları (yan çubuk sol hizada solda, sağ hizada sağda).
    let (left, right) = match (side, card.align) {
        (true, TitleAlign::Right) => (pad, cw - pad - side_extra),
        (true, _) => (pad + side_extra, cw - pad),
        _ => (pad, cw - pad),
    };
    let place = |w: f32, centered_on_block: bool| match card.align {
        TitleAlign::Center => (left + right - w) * 0.5,
        TitleAlign::Left if centered_on_block => left + (title_block_w - w).max(0.0) * 0.5,
        TitleAlign::Left => left,
        TitleAlign::Right if centered_on_block => right - w - (title_block_w - w).max(0.0) * 0.5,
        TitleAlign::Right => right - w,
    };

    let mut top = pad + top_extra;
    for line in &lines {
        if let Some((_, thick, ink, style)) = line.rule {
            let w = row_w(line);
            let x = place(w, style == RuleStyle::Divider);
            let y = top + line.height * 0.5;
            canvas.ink = ink;
            match style {
                RuleStyle::Plain => canvas.hline(x, x + w, y, thick),
                RuleStyle::Fade => canvas.hline_fade(x, x + w, y, thick, true, true),
                RuleStyle::Divider => {
                    let r = unit * 0.009;
                    let mid = x + w * 0.5;
                    let gap = r * 2.6;
                    canvas.hline_fade(x, mid - gap, y, thick, true, false);
                    canvas.hline_fade(mid + gap, x + w, y, thick, false, true);
                    canvas.diamond(mid, y, r);
                }
            }
            canvas.ink = Ink::Main;
            top += line.height;
            continue;
        }
        let lw = line_width(line);
        let extra = ornament_extra(line);
        let px0 = first_px(line);
        // Elmaslı ve kısa çizgili satırlar başlık bloğunun ortasına gelir (referanstaki gibi).
        let centered = line.ornament == Ornament::Dashes;
        let block_x = place(lw + extra, centered);
        let text_x = block_x + extra * 0.5;
        let f = fonts.regular.as_scaled(PxScale::from(px0));
        let baseline = top + (line.height + f.ascent() + f.descent()) * 0.5;
        let mut x = text_x;
        for run in &line.runs {
            x = canvas.text(run, x, baseline);
        }
        let mid = baseline - px0 * 0.36;
        canvas.ink = line.runs.first().map_or(Ink::Main, |r| r.ink);
        match line.ornament {
            Ornament::Dashes => {
                let gap = px0 * 0.5;
                let thick = (px0 * 0.04).max(1.0);
                canvas.hline(text_x - gap - px0 * 1.1, text_x - gap, mid, thick);
                canvas.hline(x + gap, x + gap + px0 * 1.1, mid, thick);
            }
            Ornament::Pill => {
                let h = px0 * 2.1;
                canvas.pill(block_x, mid - h * 0.5, block_x + lw + extra, mid + h * 0.5, (px0 * 0.07).max(1.0));
            }
            Ornament::None => {}
        }
        canvas.ink = Ink::Main;
        top += line.height;
    }

    // Kart süsleri.
    match decor {
        Decor::SideBar if side => {
            canvas.ink = Ink::Accent;
            let x = if card.align == TitleAlign::Right { cw - pad - bar_w } else { pad };
            canvas.rect(x, pad + content_h * 0.04, x + bar_w, pad + content_h * 0.96);
            canvas.ink = Ink::Main;
        }
        Decor::SideBar => {
            canvas.ink = Ink::Accent;
            let w = unit * 0.06;
            canvas.rect(cw * 0.5 - w * 0.5, pad, cw * 0.5 + w * 0.5, pad + bar_w);
            canvas.ink = Ink::Main;
        }
        Decor::Frame => {
            // Dışta vurgu renginde kılçizgi çerçeve, biraz içeride soluk ikinci çerçeve.
            let t = (unit * 0.0018).max(1.0);
            let frame = |c: &mut Canvas, inset: f32| {
                let (x0, y0, x1, y1) = (inset, inset, cw - inset, ch - inset);
                c.rect(x0, y0, x1, y0 + t);
                c.rect(x0, y1 - t, x1, y1);
                c.rect(x0, y0, x0 + t, y1);
                c.rect(x1 - t, y0, x1, y1);
            };
            canvas.ink = Ink::Accent;
            frame(&mut canvas, pad * 0.2);
            canvas.ink = Ink::Muted;
            frame(&mut canvas, pad * 0.2 + unit * 0.012);
            canvas.ink = Ink::Main;
        }
        Decor::None => {}
    }

    // --- Renkler: başlık kremi, vurgu (ilk el rengi, kremle hafifçe yumuşatılmış), soluk krem.
    let soften = |a: u8, b: u8| (f32::from(a) * 0.82 + f32::from(b) * 0.18).round();
    let accent_rgb =
        [soften(accent.0, TITLE_COLOR.0), soften(accent.1, TITLE_COLOR.1), soften(accent.2, TITLE_COLOR.2)];
    let main_rgb = [f32::from(TITLE_COLOR.0), f32::from(TITLE_COLOR.1), f32::from(TITLE_COLOR.2)];
    let muted_alpha = 0.62;

    // --- Gölge: tüm mürekkeplerin bulanık, biraz aşağı kaydırılmış kopyası.
    let shadow_sigma = (unit * 0.008).max(1.0);
    let shift = (unit * 0.003).round() as usize;
    let coverage = |i: usize| -> [f32; 3] {
        let [m, a, d] = &canvas.masks;
        [
            m.get(i).copied().unwrap_or(0.0),
            a.get(i).copied().unwrap_or(0.0),
            d.get(i).copied().unwrap_or(0.0) * muted_alpha,
        ]
    };
    let mask_img = image::GrayImage::from_fn(cw as u32, ch as u32, |x, y| {
        let c = coverage(y as usize * canvas.w + x as usize);
        image::Luma([(c[0].max(c[1]).max(c[2]) * 255.0) as u8])
    });
    let blurred = image::imageops::fast_blur(&mask_img, shadow_sigma);

    let out = RgbaImage::from_fn(cw as u32, ch as u32, |x, y| {
        let c = coverage(y as usize * canvas.w + x as usize);
        let text_a = 1.0 - (1.0 - c[0]) * (1.0 - c[1]) * (1.0 - c[2]);
        let sy = (y as usize).saturating_sub(shift) as u32;
        let shadow_a = f32::from(blurred.get_pixel(x, sy).0[0]) / 255.0 * 0.5;
        let a = text_a + shadow_a * (1.0 - text_a);
        if a <= 0.0 {
            return image::Rgba([0, 0, 0, 0]);
        }
        // Mürekkeplerin ağırlıklı rengi; düz (çarpılmamış) renk, siyah gölge.
        let sum = c[0] + c[1] + c[2];
        let mix = |ch: usize| {
            let at = |rgb: &[f32; 3]| rgb.get(ch).copied().unwrap_or(0.0);
            if sum <= 0.0 { 0.0 } else { (at(&main_rgb) * (c[0] + c[2]) + at(&accent_rgb) * c[1]) / sum }
        };
        let k = text_a / a;
        let col = |ch: usize| (mix(ch) * k).round().clamp(0.0, 255.0) as u8;
        image::Rgba([col(0), col(1), col(2), (a * 255.0).round() as u8])
    });
    Ok(out)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    fn ink(img: &RgbaImage) -> usize {
        img.pixels().filter(|p| p.0[3] > 128).count()
    }

    #[test]
    fn title_rasterizes_turkish_text() {
        let card =
            TitleCard {
                title: "Ölümsüz Çığlık".into(), subtitle: "Echo Requiem".into(), ..TitleCard::default()
            };
        let img = rasterize_title(&card, Rgb(0x48, 0xFC, 0xFC), (1920.0, 1080.0)).unwrap();
        assert!(img.width() > 200 && img.height() > 80);
        // Yazı gerçekten çizilmiş olmalı (saydam olmayan pikseller var).
        assert!(ink(&img) > 1000, "yalnızca {} piksel boyandı", ink(&img));
    }

    #[test]
    fn long_titles_wrap_and_ornaments_add_ink() {
        let short = TitleCard { title: "Waltz".into(), ..TitleCard::default() };
        let long = TitleCard {
            title: "Waltz of Broken Clocks and the Endless Night".into(),
            opus: "Op. 2".into(),
            subtitle: "Echo Requiem".into(),
            align: TitleAlign::Left,
            ..TitleCard::default()
        };
        let a = rasterize_title(&short, Rgb(255, 255, 255), (1920.0, 1080.0)).unwrap();
        let b = rasterize_title(&long, Rgb(255, 255, 255), (1920.0, 1080.0)).unwrap();
        // Uzun başlık satırlara bölünür: ekranın yarısından geniş olmaz, daha uzun olur.
        assert!(b.width() as f32 <= 1920.0 * 0.5 + 2.0 * 1080.0 * 0.03 + 600.0);
        assert!(b.height() > a.height() * 2);
    }

    #[test]
    fn every_template_draws_every_line() {
        for template in TitleTemplate::ALL {
            for align in [TitleAlign::Center, TitleAlign::Left, TitleAlign::Right] {
                let bare = TitleCard { title: "Out of Time".into(), align, template, ..TitleCard::default() };
                let full = TitleCard { opus: "Op. 2".into(), subtitle: "Echo Requiem".into(), ..bare.clone() };
                let a = rasterize_title(&bare, Rgb(0x52, 0xE6, 0xEA), (1920.0, 1080.0)).unwrap();
                let b = rasterize_title(&full, Rgb(0x52, 0xE6, 0xEA), (1920.0, 1080.0)).unwrap();
                assert!(ink(&a) > 1000, "{template:?}");
                assert!(ink(&b) > ink(&a), "{template:?} {align:?}: opus ve sanatçı çizilmedi");
                assert!(b.width() < 1920 && b.height() < 1080);
            }
        }
    }

    #[test]
    fn title_lines_are_balanced() {
        let regular = FontRef::try_from_slice(FONT_REGULAR).unwrap();
        let italic = FontRef::try_from_slice(FONT_ITALIC).unwrap();
        let words: Vec<(&FontRef<'_>, f32, &str)> = vec![
            (&regular, 100.0, "Waltz"),
            (&italic, 72.0, "of"),
            (&regular, 100.0, "Broken"),
            (&regular, 100.0, "Clocks"),
        ];
        let full: f32 = run_width(&Run::new(&regular, 100.0, "Waltz of Broken Clocks"));
        // Tek satıra sığmayan genişlik: iki dengeli satır beklenir.
        assert_eq!(balanced_lines(&words, full * 0.8), vec![vec![0, 1], vec![2, 3]]);
        // Geniş alan: tek satır.
        assert_eq!(balanced_lines(&words, full * 2.0), vec![vec![0, 1, 2, 3]]);
        // Tek kelime sığmasa bile kelime bölünmez, kaybolmaz.
        assert_eq!(balanced_lines(&words[..1], 10.0), vec![vec![0]]);
    }

    #[test]
    fn missing_background_is_an_error_not_a_crash() {
        let r = prepare_background(Path::new("yok/boyle-bir-dosya.png"), (640, 360), 0.0, 8192);
        assert!(matches!(r, Err(RenderError::Asset(_))));
    }
}
