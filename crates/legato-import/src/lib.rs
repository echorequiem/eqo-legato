//! # legato-import
//!
//! MIDI (`.mid`) ve MusicXML (`.musicxml`, `.xml`, `.mxl`) dosyalarını
//! [`legato_core::Timeline`] yapısına dönüştürür.
//!
//! Biçim, dosya uzantısına değil **içeriğe** bakılarak belirlenir; yanlış
//! uzantılı dosyalar da açılır. Hiçbir girdi bu crate'i çökertemez: her sorun
//! [`ImportError`] olarak döner.

mod midi;
mod musicxml;
pub mod tempo;

use std::path::Path;

use legato_core::Timeline;

/// İçe aktarma ayarları.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ImportOptions {
    /// Fermata uzatma çarpanı. `None`: fermata türüne göre MuseScore varsayılanları
    /// (normal ×2, kısa ×1.5, uzun ×3 …); `Some(x)`: tüm fermatalar için ×x.
    pub fermata_factor: Option<f64>,
}

/// Dosya biçimi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Midi,
    MusicXml,
    /// Sıkıştırılmış MusicXML (zip).
    Mxl,
}

/// İçe aktarılmış eser.
#[derive(Debug, Clone)]
pub struct Song {
    pub timeline: Timeline,
    pub title: Option<String>,
    pub composer: Option<String>,
    pub format: Format,
    /// Eserin başındaki tempo (dakikadaki dörtlük).
    pub initial_bpm: f64,
}

#[derive(Debug, thiserror::Error)]
pub enum ImportError {
    #[error("dosya okunamadı: {0}")]
    Io(#[from] std::io::Error),
    #[error("dosya çok büyük ({0} MB); en fazla {max} MB desteklenir", max = MAX_FILE_BYTES / 1_000_000)]
    TooLarge(u64),
    #[error("dosya biçimi tanınmadı (MIDI, MusicXML ya da MXL bekleniyordu)")]
    UnknownFormat,
    #[error("MIDI dosyası bozuk: {0}")]
    Midi(String),
    #[error("MusicXML dosyası bozuk: {0}")]
    Xml(String),
    #[error("MXL arşivi bozuk: {0}")]
    Mxl(String),
    #[error("desteklenmiyor: {0}")]
    Unsupported(String),
    #[error("dosyada çalınacak nota bulunamadı")]
    Empty,
}

/// Okunacak en büyük dosya boyutu (zip içinden açılan dosya için de geçerli).
pub const MAX_FILE_BYTES: u64 = 256_000_000;

/// Dosyayı okuyup içe aktarır.
pub fn load(path: impl AsRef<Path>, options: &ImportOptions) -> Result<Song, ImportError> {
    let path = path.as_ref();
    let size = std::fs::metadata(path)?.len();
    if size > MAX_FILE_BYTES {
        return Err(ImportError::TooLarge(size / 1_000_000));
    }
    from_bytes(&std::fs::read(path)?, options)
}

/// Bellekteki dosya içeriğini içe aktarır.
pub fn from_bytes(bytes: &[u8], options: &ImportOptions) -> Result<Song, ImportError> {
    let song = match detect(bytes) {
        Some(Format::Midi) => midi::parse(bytes)?,
        Some(Format::Mxl) => {
            let xml = musicxml::unzip_mxl(bytes)?;
            let mut song = musicxml::parse(&xml, options)?;
            song.format = Format::Mxl;
            song
        }
        Some(Format::MusicXml) => musicxml::parse(bytes, options)?,
        None => return Err(ImportError::UnknownFormat),
    };
    if song.timeline.notes().is_empty() {
        return Err(ImportError::Empty);
    }
    Ok(song)
}

/// İlk baytlara bakarak biçimi tahmin eder.
#[must_use]
pub fn detect(bytes: &[u8]) -> Option<Format> {
    if bytes.starts_with(b"MThd") {
        return Some(Format::Midi);
    }
    // RIFF sarmalı MIDI (.rmi): içindeki MThd'den itibaren.
    if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"RMID") {
        return Some(Format::Midi);
    }
    if bytes.starts_with(b"PK\x03\x04") {
        return Some(Format::Mxl);
    }
    let text = musicxml::decode_text(bytes.get(..bytes.len().min(4096)).unwrap_or_default());
    let head = text.trim_start();
    if head.starts_with('<') && (head.contains("score-partwise") || head.contains("score-timewise")) {
        return Some(Format::MusicXml);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_formats() {
        assert_eq!(detect(b"MThd\0\0\0\x06"), Some(Format::Midi));
        assert_eq!(detect(b"PK\x03\x04rest"), Some(Format::Mxl));
        assert_eq!(detect(b"\xEF\xBB\xBF<?xml version=\"1.0\"?><score-partwise>"), Some(Format::MusicXml));
        assert_eq!(detect(b"hello"), None);
        assert_eq!(detect(b""), None);
    }

    /// Rastgele / kesilmiş girdiler hiçbir zaman paniğe yol açmamalı.
    #[test]
    fn garbage_never_panics() {
        let mut seed: u64 = 0x9E37_79B9_7F4A_7C15;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let prefixes: [&[u8]; 4] = [b"MThd", b"PK\x03\x04", b"<score-partwise>", b""];
        for prefix in prefixes {
            for len in [0usize, 1, 7, 14, 64, 300] {
                for _ in 0..50 {
                    let mut bytes = prefix.to_vec();
                    bytes.extend((0..len).map(|_| (next() & 0xFF) as u8));
                    let _ = from_bytes(&bytes, &ImportOptions::default());
                }
            }
        }
    }
}
