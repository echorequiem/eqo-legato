//! Açılış animasyonu: Echo Masterworks marka açılışı (16:9, 3,5 sn). Echo Masterworks'ün
//! diğer uygulamalarındaki açılışla kare kare aynıdır.
//!
//!   0.00–0.90  logo ortada belirir: solukluktan gelir, %82'den büyür, dönerek yerine oturur
//!   0.85–1.70  logo sola kayar
//!   1.30–2.25  "ECHO" soldan açılır
//!   1.55–2.45  "MASTERWORKS" soldan açılır
//!   3.05–3.50  her şey söner
//!
//! Düz çizim; ışıma yok. Zamana bağlıdır: atlanan bir kare animasyonu yavaşlatmaz.
//! Marka standardı gereği tıklayınca ya da tuşla geçilmez.

use std::io::Cursor;
use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, TextureHandle, TextureOptions};
use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink, Player, Source};

const EMBLEM: &[u8] = include_bytes!("../../../assets/intro/echo-emblem.png");
const TOP: &[u8] = include_bytes!("../../../assets/intro/echo-top.png");
const BOTTOM: &[u8] = include_bytes!("../../../assets/intro/echo-bottom.png");
const SOUND: &[u8] = include_bytes!("../../../assets/intro/echo-masterworks-sound.flac");

pub const DURATION: f32 = 3.5;
/// Sesin başındaki sessizlik (ölçüldü: 0,25 sn; 30 ms önce başlar).
const SOUND_START: f32 = 0.22;

/// Bitmiş 16:9 karedeki yerler (genişlik / yükseklik oranı; özgün çizimden ölçülmüş).
const EMBLEM_RECT: [f32; 4] = [0.118, 0.22133, 0.3135, 0.55733];
const TOP_RECT: [f32; 4] = [0.4695, 0.36889, 0.4125, 0.17244];
const BOTTOM_RECT: [f32; 4] = [0.4695, 0.57067, 0.4125, 0.05867];

fn clamp01(x: f32) -> f32 {
    x.clamp(0.0, 1.0)
}
fn ease_out_cubic(x: f32) -> f32 {
    1.0 - (1.0 - clamp01(x)).powi(3)
}
fn ease_in_out_cubic(x: f32) -> f32 {
    let x = clamp01(x);
    if x < 0.5 { 4.0 * x * x * x } else { 1.0 - (-2.0 * x + 2.0).powi(3) / 2.0 }
}
fn phase(t: f32, a: f32, b: f32) -> f32 {
    clamp01((t - a) / (b - a))
}

pub struct Intro {
    /// Özgün (büyük) görseller; ekrandaki boyuta bir kez küçültülür.
    sources: [image::RgbaImage; 3],
    /// Ekrandaki piksel boyutuna küçültülmüş dokular: amblem, "ECHO", "MASTERWORKS".
    sized: Option<([TextureHandle; 3], egui::Vec2)>,
    backdrop: TextureHandle,
    start: Option<Instant>,
    sound: Option<(MixerDeviceSink, Player)>,
}

fn decode(png: &[u8]) -> Option<image::RgbaImage> {
    Some(image::load_from_memory_with_format(png, image::ImageFormat::Png).ok()?.to_rgba8())
}

/// Doku ayarı: doğrusal süzme, mipmap yok. Dokular ekrandaki piksel boyutunda hazırlanıp
/// piksel ızgarasına oturtulduğu için durağan karede her doku pikseli tam bir ekran pikseline
/// düşer (mipmap ve kesirli konum görüntüyü bulanıklaştırıyordu).
fn smooth() -> TextureOptions {
    TextureOptions::LINEAR
}

/// Bir noktayı fiziksel piksel ızgarasına oturtur.
fn snap(p: egui::Pos2, ppp: f32) -> egui::Pos2 {
    egui::pos2((p.x * ppp).round() / ppp, (p.y * ppp).round() / ppp)
}

/// Dokunun ekrandaki boyutu (nokta cinsinden, piksel boyutundan).
fn tex_size(tex: &TextureHandle, ppp: f32) -> egui::Vec2 {
    let [w, h] = tex.size();
    egui::vec2(w as f32, h as f32) / ppp
}

