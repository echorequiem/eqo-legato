//! Standart MIDI dosyası (SMF 0/1/2) ayrıştırıcısı.

use std::collections::{HashMap, VecDeque};

use legato_core::{Note, PedalSpan, Timeline};
use midly::{MetaMessage, MidiMessage, Smf, Timing, TrackEventKind};

use crate::tempo::TempoMap;
use crate::{Format, ImportError, Song};

/// Görünür olması için bir notanın alabileceği en kısa süre (saniye).
const MIN_NOTE_SECONDS: f64 = 0.02;
/// Sustain pedalı kontrol numarası.
const CC_SUSTAIN: u8 = 64;

pub(crate) fn parse(bytes: &[u8]) -> Result<Song, ImportError> {
    // .rmi: RIFF sarmalının içindeki asıl MIDI verisine atla.
    let bytes = if bytes.starts_with(b"RIFF") {
        let start = bytes.windows(4).position(|w| w == b"MThd").ok_or(ImportError::UnknownFormat)?;
        bytes.get(start..).unwrap_or_default()
    } else {
        bytes
    };

    let smf = Smf::parse(bytes).map_err(|e| ImportError::Midi(e.to_string()))?;

    // Tik → dörtlük. Timecode (SMPTE) dosyalarda tempo yoktur, tik doğrudan saniyedir.
    let (ticks_per_quarter, smpte_seconds_per_tick) = match smf.header.timing {
        Timing::Metrical(tpq) => (f64::from(tpq.as_int().max(1)), None),
        Timing::Timecode(fps, sub) => (1.0, Some(1.0 / (f64::from(fps.as_f32()) * f64::from(sub.max(1))))),
    };

    let mut tempos: Vec<(f64, f64)> = Vec::new();
    let mut title: Option<String> = None;
    let mut raw_notes: Vec<(u64, u64, u8, u8, u16, u8)> = Vec::new(); // başlangıç, bitiş, perde, hız, iz, kanal
    let mut pedal_events: Vec<(u64, u8, bool)> = Vec::new(); // tik, kanal, basılı mı
    let mut last_tick: u64 = 0;

    // SMF 2'de izler ardışık çalınır; 0 ve 1'de eşzamanlı.
    let sequential = matches!(smf.header.format, midly::Format::Sequential);
    let mut track_offset: u64 = 0;

    for (track_idx, track) in smf.tracks.iter().enumerate() {
        let track_id = u16::try_from(track_idx).unwrap_or(u16::MAX);
        let mut tick: u64 = if sequential { track_offset } else { 0 };
        // (kanal, perde) → açık notalar (FIFO: üst üste basılan aynı tuş sırayla kapanır).
        let mut open: HashMap<(u8, u8), VecDeque<(u64, u8)>> = HashMap::new();

        for ev in track {
            tick += u64::from(ev.delta.as_int());
            match ev.kind {
                TrackEventKind::Meta(MetaMessage::Tempo(us)) => {
                    let us = f64::from(us.as_int());
                    if us > 0.0 {
                        tempos.push((tick as f64 / ticks_per_quarter, 60_000_000.0 / us));
                    }
                }
                TrackEventKind::Meta(MetaMessage::TrackName(name)) if title.is_none() && track_idx == 0 => {
                    let name = String::from_utf8_lossy(name).trim().to_owned();
                    if !name.is_empty() {
                        title = Some(name);
                    }
                }
                TrackEventKind::Midi { channel, message } => {
                    let ch = channel.as_int();
                    match message {
                        MidiMessage::NoteOn { key, vel } if vel.as_int() > 0 => {
                            open.entry((ch, key.as_int())).or_default().push_back((tick, vel.as_int()));
                        }
                        MidiMessage::NoteOn { key, .. } | MidiMessage::NoteOff { key, .. } => {
                            if let Some((start, vel)) = open.get_mut(&(ch, key.as_int())).and_then(VecDeque::pop_front)
                            {
                                raw_notes.push((start, tick, key.as_int(), vel, track_id, ch));
                            }
                        }
                        MidiMessage::Controller { controller, value } if controller.as_int() == CC_SUSTAIN => {
                            pedal_events.push((tick, ch, value.as_int() >= 64));
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        // Kapanmamış notalar izin sonunda biter.
        for ((ch, key), queue) in open {
            for (start, vel) in queue {
                raw_notes.push((start, tick, key, vel, track_id, ch));
            }
        }
        last_tick = last_tick.max(tick);
        if sequential {
            track_offset = tick;
        }
    }

    let to_seconds: Box<dyn Fn(u64) -> f64> = match smpte_seconds_per_tick {
        Some(spt) => Box::new(move |t| t as f64 * spt),
        None => {
            let map = TempoMap::new(&tempos, &[]);
            Box::new(move |t| map.seconds(t as f64 / ticks_per_quarter))
        }
    };
    let initial_bpm = if smpte_seconds_per_tick.is_some() {
        crate::tempo::DEFAULT_BPM
    } else {
        TempoMap::new(&tempos, &[]).initial_bpm()
    };

    let notes = raw_notes.into_iter().map(|(s, e, pitch, velocity, track, channel)| {
        let start = to_seconds(s);
        let end = to_seconds(e).max(start + MIN_NOTE_SECONDS);
        Note { start, end, pitch, velocity, track, channel }
    });

    let pedal = pedal_spans(&mut pedal_events, last_tick)
        .into_iter()
        .map(|(s, e)| PedalSpan { start: to_seconds(s), end: to_seconds(e) });

    Ok(Song { timeline: Timeline::new(notes, pedal), title, composer: None, format: Format::Midi, initial_bpm })
}

/// Kanallardan herhangi birinde pedal basılıysa pedal basılı sayılır.
fn pedal_spans(events: &mut [(u64, u8, bool)], end_tick: u64) -> Vec<(u64, u64)> {
    events.sort_by_key(|&(t, ..)| t);
    let mut down = [false; 16];
    let mut spans = Vec::new();
    let mut open_since: Option<u64> = None;
    for &(tick, ch, is_down) in events.iter() {
        if let Some(slot) = down.get_mut(usize::from(ch)) {
            *slot = is_down;
        }
        let any = down.iter().any(|&d| d);
        match (open_since, any) {
            (None, true) => open_since = Some(tick),
            (Some(s), false) => {
                spans.push((s, tick));
                open_since = None;
            }
            _ => {}
        }
    }
    if let Some(s) = open_since {
        spans.push((s, end_tick));
    }
    spans
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use midly::num::{u4, u7, u15, u24, u28};
    use midly::{Header, TrackEvent};

    fn ev(delta: u32, kind: TrackEventKind<'static>) -> TrackEvent<'static> {
        TrackEvent { delta: u28::new(delta), kind }
    }
    fn on(key: u8, vel: u8) -> TrackEventKind<'static> {
        TrackEventKind::Midi {
            channel: u4::new(0),
            message: MidiMessage::NoteOn { key: u7::new(key), vel: u7::new(vel) },
        }
    }
    fn off(key: u8) -> TrackEventKind<'static> {
        TrackEventKind::Midi {
            channel: u4::new(0),
            message: MidiMessage::NoteOff { key: u7::new(key), vel: u7::new(0) },
        }
    }
    fn cc(value: u8) -> TrackEventKind<'static> {
        TrackEventKind::Midi {
            channel: u4::new(0),
            message: MidiMessage::Controller { controller: u7::new(64), value: u7::new(value) },
        }
    }

    fn write(tracks: Vec<Vec<TrackEvent<'static>>>) -> Vec<u8> {
        let smf =
            Smf { header: Header { format: midly::Format::Parallel, timing: Timing::Metrical(u15::new(480)) }, tracks };
        let mut out = Vec::new();
        smf.write_std(&mut out).unwrap();
        out
    }

    #[test]
    fn notes_tempo_and_pedal() {
        let bytes = write(vec![
            vec![
                ev(0, TrackEventKind::Meta(MetaMessage::TrackName(b"Deneme"))),
                ev(0, TrackEventKind::Meta(MetaMessage::Tempo(u24::new(1_000_000)))), // 60 BPM
                ev(960, TrackEventKind::Meta(MetaMessage::Tempo(u24::new(500_000)))), // 2. vuruştan sonra 120
                ev(0, TrackEventKind::Meta(MetaMessage::EndOfTrack)),
            ],
            vec![
                ev(0, cc(127)),
                ev(0, on(60, 100)),
                ev(480, off(60)),    // 1 sn
                ev(480, on(64, 90)), // 2 sn'de başlar
                ev(480, on(64, 0)),  // vel 0 = kapat → 2.5 sn
                ev(0, cc(0)),
                ev(0, TrackEventKind::Meta(MetaMessage::EndOfTrack)),
            ],
        ]);
        let song = parse(&bytes).unwrap();
        assert_eq!(song.title.as_deref(), Some("Deneme"));
        let n = song.timeline.notes();
        assert_eq!(n.len(), 2);
        assert!((n[0].end - 1.0).abs() < 1e-9);
        assert!((n[1].start - 2.0).abs() < 1e-9 && (n[1].end - 2.5).abs() < 1e-9);
        assert_eq!(n[1].velocity, 90);
        assert_eq!(n[1].track, 1);
        let p = song.timeline.pedal();
        assert_eq!(p.len(), 1);
        assert!((p[0].end - 2.5).abs() < 1e-9);
        assert!((song.initial_bpm - 60.0).abs() < 1e-9);
    }

    #[test]
    fn overlapping_same_key_and_unclosed_notes() {
        let bytes = write(vec![vec![
            ev(0, on(60, 80)),
            ev(240, on(60, 80)),
            ev(240, off(60)),  // ilkini kapatır
            ev(240, off(60)),  // ikincisini kapatır
            ev(0, on(62, 80)), // hiç kapanmaz
            ev(480, TrackEventKind::Meta(MetaMessage::EndOfTrack)),
        ]]);
        let song = parse(&bytes).unwrap();
        let n = song.timeline.notes();
        assert_eq!(n.len(), 3);
        assert!((n[0].end - 0.5).abs() < 1e-9); // 480 tik @120 BPM
        assert!((n[1].start - 0.25).abs() < 1e-9 && (n[1].end - 0.75).abs() < 1e-9);
        assert!((n[2].end - 1.25).abs() < 1e-9);
    }
}
