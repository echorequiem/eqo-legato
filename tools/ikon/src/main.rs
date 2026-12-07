//! Eqo Legato uygulama simgesi üreticisi.
//!
//! Kaynak: `assets/icon/kaynak-sol-anahtari.jpg` (siyah zemin üzerinde mor sol anahtarı).
//! 1. Sol anahtarı renge göre ayıklanır (yumuşak kenarlı saydamlık maskesi).
//! 2. JPEG gürültüsü temizlenir: yalnızca anahtarın kendisi (büyük bağlı parçalar) kalır.
//! 3. Eqo Partitura 1.1.1 simgesiyle aynı stil: arka plan yok (saydam), düz mor sembol
//!    (#4D267D), neon / ışıma yok. Küçük boyutlarda sembol büyütülür ki okunur kalsın.
//!
//! Kullanım (depo kökünden):  cargo run --release --manifest-path tools/ikon/Cargo.toml
//! Çıktı: assets/icon/eqo-legato-<boyut>.png, eqo-legato.ico, eqo-legato-sembol.png (saydam)

use std::path::Path;

use image::{GrayImage, ImageBuffer, Luma, Rgba, RgbaImage, imageops::FilterType};

/// Kaynak görseldeki sol anahtarı rengi.
const SOURCE_PURPLE: [f32; 3] = [92.0, 46.0, 145.0];
/// Sembol rengi (Eqo Partitura 1.1.1 simgesindeki mor).
const ANA: [u8; 3] = [0x4D, 0x26, 0x7D];
const SIZE: u32 = 1024;
/// Sembolün simge yüksekliğine oranı (büyük ve küçük boyutlarda).
const SYMBOL_HEIGHT: f32 = 0.88;
const SMALL_SYMBOL_HEIGHT: f32 = 0.97;

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Her piksel için "bu mor mu?" saydamlığı (0–1): renk, mor yönündeki izdüşümüyle
/// ölçülür; aynı parlaklıkta ama farklı tondaki gürültü elenir.
fn purple_alpha(src: &image::RgbImage) -> ImageBuffer<Luma<f32>, Vec<f32>> {
    let c = SOURCE_PURPLE;
    let cc = c[0] * c[0] + c[1] * c[1] + c[2] * c[2];
    ImageBuffer::from_fn(src.width(), src.height(), |x, y| {
        let p = src.get_pixel(x, y).0.map(f32::from);
        let t = (p[0] * c[0] + p[1] * c[1] + p[2] * c[2]) / cc;
        let off = ((p[0] - t * c[0]).powi(2) + (p[1] - t * c[1]).powi(2) + (p[2] - t * c[2]).powi(2)).sqrt();
        let hue_ok = 1.0 - smoothstep(0.18, 0.4, off / cc.sqrt());
        Luma([smoothstep(0.2, 0.8, t) * hue_ok])
    })
}

/// Bağlı parçalar: alanı en büyüğün %2'sinden küçük olanlar (gürültü) atılır.
fn keep_large_components(alpha: &ImageBuffer<Luma<f32>, Vec<f32>>) -> GrayImage {
    let (w, h) = alpha.dimensions();
    let idx = |x: u32, y: u32| (y * w + x) as usize;
    let solid: Vec<bool> = alpha.pixels().map(|p| p.0[0] > 0.5).collect();
    let mut label = vec![0u32; solid.len()];
    let mut areas = vec![0usize];
    let mut stack = Vec::new();
    for y in 0..h {
        for x in 0..w {
            if !solid[idx(x, y)] || label[idx(x, y)] != 0 {
                continue;
            }
            let id = areas.len() as u32;
            areas.push(0);
            stack.push((x, y));
            label[idx(x, y)] = id;
            while let Some((cx, cy)) = stack.pop() {
                areas[id as usize] += 1;
                for (nx, ny) in [(cx.wrapping_sub(1), cy), (cx + 1, cy), (cx, cy.wrapping_sub(1)), (cx, cy + 1)] {
                    if nx < w && ny < h && solid[idx(nx, ny)] && label[idx(nx, ny)] == 0 {
                        label[idx(nx, ny)] = id;
                        stack.push((nx, ny));
                    }
                }
            }
        }
    }
    let largest = areas.iter().copied().max().unwrap_or(0);
    let keep: Vec<bool> = areas.iter().map(|&a| a > 0 && a * 50 >= largest).collect();
    // Tutulan parçaların 3 piksel çevresindeki yumuşak kenar pikselleri de korunur.
    let near = |x: u32, y: u32| {
        let r = 3i64;
        (-r..=r).any(|dy| {
            (-r..=r).any(|dx| {
                let (nx, ny) = (x as i64 + dx, y as i64 + dy);
                nx >= 0 && ny >= 0 && (nx as u32) < w && (ny as u32) < h && keep[label[idx(nx as u32, ny as u32)] as usize]
            })
        })
    };
    GrayImage::from_fn(w, h, |x, y| {
        let a = alpha.get_pixel(x, y).0[0];
        Luma([if a > 0.0 && near(x, y) { (a * 255.0).round() as u8 } else { 0 }])
    })
}

