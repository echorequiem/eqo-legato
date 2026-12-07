//! Zaman çizelgesi: tüm zamanlar saniye cinsindendir (tempo haritası içe aktarmada uygulanır).

use std::ops::Range;

/// Tek bir çalınan nota.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Note {
    /// Başlangıç zamanı (saniye).
    pub start: f64,
    /// Bitiş zamanı (saniye). Her zaman `start`'tan büyüktür.
    pub end: f64,
    /// MIDI perde numarası (0–127; piyano 21–108).
    pub pitch: u8,
    /// Vuruş gücü (1–127).
    pub velocity: u8,
    /// Kaynak iz / parti numarası (renklendirme için).
    pub track: u16,
    /// MIDI kanalı (0–15).
    pub channel: u8,
}

impl Note {
    /// Notanın süresi (saniye).
    #[must_use]
    pub fn duration(&self) -> f64 {
        self.end - self.start
    }
}

/// Sustain pedalının basılı kaldığı aralık.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PedalSpan {
    pub start: f64,
    pub end: f64,
}

/// Bir eserin render'a hazır, değişmez hâli.
///
/// Notalar başlangıç zamanına göre sıralıdır; bu sayede herhangi bir anda
/// görünür notalar ikili aramayla bulunur (`O(log n)`).
#[derive(Debug, Clone, Default)]
pub struct Timeline {
    notes: Vec<Note>,
    pedal: Vec<PedalSpan>,
    duration: f64,
    longest_note: f64,
}

impl Timeline {
    /// Notalardan zaman çizelgesi kurar. Geçersiz notalar (sıfır/negatif süre,
    /// sonlu olmayan zaman, 127 üstü perde) sessizce atlanır; böylece bozuk
    /// dosyalar render motorunu asla çökertmez.
    #[must_use]
    pub fn new(notes: impl IntoIterator<Item = Note>, pedal: impl IntoIterator<Item = PedalSpan>) -> Self {
        let mut notes: Vec<Note> = notes
            .into_iter()
            .filter(|n| n.start.is_finite() && n.end.is_finite() && n.start >= 0.0 && n.end > n.start && n.pitch <= 127)
            .collect();
        notes.sort_by(|a, b| a.start.total_cmp(&b.start).then(a.pitch.cmp(&b.pitch)));

        let mut pedal: Vec<PedalSpan> =
            pedal.into_iter().filter(|p| p.start.is_finite() && p.end.is_finite() && p.end > p.start).collect();
        pedal.sort_by(|a, b| a.start.total_cmp(&b.start));

        let note_end = notes.iter().map(|n| n.end).fold(0.0, f64::max);
        let pedal_end = pedal.iter().map(|p| p.end).fold(0.0, f64::max);
        let longest_note = notes.iter().map(Note::duration).fold(0.0, f64::max);

        Self { notes, pedal, duration: note_end.max(pedal_end), longest_note }
    }

    /// Başlangıca göre sıralı tüm notalar.
    #[must_use]
    pub fn notes(&self) -> &[Note] {
        &self.notes
    }

    /// Başlangıca göre sıralı pedal aralıkları.
    #[must_use]
    pub fn pedal(&self) -> &[PedalSpan] {
        &self.pedal
    }

    /// Eserin toplam süresi (son notanın / pedalın bittiği an).
    #[must_use]
    pub fn duration(&self) -> f64 {
        self.duration
    }

    /// `[t0, t1)` aralığıyla kesişebilecek notaların indeks aralığı.
    ///
    /// Sonuç bir **üst kümedir**: aralıktaki her nota kesinlikle içindedir,
    /// birkaç fazladan nota olabilir (GPU bunları zaten ekran dışında eler).
    /// Bu sayede her kare için yalnızca iki ikili arama yapılır.
    #[must_use]
    pub fn visible_range(&self, t0: f64, t1: f64) -> Range<usize> {
        // `start < t0 - en_uzun` olan bir nota `end <= start + en_uzun < t0` olduğundan
        // aralığa giremez; bu yüzden alt sınır tek bir ikili aramayla bulunur.
        let lo = self.notes.partition_point(|n| n.start < t0 - self.longest_note);
        let hi = self.notes.partition_point(|n| n.start < t1);
        lo..hi.max(lo)
    }

    /// `t` anında sustain pedalı basılı mı?
    #[must_use]
    pub fn pedal_down(&self, t: f64) -> bool {
        let i = self.pedal.partition_point(|p| p.start <= t);
        i > 0 && self.pedal.get(i - 1).is_some_and(|p| t < p.end)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    fn n(start: f64, end: f64, pitch: u8) -> Note {
        Note { start, end, pitch, velocity: 80, track: 0, channel: 0 }
    }

    #[test]
    fn sorts_and_filters_invalid_notes() {
        let tl = Timeline::new(
            [n(2.0, 3.0, 60), n(0.0, 1.0, 62), n(1.0, 1.0, 64), n(f64::NAN, 1.0, 65), n(0.5, 0.2, 66)],
            [],
        );
        assert_eq!(tl.notes().len(), 2);
        assert_eq!(tl.notes()[0].pitch, 62);
        assert!((tl.duration() - 3.0).abs() < 1e-9);
    }

    #[test]
    fn visible_range_contains_every_overlapping_note() {
        // Uzun bir nota ekranın üstünden başlayıp hâlâ çalıyor olabilir.
        let notes: Vec<Note> = (0..200).map(|i| n(f64::from(i) * 0.1, f64::from(i) * 0.1 + 0.05, 60)).collect();
        let mut all = notes.clone();
        all.push(n(1.0, 15.0, 40)); // çok uzun nota
        let tl = Timeline::new(all, []);

        for &(t0, t1) in &[(0.0, 2.0), (5.0, 7.5), (14.0, 16.0), (19.0, 30.0), (-1.0, 0.01)] {
            let r = tl.visible_range(t0, t1);
            for (i, note) in tl.notes().iter().enumerate() {
                let overlaps = note.start < t1 && note.end > t0;
                if overlaps {
                    assert!(r.contains(&i), "nota {i} ({note:?}) [{t0},{t1}) aralığında eksik");
                }
            }
        }
    }

    #[test]
    fn empty_timeline_is_safe() {
        let tl = Timeline::new([], []);
        assert_eq!(tl.visible_range(0.0, 10.0), 0..0);
        assert!(!tl.pedal_down(1.0));
        assert!(tl.duration().abs() < f64::EPSILON);
    }

    #[test]
    fn pedal_lookup() {
        let tl = Timeline::new([], [PedalSpan { start: 1.0, end: 2.0 }, PedalSpan { start: 3.0, end: 4.0 }]);
        assert!(!tl.pedal_down(0.5));
        assert!(tl.pedal_down(1.0));
        assert!(tl.pedal_down(1.99));
        assert!(!tl.pedal_down(2.0));
        assert!(tl.pedal_down(3.5));
        assert!(!tl.pedal_down(4.5));
    }
}
