//! 88 tuşlu piyano düzeni: tuş türleri ve yatay konumlar.
//!
//! Konumlar "beyaz tuş genişliği" biriminde verilir; render motoru bunu ekran
//! genişliğine ölçekler. Siyah tuşlar gerçek piyanodaki gibi hafif kaydırılır.

/// Piyanonun en pes tuşu (A0).
pub const LOWEST: u8 = 21;
/// Piyanonun en tiz tuşu (C8).
pub const HIGHEST: u8 = 108;
/// 88 tuşlu piyanodaki beyaz tuş sayısı.
pub const WHITE_KEY_COUNT: u32 = 52;
/// Siyah tuş genişliği / beyaz tuş genişliği.
pub const BLACK_WIDTH_RATIO: f32 = 0.58;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyKind {
    White,
    Black,
}

/// Bir tuşun klavyedeki yeri.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Key {
    pub pitch: u8,
    pub kind: KeyKind,
    /// Sol kenarın konumu (beyaz tuş biriminde, A0'ın sol kenarı = 0).
    pub x: f32,
    /// Genişlik (beyaz tuş biriminde).
    pub width: f32,
}

/// Perde siyah tuş mu?
#[must_use]
pub const fn is_black(pitch: u8) -> bool {
    matches!(pitch % 12, 1 | 3 | 6 | 8 | 10)
}

/// Siyah tuşun, solundaki beyaz tuşun sağ kenarına göre merkez kayması.
/// Gerçek piyanolarda C#/D# ve F#/G#/A# grupları içe doğru toplanır.
const fn black_offset(pitch: u8) -> f32 {
    match pitch % 12 {
        1 => -0.07, // C#
        3 => 0.07,  // D#
        6 => -0.09, // F#
        8 => 0.0,   // G#
        _ => 0.09,  // A#
    }
}

/// `pitch` (21–108) için tuş bilgisi; aralık dışıysa `None`.
#[must_use]
pub fn key(pitch: u8) -> Option<Key> {
    if !(LOWEST..=HIGHEST).contains(&pitch) {
        return None;
    }
    // A0'dan bu perdeye kadar (hariç) kaç beyaz tuş var?
    let whites_before = (LOWEST..pitch).filter(|&p| !is_black(p)).count() as f32;
    Some(if is_black(pitch) {
        let center = whites_before + black_offset(pitch);
        Key { pitch, kind: KeyKind::Black, x: center - BLACK_WIDTH_RATIO / 2.0, width: BLACK_WIDTH_RATIO }
    } else {
        Key { pitch, kind: KeyKind::White, x: whites_before, width: 1.0 }
    })
}

/// 88 tuşun tamamı, perdeye göre sıralı.
pub fn all_keys() -> impl Iterator<Item = Key> {
    (LOWEST..=HIGHEST).filter_map(key)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn eighty_eight_keys_fifty_two_white() {
        assert_eq!(all_keys().count(), 88);
        assert_eq!(all_keys().filter(|k| k.kind == KeyKind::White).count() as u32, WHITE_KEY_COUNT);
    }

    #[test]
    fn white_keys_are_contiguous() {
        let whites: Vec<Key> = all_keys().filter(|k| k.kind == KeyKind::White).collect();
        for pair in whites.windows(2) {
            if let [a, b] = pair {
                assert!((a.x + a.width - b.x).abs() < 1e-6);
            }
        }
        let last = whites.last().unwrap();
        assert!((last.x + last.width - WHITE_KEY_COUNT as f32).abs() < 1e-6);
    }

    #[test]
    fn black_keys_sit_between_neighbours() {
        for k in all_keys().filter(|k| k.kind == KeyKind::Black) {
            let left = key(k.pitch - 1).unwrap();
            let right = key(k.pitch + 1).unwrap();
            assert!(k.x > left.x && k.x + k.width < right.x + right.width, "{k:?}");
        }
    }

    #[test]
    fn out_of_range_is_none() {
        assert!(key(20).is_none());
        assert!(key(109).is_none());
        assert!(key(60).is_some());
    }
}
