//! Gerçek GPU ile tek kare çizip pikselleri denetler.
//! Ekran kartı olmayan ortamlarda (ör. CI) test atlanır.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use legato_core::{Note, Timeline};
use legato_render::layout::Layout;
use legato_render::style::Rgb;
use legato_render::{FrameReader, Gpu, PixelFormat, Renderer, Style};

const W: u32 = 640;
const H: u32 = 360;

fn render_frame(timeline: &Timeline, style: &Style, t: f64) -> Option<Vec<u8>> {
    let gpu = match Gpu::headless() {
        Ok(g) => g,
        Err(e) => {
            eprintln!("ekran kartı yok, test atlandı: {e}");
            return None;
        }
    };
    let mut renderer = Renderer::new(&gpu, timeline, style, W, H).unwrap();
    let mut reader = FrameReader::new(&gpu, W, H, 2, PixelFormat::Rgba).unwrap();
    let mut frame = Vec::new();
    let mut sink = |rgba: &[u8]| {
        frame = rgba.to_vec();
        Ok(())
    };
    reader.push(&gpu, &mut renderer, t, &mut sink).unwrap();
    reader.flush(&gpu, &mut sink).unwrap();
    Some(frame)
}

fn pixel(frame: &[u8], x: f32, y: f32) -> [u8; 3] {
    let i = ((y as u32 * W + x as u32) * 4) as usize;
    [frame[i], frame[i + 1], frame[i + 2]]
}

fn close(a: [u8; 3], b: Rgb, tol: i32) -> bool {
    (i32::from(a[0]) - i32::from(b.0)).abs() <= tol
        && (i32::from(a[1]) - i32::from(b.1)).abs() <= tol
        && (i32::from(a[2]) - i32::from(b.2)).abs() <= tol
}

#[test]
fn falling_note_and_pressed_key() {
    // Geometri testi: ışıma ve ışık çarpanları kapalı, renkler net ölçülsün.
    let style = Style {
        hand_colors: vec![Rgb(255, 0, 0)],
        bloom: 0.0,
        note_emission: 1.0,
        key_emission: 1.0,
        line_color: None,
        note_core: 0.0,
        note_glow: 0.0,
        sparks: None,
        haze: 0.0,
        key_labels: false,
        ..Style::default()
    };
    // C4 (60): 1.0–2.0 sn arası çalar. D4 (62): 0.5–1.5 sn arası.
    let tl = Timeline::new(
        [
            Note { start: 1.0, end: 2.0, pitch: 60, velocity: 127, track: 0, channel: 0 },
            Note { start: 0.5, end: 1.5, pitch: 62, velocity: 127, track: 0, channel: 0 },
        ],
        [],
    );
    let layout = Layout::new(W, H, &style);

    // t = 0: C4 henüz klavyeye ulaşmadı; 1 sn sonra ulaşacak.
    let Some(frame) = render_frame(&tl, &style, 0.0) else { return };
    let (x, w) = layout.note_column(60);
    let cx = x + w / 2.0;
    let note_bottom = layout.keyboard_y - layout.px_per_sec; // başlangıcın ekrandaki yeri
    let inside = pixel(&frame, cx, note_bottom - layout.px_per_sec * 0.5);
    assert!(inside[0] > 150 && inside[1] < 60, "nota gövdesi kırmızı olmalı: {inside:?}");
    let above = pixel(&frame, cx, note_bottom - layout.px_per_sec * 1.2);
    assert!(close(above, style.background, 3), "nota bitişinin üstü arka plan olmalı: {above:?}");
    let below = pixel(&frame, cx, note_bottom + 6.0);
    assert!(close(below, style.background, 3), "nota başlangıcının altı arka plan olmalı: {below:?}");

    // t = 1.2: C4 ve D4 çalıyor → tuşlar basılı (kırmızımsı); E4 basılı değil (beyaz).
    let Some(frame) = render_frame(&tl, &style, 1.2) else { return };
    let key_y = layout.keyboard_y + layout.key_h * 0.85; // beyaz tuşun siyah tuş altındaki kısmı
    let c4 = pixel(&frame, cx, key_y);
    assert!(c4[0] > 150 && c4[0] > c4[1] + 100 && c4[0] > c4[2] + 100, "C4 tuşu basılı (kırmızı) görünmeli: {c4:?}");
    let (ex, ew) = layout.note_column(64);
    let e4 = pixel(&frame, ex + ew / 2.0, key_y);
    assert!(e4[0] > 150 && e4[1] > 150 && e4[2] > 150, "E4 tuşu beyaz kalmalı: {e4:?}");
}
