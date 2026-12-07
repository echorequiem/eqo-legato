//! MusicXML (partwise) ve MXL ayrıştırıcısı.
//!
//! İki aşamada çalışır:
//! 1. Her parti ölçü ölçü okunur; olaylar ölçü içi konumlarıyla (dörtlük) saklanır.
//! 2. Tekrar işaretlerine göre çalınış sırası çıkarılır, ölçüler arka arkaya
//!    dizilir, bağlar birleştirilir ve tempo haritasıyla saniyeye çevrilir.
//!
//! Desteklenenler: akor, çoklu ses (backup/forward), bağ (tie), triole vb.,
//! tekrar + volta (1./2. son), fermata, tempo (`<sound tempo>` / metronom),
//! dinamik (`<sound dynamics>`, `<note dynamics>`), pedal, transpoze,
//! tril (dalgalı çizgi dahil) ve mordent — MuseScore'un çalış biçimiyle.
//! Henüz desteklenmeyenler: çarpma notaları (grace), grupetto (turn),
//! D.C. / D.S. / Coda atlamaları.

use std::collections::HashMap;
use std::io::{Cursor, Read};

use legato_core::{Note, PedalSpan, Timeline};
use roxmltree::{Document, Node, ParsingOptions};

use crate::tempo::TempoMap;
use crate::{Format, ImportError, ImportOptions, MAX_FILE_BYTES, Song};

/// Konum karşılaştırmalarında kullanılan tolerans (dörtlük).
const EPS: f64 = 1e-6;
/// Bozuk tekrar işaretlerinin sonsuz döngüye sokmaması için çalınacak en fazla ölçü.
const MAX_PLAYED_MEASURES: usize = 100_000;
/// Dinamik bilgisi yoksa kullanılan vuruş gücü.
const DEFAULT_VELOCITY: u8 = 80;

// ---------------------------------------------------------------------------
// Metin çözme ve MXL
// ---------------------------------------------------------------------------

/// UTF-8 (BOM'lu/BOM'suz) ve UTF-16 (LE/BE) metni çözer.
pub(crate) fn decode_text(bytes: &[u8]) -> String {
    let utf16 = |be: bool| {
        let units = bytes
            .get(2..)
            .unwrap_or_default()
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&pair| if be { u16::from_be_bytes(pair) } else { u16::from_le_bytes(pair) });
        char::decode_utf16(units).map(|c| c.unwrap_or('\u{FFFD}')).collect()
    };
    match bytes {
        [0xFF, 0xFE, ..] => utf16(false),
        [0xFE, 0xFF, ..] => utf16(true),
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    }
}

/// MXL arşivinden ana MusicXML dosyasını çıkarır.
pub(crate) fn unzip_mxl(bytes: &[u8]) -> Result<Vec<u8>, ImportError> {
    let err = |e: zip::result::ZipError| ImportError::Mxl(e.to_string());
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(err)?;

    let read_entry = |zip: &mut zip::ZipArchive<Cursor<&[u8]>>, name: &str| -> Result<Vec<u8>, ImportError> {
        let entry = zip.by_name(name).map_err(err)?;
        let mut out = Vec::new();
        // Zip bombasına karşı: açılan boyut sınırlı.
        entry.take(MAX_FILE_BYTES + 1).read_to_end(&mut out)?;
        if out.len() as u64 > MAX_FILE_BYTES {
            return Err(ImportError::TooLarge(out.len() as u64 / 1_000_000));
        }
        Ok(out)
    };

    // 1) META-INF/container.xml içindeki rootfile.
    let rootfile = read_entry(&mut zip, "META-INF/container.xml").ok().and_then(|c| {
        let text = decode_text(&c);
        let doc = Document::parse(&text).ok()?;
        doc.descendants()
            .filter(|n| n.has_tag_name("rootfile"))
            .find(|n| n.attribute("media-type").is_none_or(|m| m.contains("musicxml")))
            .and_then(|n| n.attribute("full-path"))
            .map(str::to_owned)
    });
    // 2) Yoksa META-INF dışındaki ilk .musicxml / .xml.
    let name = rootfile
        .or_else(|| {
            zip.file_names()
                .filter(|n| !n.starts_with("META-INF"))
                .find(|n| {
                    let l = n.to_ascii_lowercase();
                    l.ends_with(".musicxml") || l.ends_with(".xml")
                })
                .map(str::to_owned)
        })
        .ok_or_else(|| ImportError::Mxl("arşivde MusicXML dosyası yok".into()))?;
    read_entry(&mut zip, &name)
}

// ---------------------------------------------------------------------------
// 1. aşama: partileri ölçü ölçü okuma
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
enum PedalEvent {
    Down,
    Up,
    /// Kaldırıp hemen yeniden basma.
    Change,
}

/// Çalınırken birden fazla notaya açılan süslemeler (MuseScore'un çalış biçimiyle).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ornament {
    /// Ana nota ile üst komşu arasında 32'liklerle gidip gelme.
    Trill { upper: i32 },
    /// Ana – komşu – ana (mordent: alt komşu, inverted-mordent: üst komşu).
    Mordent { other: i32 },
}

