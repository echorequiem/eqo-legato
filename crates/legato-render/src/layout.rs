//! Ekran yerleşimi: klavyenin ve nota sütunlarının piksel koordinatları.
//! GPU'dan bağımsızdır, bu yüzden birim testleriyle doğrulanır.
//!
//! Tuş kenarları tam piksellere oturtulur: tuş araları her çözünürlükte aynı
//! genişlikte ve aynı koyulukta görünür (kesirli kenarların yumuşatılması
//! bazı aralıkları ince, bazılarını kalın gösterirdi).
//!
//! Klavye 88 tuşun tamamını ya da yalnızca bir bölümünü (ör. eserde çalınan oktavlar)
//! gösterebilir; görünen bölüm ekranın genişliğine yayılır.

use legato_core::keyboard::{self, Key, KeyKind};

use crate::Style;

/// Bir çözünürlük için hesaplanmış yerleşim (piksel).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Layout {
    pub width: f32,
    pub height: f32,
    /// Beyaz tuş genişliği (ortalama; tek tek tuşlar tam piksele yuvarlanır).
    pub white_w: f32,
    /// Klavyenin üst kenarı (notalar buraya düşer); tam piksel.
    pub keyboard_y: f32,
    /// Beyaz tuş yüksekliği.
    pub key_h: f32,
    /// Siyah tuş yüksekliği.
    pub black_h: f32,
    /// Notaların düşüş hızı (piksel / saniye).
    pub px_per_sec: f32,
    /// Beyaz tuş notalarının genişliği (piksel); siyah tuş notaları daha dar.
    pub note_w: f32,
    /// 1080p'ye göre ölçek (ince çizgiler ve parçacıklar bununla büyür).
    pub scale: f32,
    /// Beyaz tuşlar arasındaki boşluk (tam piksel).
    pub gap: f32,
    /// Görünen ilk beyaz tuşun A0'dan uzaklığı (beyaz tuş biriminde).
    pub first_white: f32,
    /// Görünen en pes ve en tiz tuş (ikisi de beyaz tuş).
    pub lowest: u8,
    pub highest: u8,
}

/// Siyah tuş notalarının beyaz tuş notalarına oranı.
const BLACK_NOTE_RATIO: f32 = 0.72;

impl Layout {
    /// 88 tuşun tamamını gösteren yerleşim.
    #[must_use]
    pub fn new(width: u32, height: u32, style: &Style) -> Self {
        Self::with_keys(width, height, style, (keyboard::LOWEST, keyboard::HIGHEST))
    }

    /// Yalnızca `lowest..=highest` tuşlarını gösteren yerleşim (iki uç da beyaz tuş olmalı;
    /// değilse en yakın beyaz tuşa genişletilir).
    #[must_use]
    pub fn with_keys(width: u32, height: u32, style: &Style, (lowest, highest): (u8, u8)) -> Self {
        let white_at = |p: u8| keyboard::key(p).map_or(0.0, |k| k.x);
        let mut lowest = lowest.clamp(keyboard::LOWEST, keyboard::HIGHEST);
        let mut highest = highest.clamp(lowest, keyboard::HIGHEST);
        while keyboard::is_black(lowest) {
            lowest -= 1;
        }
        while keyboard::is_black(highest) {
            highest += 1;
        }
        let first_white = white_at(lowest);
        let whites = white_at(highest) - first_white + 1.0;
        let (w, h) = (width as f32, height as f32);
        let white_w = w / whites;
        let key_h = (white_w * style.key_aspect).min(h * style.max_keyboard_fraction);
        let keyboard_y = (h - key_h).ceil();
        let key_h = h - keyboard_y;
        let scale = h.min(w) / 1080.0;
        Self {
            width: w,
            height: h,
            white_w,
            keyboard_y,
            key_h,
            black_h: (key_h * 0.64).round(),
            px_per_sec: keyboard_y / style.lookahead.max(0.1),
            note_w: white_w * style.note_width.clamp(0.2, 1.0),
            scale,
            gap: (white_w * 0.035).round().max(1.0),
            first_white,
            lowest,
            highest,
        }
    }

