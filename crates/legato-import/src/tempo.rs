//! Tempo haritası: dörtlük nota cinsinden konumu saniyeye çevirir.
//!
//! Tempo değişimleri ve fermata gibi "zamanı esneten" aralıklar parçalı-sabit
//! bir hız fonksiyonu olarak tutulur; her dönüşüm tek bir ikili aramadır.

/// Tempo bilgisi olmayan dosyalar için varsayılan (MuseScore ile aynı).
pub const DEFAULT_BPM: f64 = 120.0;

/// Kabul edilen tempo aralığı; bunun dışındaki değerler bozuk veri sayılır.
const BPM_RANGE: std::ops::RangeInclusive<f64> = 1.0..=2000.0;

#[derive(Debug, Clone, Copy)]
struct Segment {
    /// Parçanın başladığı konum (dörtlük).
    q: f64,
    /// Bu konuma karşılık gelen zaman (saniye).
    sec: f64,
    /// Dörtlük başına saniye.
    spq: f64,
}

/// Dörtlük konumu → saniye dönüştürücüsü.
#[derive(Debug, Clone)]
pub struct TempoMap {
    segments: Vec<Segment>,
}

impl TempoMap {
    /// `tempos`: (konum, dakikadaki dörtlük sayısı).
    /// `stretches`: (başlangıç, bitiş, çarpan) — ör. fermata için ×2.
    /// Örtüşen esnetmelerde en büyük çarpan geçerlidir (çarpılmaz).
    #[must_use]
    pub fn new(tempos: &[(f64, f64)], stretches: &[(f64, f64, f64)]) -> Self {
        let mut tempos: Vec<(f64, f64)> =
            tempos.iter().copied().filter(|&(q, bpm)| q.is_finite() && q >= 0.0 && BPM_RANGE.contains(&bpm)).collect();
        tempos.sort_by(|a, b| a.0.total_cmp(&b.0));

        let stretches: Vec<(f64, f64, f64)> = stretches
            .iter()
            .copied()
            .filter(|&(s, e, f)| s.is_finite() && e.is_finite() && s >= 0.0 && e > s && f.is_finite() && f > 0.0)
            .collect();

        let mut breaks: Vec<f64> = std::iter::once(0.0)
            .chain(tempos.iter().map(|t| t.0))
            .chain(stretches.iter().flat_map(|&(s, e, _)| [s, e]))
            .collect();
        breaks.sort_by(f64::total_cmp);
        breaks.dedup_by(|a, b| (*a - *b).abs() < 1e-9);

        let mut segments = Vec::with_capacity(breaks.len());
        let mut sec = 0.0;
        let mut prev: Option<Segment> = None;
        for q in breaks {
            if let Some(p) = prev {
                sec = p.sec + (q - p.q) * p.spq;
            }
            // Bu noktada geçerli tempo: konumu <= q olan son tempo olayı.
            let idx = tempos.partition_point(|t| t.0 <= q + 1e-9);
            let bpm = idx.checked_sub(1).and_then(|i| tempos.get(i)).map_or(DEFAULT_BPM, |t| t.1);
            let factor = stretches
                .iter()
                .filter(|&&(s, e, _)| s <= q + 1e-9 && q + 1e-9 < e)
                .map(|&(_, _, f)| f)
                .fold(1.0, f64::max);
            let seg = Segment { q, sec, spq: 60.0 / bpm * factor };
            segments.push(seg);
            prev = Some(seg);
        }
        Self { segments }
    }

    /// Sabit tempolu harita.
    #[must_use]
    pub fn constant(bpm: f64) -> Self {
        Self::new(&[(0.0, bpm)], &[])
    }

    /// `q` dörtlük konumunun saniye karşılığı. Negatif konumlar 0'a kırpılır.
    #[must_use]
    pub fn seconds(&self, q: f64) -> f64 {
        let q = q.max(0.0);
        let i = self.segments.partition_point(|s| s.q <= q);
        match i.checked_sub(1).and_then(|i| self.segments.get(i)) {
            Some(s) => s.sec + (q - s.q) * s.spq,
            None => q * 60.0 / DEFAULT_BPM,
        }
    }

    /// Eserin başındaki tempo (dakikadaki dörtlük).
    #[must_use]
    pub fn initial_bpm(&self) -> f64 {
        self.segments.first().map_or(DEFAULT_BPM, |s| 60.0 / s.spq)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn default_is_120() {
        let m = TempoMap::new(&[], &[]);
        assert!(close(m.seconds(4.0), 2.0));
    }

    #[test]
    fn tempo_change() {
        // 60 BPM'de 2 dörtlük = 2 sn, sonra 120 BPM'de 2 dörtlük = 1 sn.
        let m = TempoMap::new(&[(0.0, 60.0), (2.0, 120.0)], &[]);
        assert!(close(m.seconds(2.0), 2.0));
        assert!(close(m.seconds(4.0), 3.0));
        assert!(close(m.seconds(1.0), 1.0));
    }

    #[test]
    fn fermata_stretch() {
        // 120 BPM; 1–2 arası ×2 esnetilir: 0.5 + 1.0 + 0.5.
        let m = TempoMap::new(&[(0.0, 120.0)], &[(1.0, 2.0, 2.0)]);
        assert!(close(m.seconds(1.0), 0.5));
        assert!(close(m.seconds(2.0), 1.5));
        assert!(close(m.seconds(3.0), 2.0));
    }

    #[test]
    fn overlapping_stretches_use_max() {
        let m = TempoMap::new(&[(0.0, 60.0)], &[(0.0, 1.0, 2.0), (0.0, 1.0, 3.0)]);
        assert!(close(m.seconds(1.0), 3.0));
    }

    #[test]
    fn invalid_values_are_ignored() {
        let m = TempoMap::new(&[(0.0, 0.0), (1.0, f64::NAN), (-1.0, 60.0)], &[(2.0, 1.0, 5.0)]);
        assert!(close(m.seconds(2.0), 1.0));
    }
}