/// Süsleme notalarının süresi (dörtlük cinsinden; 32'lik).
const ORNAMENT_STEP: f64 = 0.125;
/// Tek bir süslemenin açılabileceği en fazla nota.
const MAX_ORNAMENT_NOTES: usize = 4096;

#[derive(Debug, Clone, Copy)]
struct RawNote {
    pos: f64,
    dur: f64,
    pitch: i32,
    staff: u8,
    tie_start: bool,
    tie_stop: bool,
    dynamics: Option<f64>,
    ornament: Option<Ornament>,
}

/// Yazılı perde: MIDI numarası ve süsleme komşusunu bulmak için basamak bilgisi.
#[derive(Debug, Clone, Copy)]
struct Pitch {
    midi: i32,
    /// Do=0 … Si=6
    step: i32,
    octave: i32,
}

#[derive(Debug, Default)]
struct Measure {
    len: f64,
    notes: Vec<RawNote>,
    tempos: Vec<(f64, f64)>,
    dynamics: Vec<(f64, f64)>,
    pedals: Vec<(f64, PedalEvent)>,
    /// (konum, nota süresi, varsayılan uzatma çarpanı)
    fermatas: Vec<(f64, f64, f64)>,
    /// Nota/sus başlangıçları (fermatanın nerede biteceğini bulmak için).
    onsets: Vec<f64>,
    repeat_forward: bool,
    /// Geri dönüş tekrarı ve toplam çalınma sayısı.
    repeat_backward: Option<u32>,
    /// Bu ölçüde başlayan voltanın numaraları (ör. "1, 2").
    ending_start: Option<Vec<u32>>,
    ending_stop: bool,
}

/// Bir partinin okuma sırasında taşıdığı durum (ölçüler arası korunur).
#[derive(Debug)]
struct PartState {
    divisions: f64,
    transpose: i32,
    /// Ölçü boşsa kullanılacak uzunluk (dörtlük).
    time_signature_len: f64,
    /// Donanıma göre her basamağın (Do…Si) değiştirici işareti.
    key_alter: [i32; 7],
    /// Dalgalı tril çizgisi açık olan (porte, ses) çiftleri.
    wavy_lines: Vec<(u8, String)>,
}

fn text_of<'a>(node: Node<'a, '_>, child: &str) -> Option<&'a str> {
    node.children().find(|c| c.has_tag_name(child)).and_then(|c| c.text()).map(str::trim)
}

fn num_of(node: Node<'_, '_>, child: &str) -> Option<f64> {
    text_of(node, child).and_then(|t| t.parse::<f64>().ok()).filter(|v| v.is_finite())
}

fn child<'a, 'i>(node: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    node.children().find(|c| c.has_tag_name(name))
}

fn parse_part(part: Node<'_, '_>) -> Vec<Measure> {
    let mut st =
        PartState { divisions: 1.0, transpose: 0, time_signature_len: 4.0, key_alter: [0; 7], wavy_lines: Vec::new() };
    part.children().filter(|n| n.has_tag_name("measure")).map(|m| parse_measure(m, &mut st)).collect()
}

fn parse_measure(measure: Node<'_, '_>, st: &mut PartState) -> Measure {
    let mut out = Measure::default();
    let mut cursor: f64 = 0.0;
    let mut max_cursor: f64 = 0.0;
    let mut last_note_start: f64 = 0.0;
    let to_q = |div: f64, st: &PartState| div / st.divisions;

    for el in measure.children().filter(Node::is_element) {
        match el.tag_name().name() {
            "attributes" => parse_attributes(el, st),
            "note" => {
                let is_chord = child(el, "chord").is_some();
                if child(el, "grace").is_some() {
                    continue; // süsleme notaları henüz desteklenmiyor (süreleri yoktur)
                }
                let dur = num_of(el, "duration").map_or(0.0, |d| to_q(d, st)).max(0.0);
                let pos = if is_chord { last_note_start } else { cursor };

                let notations: Vec<Node<'_, '_>> = el.children().filter(|c| c.has_tag_name("notations")).collect();
                if let Some(f) = notations.iter().find_map(|n| child(*n, "fermata"))
                    && dur > 0.0
                {
                    out.fermatas.push((pos, dur, fermata_stretch(f.text().unwrap_or_default())));
                }
                if !is_chord && dur > 0.0 {
                    out.onsets.push(pos);
                }

                let is_rest = child(el, "rest").is_some() || child(el, "cue").is_some();
                if !is_rest && let Some(pitch) = child(el, "pitch").and_then(|p| parse_pitch(p, st.transpose)) {
                    let staff = num_of(el, "staff").map_or(1, |s| s.clamp(1.0, 16.0) as u8);
                    let voice = text_of(el, "voice").unwrap_or("1").to_owned();
                    let ornament = parse_ornament(&notations, pitch, is_chord, (staff, voice), st);
                    let ties: Vec<&str> = el
                        .children()
                        .filter(|c| c.has_tag_name("tie"))
                        .filter_map(|c| c.attribute("type"))
                        .chain(
                            notations
                                .iter()
                                .flat_map(|n| n.children())
                                .filter(|c| c.has_tag_name("tied"))
                                .filter_map(|c| c.attribute("type")),
                        )
                        .collect();
                    out.notes.push(RawNote {
                        pos,
                        dur,
                        pitch: pitch.midi,
                        staff,
                        tie_start: ties.contains(&"start"),
                        tie_stop: ties.contains(&"stop"),
                        dynamics: el.attribute("dynamics").and_then(|d| d.parse().ok()),
                        ornament,
                    });
                }

                if !is_chord {
                    last_note_start = cursor;
                    cursor += dur;
                }
            }
            "backup" => cursor = (cursor - num_of(el, "duration").map_or(0.0, |d| to_q(d, st))).max(0.0),
            "forward" => cursor += num_of(el, "duration").map_or(0.0, |d| to_q(d, st)).max(0.0),
            "direction" => {
                let offset = num_of(el, "offset").map_or(0.0, |d| to_q(d, st));
                parse_direction(el, (cursor + offset).max(0.0), &mut out);
            }
            "sound" => parse_sound(el, cursor, &mut out),
            "barline" => parse_barline(el, &mut out),
            _ => {}
        }
        max_cursor = max_cursor.max(cursor);
    }

    out.len = if max_cursor > EPS { max_cursor } else { st.time_signature_len };
    out
}