    /// Bu tuş klavyenin görünen bölümünde mi?
    #[must_use]
    pub fn shows(&self, pitch: u8) -> bool {
        (self.lowest..=self.highest).contains(&pitch)
    }

    /// Tuşun ekrandaki yatay yeri: (sol kenar, genişlik), tam piksel.
    /// Siyah tuşların hepsi aynı genişliktedir.
    #[must_use]
    pub fn key_span(&self, k: &Key) -> (f32, f32) {
        let ww = self.white_w;
        let x = k.x - self.first_white;
        match k.kind {
            KeyKind::White => {
                let x0 = (x * ww).round();
                let x1 = ((x + k.width) * ww).round();
                (x0, x1 - x0)
            }
            KeyKind::Black => {
                let bw = (k.width * ww).round().max(1.0);
                let center = (x + k.width * 0.5) * ww;
                ((center - bw * 0.5).round(), bw)
            }
        }
    }

    /// Notanın sütunu: (sol kenar, genişlik); tuşun ortasına hizalı. Görünen klavye
    /// aralığı dışındaki perdeler en yakın uca kırpılır, böylece hiçbir nota kaybolmaz.
    #[must_use]
    pub fn note_column(&self, pitch: u8) -> (f32, f32) {
        let pitch = pitch.clamp(self.lowest, self.highest);
        match keyboard::key(pitch) {
            Some(k) => {
                let w = if k.kind == KeyKind::White { self.note_w } else { self.note_w * BLACK_NOTE_RATIO };
                let (x, kw) = self.key_span(&k);
                // Beyaz tuşta sol kenardaki boşluk payı düşülerek görünen yüzeyin ortası.
                let gap = if k.kind == KeyKind::White { self.gap } else { 0.0 };
                let center = x + gap + (kw - gap) * 0.5;
                (center - w * 0.5, w)
            }
            None => (0.0, self.note_w),
        }
    }
}