/// Görseli ekrandaki piksel boyutuna yüksek kaliteyle (Lanczos) küçültür. Saydam kenarlarda
/// koyu saçak oluşmasın diye renkler önce alfayla çarpılır.
fn sized_texture(ctx: &egui::Context, name: &str, src: &image::RgbaImage, px: egui::Vec2) -> TextureHandle {
    let mut pre = src.clone();
    for p in pre.pixels_mut() {
        let a = u16::from(p.0[3]);
        for c in &mut p.0[..3] {
            *c = ((u16::from(*c) * a + 127) / 255) as u8;
        }
    }
    let (w, h) = ((px.x.round() as u32).clamp(2, src.width()), (px.y.round() as u32).clamp(2, src.height()));
    let small = image::imageops::resize(&pre, w, h, image::imageops::FilterType::Lanczos3);
    let color = egui::ColorImage::from_rgba_premultiplied([w as usize, h as usize], small.as_raw());
    ctx.load_texture(name, color, smooth())
}

/// Çizimin zemini: sol üstte koyu camgöbeği bir ışık, sağ altta hafif mor (drawBackdrop).
fn backdrop(ctx: &egui::Context) -> TextureHandle {
    const W: usize = 640;
    const H: usize = 360;
    let mut pixels = Vec::with_capacity(W * H * 4);
    let radial = |x: f32, y: f32, cx: f32, cy: f32, r: f32| (1.0 - ((x - cx).hypot(y - cy) / r)).clamp(0.0, 1.0);
    for j in 0..H {
        for i in 0..W {
            let (x, y) = (i as f32 + 0.5, j as f32 + 0.5);
            let wf = W as f32;
            let hf = H as f32;
            let mut c = [11.0_f32, 14.0, 18.0];
            let a = 0.9 * radial(x, y, wf * 0.3, hf * 0.32, wf * 0.62);
            for (ch, v) in c.iter_mut().zip([28.0, 52.0, 58.0]) {
                *ch += (v - *ch) * a;
            }
            let b = 0.55 * radial(x, y, wf * 0.92, hf * 1.02, wf * 0.45);
            for (ch, v) in c.iter_mut().zip([40.0, 18.0, 58.0]) {
                *ch += (v - *ch) * b;
            }
            pixels.extend([c[0] as u8, c[1] as u8, c[2] as u8, 255]);
        }
    }
    ctx.load_texture("intro-zemin", egui::ColorImage::from_rgba_unmultiplied([W, H], &pixels), TextureOptions::LINEAR)
}

impl Intro {
    /// Görseller yüklenemezse `None` (uygulama animasyonsuz açılır).
    pub fn new(ctx: &egui::Context) -> Option<Self> {
        Some(Self {
            sources: [decode(EMBLEM)?, decode(TOP)?, decode(BOTTOM)?],
            sized: None,
            backdrop: backdrop(ctx),
            start: None,
            sound: None,
        })
    }

    fn start_sound() -> Option<(MixerDeviceSink, Player)> {
        let mut output = DeviceSinkBuilder::open_default_sink().ok()?;
        output.log_on_drop(false);
        let player = Player::connect_new(output.mixer());
        let source = Decoder::new(Cursor::new(SOUND))
            .ok()?
            .skip_duration(Duration::from_secs_f32(SOUND_START))
            .take_duration(Duration::from_secs_f32(DURATION));
        player.append(source);
        Some((output, player))
    }

    /// Başlangıçtan bu yana geçen süre (sn).
    pub fn elapsed(&self) -> f32 {
        self.start.map_or(0.0, |s| s.elapsed().as_secs_f32())
    }