/// Fermata türüne göre uzatma çarpanı (MuseScore 4 varsayılanları).
fn fermata_stretch(shape: &str) -> f64 {
    match shape.trim() {
        "angled" | "half-curve" => 1.5,
        "double-angled" => 1.25,
        "square" | "double-dot" => 3.0,
        "double-square" => 4.0,
        _ => 2.0, // normal (boş metin), curlew
    }
}

fn parse_attributes(el: Node<'_, '_>, st: &mut PartState) {
    if let Some(d) = num_of(el, "divisions").filter(|d| *d > 0.0) {
        st.divisions = d;
    }
    if let Some(t) = child(el, "transpose") {
        let chromatic = num_of(t, "chromatic").unwrap_or(0.0);
        let octave = num_of(t, "octave-change").unwrap_or(0.0);
        st.transpose = (chromatic + 12.0 * octave).round().clamp(-96.0, 96.0) as i32;
    }
    if let Some(fifths) = child(el, "key").and_then(|k| num_of(k, "fifths")) {
        let fifths = (fifths as i32).clamp(-7, 7);
        st.key_alter = [0; 7];
        // Diyez sırası: Fa Do Sol Re La Mi Si; bemol sırası: Si Mi La Re Sol Do Fa.
        const SHARPS: [usize; 7] = [3, 0, 4, 1, 5, 2, 6];
        const FLATS: [usize; 7] = [6, 2, 5, 1, 4, 0, 3];
        let order = if fifths > 0 { SHARPS } else { FLATS };
        let n = usize::try_from(fifths.unsigned_abs()).unwrap_or(0);
        for &s in order.iter().take(n) {
            if let Some(a) = st.key_alter.get_mut(s) {
                *a = fifths.signum();
            }
        }
    }
    if let Some(time) = child(el, "time") {
        // "3+2" gibi bileşik ölçü sayıları da toplanır.
        let beats: Option<f64> =
            text_of(time, "beats").map(|b| b.split('+').filter_map(|x| x.trim().parse::<f64>().ok()).sum());
        let beat_type = num_of(time, "beat-type").filter(|b| *b > 0.0);
        if let (Some(b), Some(bt)) = (beats, beat_type)
            && b > 0.0
        {
            st.time_signature_len = b * 4.0 / bt;
        }
    }
}

/// Basamakların (Do…Si) Do'ya uzaklığı (yarım ses).
const STEP_SEMITONES: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];

fn parse_pitch(p: Node<'_, '_>, transpose: i32) -> Option<Pitch> {
    let step = match text_of(p, "step")? {
        "C" => 0,
        "D" => 1,
        "E" => 2,
        "F" => 3,
        "G" => 4,
        "A" => 5,
        "B" => 6,
        _ => return None,
    };
    let alter = num_of(p, "alter").unwrap_or(0.0).round() as i32;
    let octave = (num_of(p, "octave")? as i32).clamp(-1, 10);
    let midi = midi_of(step, octave, alter, transpose)?;
    Some(Pitch { midi, step, octave })
}

fn midi_of(step: i32, octave: i32, alter: i32, transpose: i32) -> Option<i32> {
    let semis = STEP_SEMITONES.get(usize::try_from(step).ok()?)?;
    let midi = (octave + 1) * 12 + semis + alter + transpose;
    (0..=127).contains(&midi).then_some(midi)
}