/// Maskeyi saran en küçük dikdörtgen.
fn bounds(mask: &GrayImage) -> Option<(u32, u32, u32, u32)> {
    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
    for (x, y, p) in mask.enumerate_pixels() {
        if p.0[0] > 8 {
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
        }
    }
    (x1 >= x0 && y1 >= y0).then_some((x0, y0, x1 - x0 + 1, y1 - y0 + 1))
}

/// Saydam kare tuval üzerinde, `height` oranında yükseklikle ortalanmış mor sembol.
fn symbol_image(cropped: &GrayImage, size: u32, height: f32) -> RgbaImage {
    let (bw, bh) = cropped.dimensions();
    let target_h = ((size as f32 * height).round() as u32).max(1);
    let target_w = (((bw as f32 / bh as f32) * target_h as f32).round() as u32).clamp(1, size);
    let symbol = image::imageops::resize(cropped, target_w, target_h, FilterType::Lanczos3);
    let (ox, oy) = ((size - target_w) / 2, (size - target_h) / 2);
    let mut img = RgbaImage::new(size, size);
    for (x, y, p) in symbol.enumerate_pixels() {
        img.put_pixel(x + ox, y + oy, Rgba([ANA[0], ANA[1], ANA[2], p.0[0]]));
    }
    img
}

fn main() -> Result<(), String> {
    let out = Path::new("assets/icon");
    let src = image::open(out.join("kaynak-sol-anahtari.jpg")).map_err(|e| e.to_string())?.to_rgb8();
    let mask = keep_large_components(&purple_alpha(&src));
    let (bx, by, bw, bh) = bounds(&mask).ok_or("kaynak görselde sol anahtarı bulunamadı")?;
    let cropped = image::imageops::crop_imm(&mask, bx, by, bw, bh).to_image();

    // Saydam zeminli sembol (uygulama içinde logo olarak).
    symbol_image(&cropped, SIZE, SYMBOL_HEIGHT).save(out.join("eqo-legato-sembol.png")).map_err(|e| e.to_string())?;

    let mut frames = Vec::new();
    for size in [16, 24, 32, 48, 64, 128, 256, 512, 1024] {
        // Küçük simgelerde sembol tuvali neredeyse doldurur (okunur kalsın).
        let height = if size <= 48 { SMALL_SYMBOL_HEIGHT } else { SYMBOL_HEIGHT };
        // Önce büyük çizilip küçültülür: kenarlar yumuşak kalır.
        let big = symbol_image(&cropped, SIZE, height);
        let img = if size == SIZE { big } else { image::imageops::resize(&big, size, size, FilterType::Lanczos3) };
        img.save(out.join(format!("eqo-legato-{size}.png"))).map_err(|e| e.to_string())?;
        if size <= 256 {
            frames.push(
                image::codecs::ico::IcoFrame::as_png(img.as_raw(), size, size, image::ExtendedColorType::Rgba8)
                    .map_err(|e| e.to_string())?,
            );
        }
        println!("✓ {size}×{size}");
    }
    let ico = std::fs::File::create(out.join("eqo-legato.ico")).map_err(|e| e.to_string())?;
    image::codecs::ico::IcoEncoder::new(ico).encode_images(&frames).map_err(|e| e.to_string())?;
    println!("✓ eqo-legato.ico ({} boyut), eqo-legato-sembol.png", frames.len());
    Ok(())
}