    /// Animasyonu tüm pencereye çizer. Bittiyse (ya da geçildiyse) `false`.
    pub fn show(&mut self, ui: &mut egui::Ui) -> bool {
        let start = *self.start.get_or_insert_with(Instant::now);
        if self.sound.is_none() {
            self.sound = Self::start_sound();
        }
        let t = start.elapsed().as_secs_f32();
        // Açılış standardı: tıklayınca ya da tuşla geçilmez; her zaman 3,5 sn oynar.
        if t >= DURATION {
            if let Some((_, player)) = &self.sound {
                player.stop();
            }
            return false;
        }
        // Son 0,35 sn'de ses de söner.
        if let Some((_, player)) = &self.sound {
            player.set_volume(clamp01((DURATION - t) / 0.35));
        }

        let screen = ui.max_rect();
        let painter = ui.painter();
        let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
        painter.image(self.backdrop.id(), screen, uv, Color32::WHITE);

        // 16:9 çizim alanı pencerenin ortasında (pencere oranı farklıysa görseller bozulmaz).
        let (w, h) = if screen.width() / screen.height() > 16.0 / 9.0 {
            (screen.height() * 16.0 / 9.0, screen.height())
        } else {
            (screen.width(), screen.width() * 9.0 / 16.0)
        };
        let origin = screen.center() - egui::vec2(w, h) * 0.5;
        let at = |fx: f32, fy: f32| origin + egui::vec2(fx * w, fy * h);

        // Görseller ekrandaki gerçek piksel boyutlarına bir kez küçültülür (son yerlerindeki boyut).
        let ppp = ui.ctx().pixels_per_point();
        let px = egui::vec2(w, h) * ppp;
        if self.sized.as_ref().is_none_or(|(_, s)| (*s - px).length() > 1.0) {
            let ctx = ui.ctx().clone();
            let [e, t1, t2] = &self.sources;
            let tex = [
                sized_texture(&ctx, "intro-amblem", e, egui::vec2(EMBLEM_RECT[2] * px.x, EMBLEM_RECT[3] * px.y)),
                sized_texture(&ctx, "intro-ust", t1, egui::vec2(TOP_RECT[2] * px.x, TOP_RECT[3] * px.y)),
                sized_texture(&ctx, "intro-alt", t2, egui::vec2(BOTTOM_RECT[2] * px.x, BOTTOM_RECT[3] * px.y)),
            ];
            self.sized = Some((tex, px));
        }
        let Some(([emblem_tex, top_tex, bottom_tex], _)) = &self.sized else { return true };

        let out = ease_in_out_cubic(phase(t, DURATION - 0.45, DURATION));
        let fade = 1.0 - out;
        let push = 1.0 + 0.025 * out;
        let center = screen.center();
        let pushed = |p: egui::Pos2| center + (p - center) * push;

        // Logo: ortada belirir, sonra sola kayar.
        let [ex, ey, ew, eh] = EMBLEM_RECT;
        let end_cx = at(ex + ew / 2.0, 0.0).x;
        let cy = at(0.0, ey + eh / 2.0).y;
        let appear = ease_out_cubic(phase(t, 0.0, 0.9));
        let slide = ease_in_out_cubic(phase(t, 0.85, 1.7));
        let cx = center.x + (end_cx - center.x) * slide;
        let scale = (0.82 + 0.18 * appear) * push;
        let turn = (1.0 - appear) * -0.7;
        let size = tex_size(emblem_tex, ppp) * scale;
        let mut rect = egui::Rect::from_center_size(egui::pos2(cx, cy), size);
        if (scale - 1.0).abs() < 1e-4 {
            rect = egui::Rect::from_min_size(snap(rect.min, ppp), size);
        }
        egui::Image::new(emblem_tex)
            .rotate(turn, egui::Vec2::splat(0.5))
            .tint(Color32::from_white_alpha((appear * fade * 255.0) as u8))
            .paint_at(ui, rect);

        // Yazı: her satır soldan açılan bir pencereyle, hafifçe kayarak gelir.
        for (tex, r, a, b) in [(top_tex, TOP_RECT, 1.3, 2.25), (bottom_tex, BOTTOM_RECT, 1.55, 2.45)] {
            let p = ease_out_cubic(phase(t, a, b));
            if p <= 0.0 {
                continue;
            }
            let min = at(r[0], r[1]);
            let min = snap(min, ppp);
            let egui::Vec2 { x: rw, y: rh } = tex_size(tex, ppp);
            let shift = (1.0 - p) * 0.035 * w;
            let clip = egui::Rect::from_min_size(min - egui::vec2(2.0, 4.0), egui::vec2(rw * p + 4.0, rh + 8.0));
            let img = if shift < 0.5 / ppp && push == 1.0 {
                egui::Rect::from_min_size(min, egui::vec2(rw, rh))
            } else {
                egui::Rect::from_min_max(pushed(min - egui::vec2(shift, 0.0)), pushed(min + egui::vec2(rw - shift, rh)))
            };
            let alpha = ((p * 1.4).min(1.0) * fade * 255.0) as u8;
            ui.painter().with_clip_rect(clip).image(tex.id(), img, uv, Color32::from_white_alpha(alpha));
        }
        ui.ctx().request_repaint();
        true
    }
}