/// Bir basamak yukarıdaki (`dir = 1`) ya da aşağıdaki (`dir = -1`) komşu nota.
/// Değiştirici: süslemedeki `<accidental-mark>`, yoksa donanım.
fn neighbor(p: Pitch, dir: i32, accidental: Option<i32>, st: &PartState) -> Option<i32> {
    let raw = p.step + dir;
    let (step, octave) = (raw.rem_euclid(7), p.octave + raw.div_euclid(7));
    let alter = accidental.or_else(|| st.key_alter.get(usize::try_from(step).ok()?).copied())?;
    midi_of(step, octave, alter, st.transpose)
}

fn parse_ornament(
    notations: &[Node<'_, '_>],
    pitch: Pitch,
    is_chord: bool,
    line_key: (u8, String),
    st: &mut PartState,
) -> Option<Ornament> {
    let (mut trill, mut wavy_start, mut wavy_stop) = (false, false, false);
    let mut mordent: Option<bool> = None; // Some(true) = inverted (üst komşu)
    let mut accidental: Option<i32> = None;

    for item in notations
        .iter()
        .flat_map(|n| n.children())
        .filter(|c| c.has_tag_name("ornaments"))
        .flat_map(|o| o.children())
        .filter(Node::is_element)
    {
        match item.tag_name().name() {
            "trill-mark" => trill = true,
            "wavy-line" => match item.attribute("type") {
                Some("start") => wavy_start = true,
                Some("stop") => wavy_stop = true,
                _ => {}
            },
            "mordent" => mordent = Some(false),
            "inverted-mordent" => mordent = Some(true),
            "accidental-mark" => {
                accidental = match item.text().map(str::trim) {
                    Some("sharp") => Some(1),
                    Some("flat") => Some(-1),
                    Some("natural") => Some(0),
                    Some("double-sharp" | "sharp-sharp") => Some(2),
                    Some("flat-flat") => Some(-2),
                    _ => None,
                }
            }
            _ => {}
        }
    }

    // Dalgalı çizgi, aynı porte ve seste sonraki notaları da trilli yapar.
    let line_open = st.wavy_lines.contains(&line_key);
    let trilled = trill || wavy_start || wavy_stop || (line_open && !is_chord);
    if wavy_start && !line_open {
        st.wavy_lines.push(line_key);
    } else if wavy_stop {
        st.wavy_lines.retain(|k| *k != line_key);
    }

    if trilled {
        return neighbor(pitch, 1, accidental, st).map(|upper| Ornament::Trill { upper });
    }
    let inverted = mordent?;
    neighbor(pitch, if inverted { 1 } else { -1 }, accidental, st).map(|other| Ornament::Mordent { other })
}

fn parse_direction(el: Node<'_, '_>, pos: f64, out: &mut Measure) {
    let mut had_sound_tempo = false;
    if let Some(sound) = child(el, "sound") {
        had_sound_tempo = sound.attribute("tempo").is_some();
        parse_sound(sound, pos, out);
    }
    for dt in el.children().filter(|c| c.has_tag_name("direction-type")) {
        for item in dt.children().filter(Node::is_element) {
            match item.tag_name().name() {
                "pedal" => {
                    let ev = match item.attribute("type") {
                        Some("start" | "resume") => Some(PedalEvent::Down),
                        Some("stop" | "discontinue") => Some(PedalEvent::Up),
                        Some("change") => Some(PedalEvent::Change),
                        _ => None,
                    };
                    if let Some(ev) = ev {
                        out.pedals.push((pos, ev));
                    }
                }
                "metronome" if !had_sound_tempo => {
                    if let Some(bpm) = metronome_bpm(item) {
                        out.tempos.push((pos, bpm));
                    }
                }
                _ => {}
            }
        }
    }
}

/// `<metronome>` işaretini dakikadaki dörtlük sayısına çevirir.
fn metronome_bpm(m: Node<'_, '_>) -> Option<f64> {
    let unit = match text_of(m, "beat-unit")? {
        "whole" => 4.0,
        "half" => 2.0,
        "quarter" => 1.0,
        "eighth" => 0.5,
        "16th" => 0.25,
        "32nd" => 0.125,
        _ => return None,
    };
    let dots = m.children().filter(|c| c.has_tag_name("beat-unit-dot")).count();
    let unit = (0..dots).fold((unit, unit), |(total, add), _| (total + add / 2.0, add / 2.0)).0;
    let per_minute: f64 = text_of(m, "per-minute")?.trim_start_matches(['c', '.', ' ']).parse().ok()?;
    Some(per_minute * unit)
}

fn parse_sound(sound: Node<'_, '_>, pos: f64, out: &mut Measure) {
    if let Some(t) = sound.attribute("tempo").and_then(|t| t.parse::<f64>().ok()) {
        out.tempos.push((pos, t));
    }
    if let Some(d) = sound.attribute("dynamics").and_then(|d| d.parse::<f64>().ok()) {
        out.dynamics.push((pos, d));
    }
    match sound.attribute("damper-pedal") {
        Some("yes") => out.pedals.push((pos, PedalEvent::Down)),
        Some("no") => out.pedals.push((pos, PedalEvent::Up)),
        _ => {}
    }
}

