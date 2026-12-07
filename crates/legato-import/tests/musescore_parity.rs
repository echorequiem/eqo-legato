//! Aynı eserin MusicXML'i ile MuseScore'un ondan ürettiği MIDI'yi karşılaştırır.
//! MuseScore'un çalış biçimi referans kabul edilir: tempo, fermata, bağ, tril
//! ve pedal yorumumuz onunla birebir aynı olmalı.
//!
//! Hızlı testler `kisa.musicxml` (10 sn) kullanır. Büyük eserlerle yapılan uzun
//! testler varsayılan olarak atlanır: `cargo test -p legato-import -- --ignored`.
//! Uzun test, `tests/fixtures` içindeki her `<ad>.musicxml` dosyasını, yanında
//! `<ad>.musescore.mid` (MuseScore'un MIDI dışa aktarımı) ve `<ad>.mxl` varsa onlarla
//! karşılaştırır; yeni bir eser eklemek için bu üç dosyayı koymak yeter.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use std::path::PathBuf;

use legato_core::Note;
use legato_import::{Format, ImportOptions, load};

/// Nota başlangıçlarında kabul edilen en büyük fark (saniye).
const TOLERANCE: f64 = 0.003;

/// Test dosyasının yolu. Kök klasör çalışma anında alınır (`cargo test` ayarlar): proje
/// klasörü taşınsa ya da yeniden adlandırılsa da eski derlemedeki yol kullanılmaz.
fn fixture(name: &str) -> PathBuf {
    let root =
        std::env::var_os("CARGO_MANIFEST_DIR").map_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")), PathBuf::from);
    root.join("../../tests/fixtures").join(name)
}

/// `a`'daki her nota için `b`'de aynı perdede, başlangıcı `tol` saniyeden yakın,
/// henüz eşlenmemiş bir nota arar; bulunamayanları döndürür.
fn unmatched<'a>(a: &'a [Note], b: &[Note], tol: f64) -> Vec<&'a Note> {
    let mut used = vec![false; b.len()];
    a.iter()
        .filter(|n| {
            let hit = b
                .iter()
                .enumerate()
                .filter(|(i, m)| !used[*i] && m.pitch == n.pitch && (m.start - n.start).abs() < tol)
                .min_by(|x, y| (x.1.start - n.start).abs().total_cmp(&(y.1.start - n.start).abs()))
                .map(|(i, _)| i);
            match hit {
                Some(i) => {
                    used[i] = true;
                    false
                }
                None => true,
            }
        })
        .collect()
}

fn assert_matches_musescore(musicxml: &str, midi: &str) {
    let opts = ImportOptions::default();
    let xml = load(fixture(musicxml), &opts).unwrap();
    let mid = load(fixture(midi), &opts).unwrap();
    let (x, m) = (xml.timeline.notes(), mid.timeline.notes());

    let only_xml = unmatched(x, m, TOLERANCE);
    let only_mid = unmatched(m, x, TOLERANCE);
    for n in &only_xml {
        eprintln!("yalnız MusicXML: {:>8.3}-{:>8.3} perde {} porte {}", n.start, n.end, n.pitch, n.channel);
    }
    for n in &only_mid {
        eprintln!("yalnız MIDI    : {:>8.3}-{:>8.3} perde {} iz {}", n.start, n.end, n.pitch, n.track);
    }

    assert!(only_xml.is_empty() && only_mid.is_empty(), "{} / {} nota eşleşmedi", only_xml.len(), only_mid.len());
    assert_eq!(x.len(), m.len());
    assert!((xml.timeline.duration() - mid.timeline.duration()).abs() < 0.01);
    assert_eq!(xml.timeline.pedal().len(), mid.timeline.pedal().len());
}

fn assert_mxl_equals_musicxml(musicxml: &str, mxl: &str) {
    let opts = ImportOptions::default();
    let xml = load(fixture(musicxml), &opts).unwrap();
    let zipped = load(fixture(mxl), &opts).unwrap();
    assert_eq!(zipped.format, Format::Mxl);
    assert_eq!(xml.timeline.notes(), zipped.timeline.notes());
    assert_eq!(xml.timeline.pedal(), zipped.timeline.pedal());
    assert_eq!(xml.title, zipped.title);
}

#[test]
fn kisa_matches_musescore() {
    assert_matches_musescore("kisa.musicxml", "kisa.musescore.mid");
}

#[test]
fn kisa_mxl_equals_musicxml() {
    assert_mxl_equals_musicxml("kisa.musicxml", "kisa.mxl");
}

/// Hızlı testlerin kullandığı `kisa` dışındaki eserlerin adları (uzantısız).
fn large_pieces() -> Vec<String> {
    let dir = fixture("");
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|entry| {
            let name = entry.ok()?.file_name().into_string().ok()?;
            name.strip_suffix(".musicxml").map(str::to_owned)
        })
        .filter(|name| name != "kisa")
        .collect();
    names.sort();
    names
}

#[test]
#[ignore = "uzun test (büyük eserler): cargo test -- --ignored"]
fn large_pieces_match_musescore() {
    for name in large_pieces() {
        let mid = format!("{name}.musescore.mid");
        if fixture(&mid).exists() {
            assert_matches_musescore(&format!("{name}.musicxml"), &mid);
        }
    }
}

#[test]
#[ignore = "uzun test (büyük eserler): cargo test -- --ignored"]
fn large_pieces_mxl_equals_musicxml() {
    for name in large_pieces() {
        let mxl = format!("{name}.mxl");
        if fixture(&mxl).exists() {
            assert_mxl_equals_musicxml(&format!("{name}.musicxml"), &mxl);
        }
    }
}