/// Eserde çalınan tuşları kapsayan klavye bölümü: en pes ve en tiz notanın iki yanında birer
/// beyaz tuş pay bırakılır, uçlar beyaz tuşa oturtulur. Bölüm en az iki oktav genişliğindedir
/// (çok dar bir aralıkta tuşlar aşırı iri görünür). Hiç nota yoksa bütün klavye.
#[must_use]
pub fn played_keys(pitches: impl IntoIterator<Item = u8>) -> (u8, u8) {
    const MIN_SPAN: u8 = 24;
    let (lo, hi) = pitches.into_iter().fold((u8::MAX, u8::MIN), |(lo, hi), p| (lo.min(p), hi.max(p)));
    if lo > hi {
        return (keyboard::LOWEST, keyboard::HIGHEST);
    }
    let clamp = |p: u8| p.clamp(keyboard::LOWEST, keyboard::HIGHEST);
    // Bir sonraki / önceki beyaz tuş (pay), sonra beyaz tuşa oturt.
    let down = |p: u8| {
        let mut p = clamp(p.saturating_sub(1));
        while keyboard::is_black(p) && p > keyboard::LOWEST {
            p -= 1;
        }
        p
    };
    let up = |p: u8| {
        let mut p = clamp(p.saturating_add(1));
        while keyboard::is_black(p) && p < keyboard::HIGHEST {
            p += 1;
        }
        p
    };
    let (mut lo, mut hi) = (down(clamp(lo)), up(clamp(hi)));
    while hi - lo < MIN_SPAN && (lo > keyboard::LOWEST || hi < keyboard::HIGHEST) {
        lo = down(lo);
        hi = up(hi);
    }
    (lo, hi)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn played_keys_leave_a_key_of_room() {
        // C4–G5 çalınıyor: iki yanda birer beyaz tuş pay (B3 ve A5); iki oktava tamamlanır.
        let (lo, hi) = played_keys([60, 79]);
        assert!(lo <= 59 && hi >= 81 && hi - lo >= 24, "{lo}–{hi}");
        assert!(!keyboard::is_black(lo) && !keyboard::is_black(hi));
        // Geniş aralıkta pay yalnızca bir tuştur.
        assert_eq!(played_keys([36, 96]), (35, 98));
        // Tek nota: iki oktava tamamlanır.
        let (lo, hi) = played_keys([64]);
        assert!(hi - lo >= 24 && lo <= 64 && hi >= 64);
        // Uçlarda piyanonun sınırına kırpılır.
        assert_eq!(played_keys([21, 108]), (21, 108));
        assert_eq!(played_keys(std::iter::empty()), (21, 108));
    }

    #[test]
    fn partial_keyboard_fills_the_width() {
        let l = Layout::with_keys(1080, 1920, &Style::default(), (48, 83));
        // C3–B5: üç oktav, 21 beyaz tuş ekranı tam doldurur.
        let c3 = keyboard::key(48).map(|k| l.key_span(&k));
        let b5 = keyboard::key(83).map(|k| l.key_span(&k));
        assert_eq!(c3.map(|s| s.0), Some(0.0));
        assert_eq!(b5.map(|s| s.0 + s.1), Some(1080.0));
        assert!(l.shows(60) && !l.shows(47) && !l.shows(84));
        // Aralık dışındaki notalar kenara kırpılır, ekrandan taşmaz.
        let (x, w) = l.note_column(20);
        assert!(x >= 0.0 && x + w <= 1080.0);
    }

    #[test]
    fn keyboard_fits_1080p() {
        let l = Layout::new(1920, 1080, &Style::default());
        assert!((l.white_w * keyboard::WHITE_KEY_COUNT as f32 - 1920.0).abs() < 1e-3);
        assert!(l.key_h > 100.0 && l.key_h <= 1080.0 * 0.22 + 1e-3);
        assert!((l.keyboard_y + l.key_h - 1080.0).abs() < 1e-3);
        assert!((l.keyboard_y - l.keyboard_y.round()).abs() < 1e-6);
    }

    #[test]
    fn columns_stay_on_screen() {
        let l = Layout::new(3840, 2160, &Style::default());
        for p in 0..=127u8 {
            let (x, w) = l.note_column(p);
            assert!(x >= 0.0 && x + w <= l.width + 1e-3, "perde {p}: {x} + {w}");
        }
    }

    #[test]
    fn keys_sit_on_whole_pixels_without_holes() {
        for (w, h) in [(1280, 720), (1920, 1080), (2560, 1440), (1080, 1920), (1000, 563)] {
            let l = Layout::new(w, h, &Style::default());
            let whites: Vec<(f32, f32)> =
                keyboard::all_keys().filter(|k| k.kind == KeyKind::White).map(|k| l.key_span(&k)).collect();
            // Beyaz tuşlar boşluksuz ve üst üste binmeden ekranı doldurur.
            let mut edge = 0.0;
            for &(x, kw) in &whites {
                assert!((x - edge).abs() < 1e-6 && x.fract() == 0.0 && kw.fract() == 0.0, "{w}x{h}: {x} {kw}");
                edge = x + kw;
            }
            assert!((edge - w as f32).abs() < 1e-6);
            // Bütün siyah tuşlar aynı genişlikte.
            let blacks: Vec<f32> =
                keyboard::all_keys().filter(|k| k.kind == KeyKind::Black).map(|k| l.key_span(&k).1).collect();
            assert!(blacks.windows(2).all(|p| p.first() == p.last()));
        }
    }

    #[test]
    fn portrait_keyboard_is_capped() {
        // 9:16 dikey videoda klavye ekranın tamamını kaplamamalı.
        let l = Layout::new(1080, 1920, &Style::default());
        assert!(l.key_h <= 1920.0 * 0.22 + 1e-3);
        assert!(l.px_per_sec > 0.0);
    }
}