fn parse_barline(el: Node<'_, '_>, out: &mut Measure) {
    if let Some(r) = child(el, "repeat") {
        match r.attribute("direction") {
            Some("forward") => out.repeat_forward = true,
            Some("backward") => {
                let times = r.attribute("times").and_then(|t| t.parse::<u32>().ok()).unwrap_or(2).clamp(1, 64);
                out.repeat_backward = Some(times);
            }
            _ => {}
        }
    }
    if let Some(e) = child(el, "ending") {
        match e.attribute("type") {
            Some("start") => {
                let numbers: Vec<u32> = e
                    .attribute("number")
                    .unwrap_or_default()
                    .split(|c: char| !c.is_ascii_digit())
                    .filter_map(|s| s.parse().ok())
                    .collect();
                out.ending_start = Some(numbers);
            }
            Some("stop" | "discontinue") => out.ending_stop = true,
            _ => {}
        }
    }
}

// ---------------------------------------------------------------------------
// 2. aşama: çalınış sırası ve birleştirme
// ---------------------------------------------------------------------------

/// Ölçü bilgilerinin tüm partiler üzerinden birleşimi.
#[derive(Debug, Default, Clone)]
struct MeasureInfo {
    len: f64,
    repeat_forward: bool,
    repeat_backward: Option<u32>,
    ending_start: Option<Vec<u32>>,
    ending_stop: bool,
}

/// Tekrar ve voltalara göre çalınacak ölçü indeksleri.
fn playback_order(measures: &[MeasureInfo]) -> Vec<usize> {
    let mut order = Vec::new();
    let mut i = 0usize;
    let mut section_start = 0usize;
    let mut pass: u32 = 1;
    let mut jumped_here = false;
    let mut jumps: HashMap<usize, u32> = HashMap::new();

    while let Some(m) = measures.get(i) {
        if order.len() >= MAX_PLAYED_MEASURES {
            break;
        }
        if m.repeat_forward && !jumped_here {
            section_start = i;
            pass = 1;
        }
        jumped_here = false;

        // Volta: bu geçişte çalınmayacaksa sonuna kadar atla.
        if let Some(numbers) = &m.ending_start
            && !numbers.is_empty()
            && !numbers.contains(&pass)
        {
            let end = (i..measures.len()).find(|&j| measures.get(j).is_some_and(|x| x.ending_stop)).unwrap_or(i);
            i = end + 1;
            continue;
        }

        order.push(i);

        if let Some(times) = m.repeat_backward {
            let done = jumps.entry(i).or_insert(0);
            if *done + 1 < times {
                *done += 1;
                pass += 1;
                i = section_start;
                jumped_here = true;
                continue;
            }
            jumps.insert(i, 0);
            pass = 1;
            section_start = i + 1;
        }
        i += 1;
    }
    order
}

#[derive(Debug, Clone, Copy)]
struct AbsNote {
    start: f64,
    end: f64,
    pitch: i32,
    part: u16,
    staff: u8,
    tie_start: bool,
    tie_stop: bool,
    dynamics: Option<f64>,
    ornament: Option<Ornament>,
}

pub(crate) fn parse(bytes: &[u8], options: &ImportOptions) -> Result<Song, ImportError> {
    let text = decode_text(bytes);
    let opts = ParsingOptions { allow_dtd: true, ..ParsingOptions::default() };
    let doc = Document::parse_with_options(&text, opts).map_err(|e| ImportError::Xml(e.to_string()))?;
    let root = doc.root_element();
    match root.tag_name().name() {
        "score-partwise" => {}
        "score-timewise" => return Err(ImportError::Unsupported("score-timewise MusicXML".into())),
        other => return Err(ImportError::Xml(format!("beklenmeyen kök öğe <{other}>"))),
    }

    let title = child(root, "work")
        .and_then(|w| text_of(w, "work-title"))
        .or_else(|| text_of(root, "movement-title"))
        .filter(|t| !t.is_empty())
        .map(str::to_owned);
    let composer = child(root, "identification")
        .and_then(|id| id.children().find(|c| c.has_tag_name("creator") && c.attribute("type") == Some("composer")))
        .and_then(|c| c.text())
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_owned);

    let parts: Vec<Vec<Measure>> = root.children().filter(|n| n.has_tag_name("part")).map(parse_part).collect();
    let measure_count = parts.iter().map(Vec::len).max().unwrap_or(0);

    // Ölçü uzunlukları ve tekrar işaretleri: partilerin birleşimi.
    let infos: Vec<MeasureInfo> = (0..measure_count)
        .map(|i| {
            let mut info = MeasureInfo::default();
            for m in parts.iter().filter_map(|p| p.get(i)) {
                info.len = info.len.max(m.len);
                info.repeat_forward |= m.repeat_forward;
                info.repeat_backward = info.repeat_backward.max(m.repeat_backward);
                info.ending_stop |= m.ending_stop;
                if info.ending_start.is_none() {
                    info.ending_start.clone_from(&m.ending_start);
                }
            }
            info
        })
        .collect();

    // Ölçüleri çalınış sırasıyla diz.
    let mut notes: Vec<AbsNote> = Vec::new();
    let mut tempos: Vec<(f64, f64)> = Vec::new();
    let mut fermatas: Vec<(f64, f64, f64)> = Vec::new();
    let mut onsets: Vec<f64> = Vec::new();
    let mut pedals: Vec<(f64, PedalEvent)> = Vec::new();
    let mut dynamics: Vec<Vec<(f64, f64)>> = vec![Vec::new(); parts.len()];

    let mut offset = 0.0;
    for idx in playback_order(&infos) {
        for (part_idx, part) in parts.iter().enumerate() {
            let Some(m) = part.get(idx) else { continue };
            let part_id = u16::try_from(part_idx).unwrap_or(u16::MAX);
            notes.extend(m.notes.iter().map(|n| AbsNote {
                start: offset + n.pos,
                end: offset + n.pos + n.dur,
                pitch: n.pitch,
                part: part_id,
                staff: n.staff,
                tie_start: n.tie_start,
                tie_stop: n.tie_stop,
                dynamics: n.dynamics,
                ornament: n.ornament,
            }));
            tempos.extend(m.tempos.iter().map(|&(p, b)| (offset + p, b)));
            fermatas.extend(
                m.fermatas.iter().map(|&(p, d, f)| (offset + p, offset + p + d, options.fermata_factor.unwrap_or(f))),
            );
            onsets.extend(m.onsets.iter().map(|&p| offset + p));
            pedals.extend(m.pedals.iter().map(|&(p, e)| (offset + p, e)));
            if let Some(d) = dynamics.get_mut(part_idx) {
                d.extend(m.dynamics.iter().map(|&(p, v)| (offset + p, v)));
            }
        }
        offset += infos.get(idx).map_or(0.0, |i| i.len);
    }

    // MuseScore gibi: fermata, notanın tamamını değil, herhangi bir seste bir
    // sonraki nota/sus başlayana kadarki anı esnetir.
    onsets.sort_by(f64::total_cmp);
    for f in &mut fermatas {
        let next = onsets.get(onsets.partition_point(|&o| o <= f.0 + EPS)).copied();
        f.1 = next.map_or(f.1, |n| n.min(f.1));
    }

    let notes = expand_ornaments(merge_ties(notes));
    let tempo_map = TempoMap::new(&tempos, &fermatas);
    for d in &mut dynamics {
        d.sort_by(|a, b| a.0.total_cmp(&b.0));
    }

    let notes = notes.into_iter().filter(|n| n.end > n.start + EPS).filter_map(|n| {
        let pitch = u8::try_from(n.pitch).ok()?;
        let dyn_value = n.dynamics.or_else(|| {
            let part_dyn = dynamics.get(usize::from(n.part))?;
            let i = part_dyn.partition_point(|&(p, _)| p <= n.start + EPS);
            i.checked_sub(1).and_then(|i| part_dyn.get(i)).map(|&(_, v)| v)
        });
        // MusicXML: dynamics = forte (90) hızının yüzdesi.
        let velocity = dyn_value.map_or(DEFAULT_VELOCITY, |d| (d * 0.9).round().clamp(1.0, 127.0) as u8);
        Some(Note {
            start: tempo_map.seconds(n.start),
            end: tempo_map.seconds(n.end),
            pitch,
            velocity,
            track: n.part,
            channel: n.staff.saturating_sub(1),
        })
    });

    let pedal = pedal_spans(&mut pedals, offset)
        .into_iter()
        .map(|(s, e)| PedalSpan { start: tempo_map.seconds(s), end: tempo_map.seconds(e) });

    Ok(Song {
        timeline: Timeline::new(notes, pedal),
        title,
        composer,
        format: Format::MusicXml,
        initial_bpm: tempo_map.initial_bpm(),
    })
}

/// Tril ve mordentleri 32'lik notalara açar (konumlar dörtlük cinsinden).
fn expand_ornaments(notes: Vec<AbsNote>) -> Vec<AbsNote> {
    let mut out = Vec::with_capacity(notes.len());
    for n in notes {
        let plain = AbsNote { ornament: None, tie_start: false, tie_stop: false, ..n };
        let slots = ((n.end - n.start) / ORNAMENT_STEP + EPS).floor().clamp(0.0, MAX_ORNAMENT_NOTES as f64) as usize;
        let at = |i: usize| n.start + i as f64 * ORNAMENT_STEP;
        match n.ornament {
            Some(Ornament::Trill { upper }) if slots >= 2 => {
                for i in 0..slots {
                    let end = if i + 1 == slots { n.end } else { at(i + 1) };
                    let pitch = if i % 2 == 0 { n.pitch } else { upper };
                    out.push(AbsNote { start: at(i), end, pitch, ..plain });
                }
            }
            Some(Ornament::Mordent { other }) if slots >= 3 => {
                out.push(AbsNote { end: at(1), ..plain });
                out.push(AbsNote { start: at(1), end: at(2), pitch: other, ..plain });
                out.push(AbsNote { start: at(2), ..plain });
            }
            _ => out.push(n),
        }
    }
    out
}

/// Bağlı (tie) notaları tek notada birleştirir.
fn merge_ties(mut notes: Vec<AbsNote>) -> Vec<AbsNote> {
    notes.sort_by(|a, b| a.start.total_cmp(&b.start));
    let mut out: Vec<AbsNote> = Vec::with_capacity(notes.len());
    // (parti, perde) → bağın devam ettiği notanın `out` içindeki indeksi.
    let mut pending: HashMap<(u16, i32), usize> = HashMap::new();

    for n in notes {
        let key = (n.part, n.pitch);
        if n.tie_stop
            && let Some(prev) = pending.get(&key).and_then(|&i| out.get_mut(i))
            && (prev.end - n.start).abs() < 1e-3
        {
            prev.end = prev.end.max(n.end);
            if !n.tie_start {
                pending.remove(&key);
            }
            continue;
        }
        if n.tie_start {
            pending.insert(key, out.len());
        } else {
            pending.remove(&key);
        }
        out.push(n);
    }
    out
}

fn pedal_spans(events: &mut [(f64, PedalEvent)], end: f64) -> Vec<(f64, f64)> {
    events.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut spans = Vec::new();
    let mut since: Option<f64> = None;
    for &(pos, ev) in events.iter() {
        match ev {
            PedalEvent::Down => {
                since.get_or_insert(pos);
            }
            PedalEvent::Up => {
                if let Some(s) = since.take() {
                    spans.push((s, pos));
                }
            }
            PedalEvent::Change => {
                if let Some(s) = since.replace(pos) {
                    spans.push((s, pos));
                }
            }
        }
    }
    if let Some(s) = since {
        spans.push((s, end.max(s)));
    }
    spans
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    fn score(measures: &str) -> String {
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE score-partwise PUBLIC "-//Recordare//DTD MusicXML 4.0 Partwise//EN" "http://www.musicxml.org/dtds/partwise.dtd">
<score-partwise version="4.0">
  <work><work-title>Deneme</work-title></work>
  <identification><creator type="composer">Echo Requiem</creator></identification>
  <part-list><score-part id="P1"><part-name>Piano</part-name></score-part></part-list>
  <part id="P1">{measures}</part>
</score-partwise>"#
        )
    }

    fn note(step: &str, octave: i32, dur: u32, extra: &str) -> String {
        format!(
            "<note><pitch><step>{step}</step><octave>{octave}</octave></pitch><duration>{dur}</duration>{extra}</note>"
        )
    }

    fn run(xml: &str) -> Song {
        parse(xml.as_bytes(), &ImportOptions::default()).unwrap()
    }

    const ATTR: &str = "<attributes><divisions>2</divisions><time><beats>4</beats><beat-type>4</beat-type></time></attributes>\
                        <direction><sound tempo=\"60\"/></direction>";

    #[test]
    fn metadata_chords_and_backup() {
        let m = format!(
            "<measure number=\"1\">{ATTR}{}{}{}<backup><duration>8</duration></backup>{}</measure>",
            note("C", 4, 4, ""),
            note("E", 4, 4, "<chord/>"),
            note("D", 4, 4, ""),
            note("C", 3, 8, "<staff>2</staff>"),
        );
        let song = run(&score(&m));
        assert_eq!(song.title.as_deref(), Some("Deneme"));
        assert_eq!(song.composer.as_deref(), Some("Echo Requiem"));
        let n = song.timeline.notes();
        assert_eq!(n.len(), 4);
        // 60 BPM, divisions=2 → 4 birim = 2 dörtlük = 2 sn
        let c3 = n.iter().find(|x| x.pitch == 48).unwrap();
        assert!((c3.start).abs() < 1e-9 && (c3.end - 4.0).abs() < 1e-9);
        assert_eq!(c3.channel, 1);
        let e4 = n.iter().find(|x| x.pitch == 64).unwrap();
        assert!(e4.start.abs() < 1e-9);
        let d4 = n.iter().find(|x| x.pitch == 62).unwrap();
        assert!((d4.start - 2.0).abs() < 1e-9);
    }

    #[test]
    fn ties_merge_across_barline() {
        let m = format!(
            "<measure number=\"1\">{ATTR}<note><rest/><duration>4</duration></note>{}</measure><measure number=\"2\">{}{}</measure>",
            note("G", 4, 4, "<tie type=\"start\"/>"),
            note("G", 4, 4, "<tie type=\"stop\"/>"),
            note("G", 4, 4, ""),
        );
        let n = run(&score(&m)).timeline.notes().to_vec();
        assert_eq!(n.len(), 2);
        assert!((n[0].start - 2.0).abs() < 1e-9 && (n[0].end - 6.0).abs() < 1e-9);
        assert!((n[1].start - 6.0).abs() < 1e-9);
    }

    #[test]
    fn repeats_and_voltas() {
        // | A :||  →  ölçü 1, 1 ; sonra |1. B :| 2. C |
        let m1 = format!(
            "<measure number=\"1\">{ATTR}<barline location=\"left\"><repeat direction=\"forward\"/></barline>{}</measure>",
            note("A", 4, 8, "")
        );
        let m2 = format!(
            "<measure number=\"2\"><barline location=\"left\"><ending number=\"1\" type=\"start\"/></barline>{}\
             <barline location=\"right\"><ending number=\"1\" type=\"stop\"/><repeat direction=\"backward\"/></barline></measure>",
            note("B", 4, 8, "")
        );
        let m3 = format!(
            "<measure number=\"3\"><barline location=\"left\"><ending number=\"2\" type=\"start\"/></barline>{}\
             <barline location=\"right\"><ending number=\"2\" type=\"discontinue\"/></barline></measure>",
            note("C", 5, 8, "")
        );
        let song = run(&score(&format!("{m1}{m2}{m3}")));
        let pitches: Vec<u8> = song.timeline.notes().iter().map(|n| n.pitch).collect();
        // A B A C  (69 71 69 72)
        assert_eq!(pitches, vec![69, 71, 69, 72]);
        assert!((song.timeline.duration() - 16.0).abs() < 1e-9);
    }

    #[test]
    fn fermata_tempo_dynamics_pedal() {
        let m = format!(
            "<measure number=\"1\">{ATTR}\
             <direction><direction-type><pedal type=\"start\"/></direction-type><sound dynamics=\"50\"/></direction>\
             {}{}\
             <direction><direction-type><pedal type=\"stop\"/></direction-type></direction></measure>",
            note("C", 4, 4, "<notations><fermata/></notations>"),
            note("D", 4, 4, ""),
        );
        let song = run(&score(&m));
        let n = song.timeline.notes();
        // Fermata ×2: ilk nota 4 sn, ikincisi 4'te başlar ve 6'da biter.
        assert!((n[0].end - 4.0).abs() < 1e-9);
        assert!((n[1].start - 4.0).abs() < 1e-9 && (n[1].end - 6.0).abs() < 1e-9);
        assert_eq!(n[0].velocity, 45);
        let p = song.timeline.pedal();
        assert_eq!(p.len(), 1);
        assert!((p[0].end - 6.0).abs() < 1e-9);
    }

    #[test]
    fn metronome_and_transpose() {
        let m = format!(
            "<measure number=\"1\"><attributes><divisions>1</divisions><transpose><chromatic>-2</chromatic></transpose></attributes>\
             <direction><direction-type><metronome><beat-unit>half</beat-unit><beat-unit-dot/><per-minute>40</per-minute></metronome></direction-type></direction>\
             {}</measure>",
            note("C", 4, 1, "")
        );
        let song = run(&score(&m));
        let n = song.timeline.notes();
        assert_eq!(n[0].pitch, 58); // C4 - 2 = Bb3
        assert!((song.initial_bpm - 120.0).abs() < 1e-9); // noktalı ikilik 40 = dörtlük 120
    }

    #[test]
    fn trill_uses_key_signature_and_wavy_line() {
        // Fa majör (1 bemol): La4 trilinin üst komşusu Si♭4 (70); dalgalı çizgi Sol4'ü de kapsar.
        let m = format!(
            "<measure number=\"1\"><attributes><divisions>2</divisions><key><fifths>-1</fifths></key></attributes>\
             <direction><sound tempo=\"60\"/></direction>{}{}{}</measure>",
            note("A", 4, 2, "<notations><ornaments><trill-mark/><wavy-line type=\"start\"/></ornaments></notations>"),
            note("G", 4, 1, "<notations><ornaments><wavy-line type=\"stop\"/></ornaments></notations>"),
            note("C", 5, 2, "<notations><ornaments><inverted-mordent/></ornaments></notations>"),
        );
        let n = run(&score(&m)).timeline.notes().to_vec();
        let pitches: Vec<u8> = n.iter().map(|x| x.pitch).collect();
        assert_eq!(pitches, vec![69, 70, 69, 70, 69, 70, 69, 70, 67, 69, 67, 69, 72, 74, 72]);
        assert!((n[1].start - 0.125).abs() < 1e-9 && (n[1].end - 0.25).abs() < 1e-9);
        // Mordentin son notası dörtlüğün sonuna kadar sürer.
        assert!((n[14].start - 1.75).abs() < 1e-9 && (n[14].end - 2.5).abs() < 1e-9);
    }

    #[test]
    fn timewise_is_reported() {
        let r = parse(b"<score-timewise></score-timewise>", &ImportOptions::default());
        assert!(matches!(r, Err(ImportError::Unsupported(_))));
    }

    #[test]
    fn utf16_is_decoded() {
        let xml = score(&format!("<measure>{ATTR}{}</measure>", note("C", 4, 2, "")));
        let mut bytes = vec![0xFF, 0xFE];
        bytes.extend(xml.encode_utf16().flat_map(u16::to_le_bytes));
        assert_eq!(parse(&bytes, &ImportOptions::default()).unwrap().timeline.notes().len(), 1);
    }
}
