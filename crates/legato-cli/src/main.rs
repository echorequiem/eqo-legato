//! Eqo Legato komut satırı.
//!
//! Komutlar: `eqo-legato-cli render` (video), `eqo-legato-cli info` (dosya özeti),
//! `eqo-legato-cli doctor` (sistem denetimi).

mod render;

use std::process::ExitCode;

use legato_export::ffmpeg::{Codec, Ffmpeg};
use legato_import::{ImportOptions, Song};

const USAGE: &str = "\
Eqo Legato

Kullanım:
  eqo-legato-cli render <dosya> [seçenekler]   MIDI / MusicXML / .legato projesinden MP4 video üretir
  eqo-legato-cli info <dosya> [--notes N]      Dosyanın özetini gösterir
  eqo-legato-cli doctor                        Sistemi denetler (FFmpeg, video kodlayıcıları)
  eqo-legato-cli --version                     Sürümü gösterir

render seçenekleri:
  -o, --output <dosya.mp4>   Çıktı (varsayılan: girdi dosyasının yanına .mp4)
  --res <720p|1080p|1440p|4k|GxY>   Çözünürlük (varsayılan 1080p)
  --fps <sayı>               Kare hızı (varsayılan 60; 24–240)
  --portrait                 Dikey video (9:16)
  --aspect <oran>            En-boy oranı: 16:9, 9:16, 1:1, 4:3, 4:5 ya da yarım boyları
                             32:9, 9:8, 2:1, 8:3, 8:5 (iki yarım boy video alt alta = tam boy)
  --keys <otomatik|tam|calinan>  Klavye: tam piyano, yalnızca çalınan oktavlar ya da otomatik
                             (dar videolarda çalınan oktavlar; varsayılan)
  --seconds <saniye>         Yalnızca ilk N saniyeyi üret (hızlı deneme)
  --no-encode                Kodlamadan yalnızca render et (hız ölçümü)
  --speed <saniye>           Notanın ekranın tepesinden klavyeye inme süresi (varsayılan 3)
  --encoder <ad>             Kodlayıcıyı zorla (ör. libx264, h264_amf)
  --colors <#RRGGBB,#RRGGBB> Sağ el ve sol el renkleri
  --background <görsel>      Arka plan görseli (PNG / JPG / WebP)
  --bg-brightness <0–1.5>    Arka plan parlaklığı (varsayılan 0.4)
  --bg-blur <piksel>         Arka plan bulanıklığı (varsayılan 0)
  --title <metin>            Başlık (varsayılan: dosyadaki eser adı)
  --subtitle <metin>         Alt başlık (varsayılan: besteci)
  --no-title                 Başlık kartını gösterme
  --bloom <0–3>              Işıma şiddeti (varsayılan 0.9)
  --theme <ad>               Hazır tema: \"Eqo Neon\", \"Kızıl Sahne\", \"Altın Işık\",
                             \"Buz Mavisi\", \"Pembe Rüya\" (ör. --theme kizil-sahne)
  --line-color <#RRGGBB>     Klavye çizgisi ve buğu rengi
  --sparks <0–4>             Işık tozu yoğunluğu (1 = varsayılan); --no-sparks kapatır
  --spark-color <#RRGGBB>    Işık tozu rengi (varsayılan: nota rengi ya da tema)
  --effect <ad[,ad]>         Parçacık efektleri: toz, kivilcim, bokeh, yildiz, kabarcik, yaprak
                             (virgülle birlikte, ör. toz,kivilcim; hepsi = hepsi birden)
  --ring                     Vuruşta çizgi üzerinde ışık halkası
  --3d                       3B görünüm (nota yolu perspektifle uzağa eğilir)
  --depth <0.2–4>            3B derinliği (varsayılan 1.6; --3d'yi de açar)
  --opus <metin>             Başlık altında süslü opus satırı (ör. \"Op. 2\")
  --title-left               Başlığı sola hizala
  --title-right              Başlığı sağa hizala
  --template <ad>            Başlık şablonu: klasik, zarif, modern, konser, sinema, yalin, rozet
  --no-key-labels            Tuşlarda oktav adlarını (C1–C8) gösterme
  --format <biçim>           Dosya biçimi: mp4 (H.264, varsayılan), mp4-h265, mov, mkv, webm (VP9);
                             verilmezse -o dosyasının uzantısından anlaşılır
  --audio <ses dosyası>      Videoya ses ekle (MP3 / WAV / OGG / M4A / FLAC)
  --audio-offset <saniye>    Sesin başlangıcının eser zamanındaki yeri
                             (ses dosyasında ilk notadan önce giriş varsa negatif)
  --audio-volume <0–4>       Ses düzeyi (varsayılan 1)
  --no-extend                Ses son notadan uzunsa videoyu uzatma

.legato proje dosyası verilirse bütün ayarlar projeden alınır; komut satırı
seçenekleri projenin üstüne yazar.
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("render") => render::run(args.get(1..).unwrap_or_default()),
        Some("info") => info(args.get(1..).unwrap_or_default()),
        Some("doctor") => doctor(),
        Some("--version" | "-V") => {
            println!("eqo-legato-cli {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Some("--help" | "-h") | None => {
            print!("{USAGE}");
            ExitCode::SUCCESS
        }
        Some(other) => {
            eprintln!("Bilinmeyen komut: {other}\n\n{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn doctor() -> ExitCode {
    println!("Eqo Legato {} · sistem denetimi\n", env!("CARGO_PKG_VERSION"));

    let ffmpeg = match Ffmpeg::locate() {
        Ok(f) => f,
        Err(e) => {
            eprintln!("✗ {e}");
            return ExitCode::FAILURE;
        }
    };
    let version = ffmpeg.version().unwrap_or_else(|e| e.to_string());
    println!("✓ FFmpeg: {}\n  {}", ffmpeg.path().display(), version);

    let mut best = None;
    for codec in [Codec::H264, Codec::Hevc, Codec::Vp9] {
        println!("\n{} kodlayıcıları (tercih sırasıyla):", codec.label());
        for enc in codec.encoders() {
            let ok = ffmpeg.encoder_works(enc);
            let kind = if enc.hardware { "donanım" } else { "yazılım" };
            println!("  {} {:<11} ({kind})", if ok { "✓" } else { "·" }, enc.name);
            if ok && best.is_none() && codec == Codec::H264 {
                best = Some(enc.name);
            }
        }
    }

    match best {
        Some(name) => {
            println!("\nSeçilen kodlayıcı: {name}");
            ExitCode::SUCCESS
        }
        None => {
            eprintln!("\n✗ Çalışan bir H.264 kodlayıcısı yok.");
            ExitCode::FAILURE
        }
    }
}

fn info(args: &[String]) -> ExitCode {
    let Some(path) = args.first() else {
        eprintln!("Dosya belirtilmedi.\n\n{USAGE}");
        return ExitCode::from(2);
    };
    let show_notes = match args.iter().position(|a| a == "--notes") {
        Some(i) => match args.get(i + 1).map(|n| n.parse::<usize>()) {
            Some(Ok(n)) => n,
            _ => {
                eprintln!("--notes bir sayı bekliyor.");
                return ExitCode::from(2);
            }
        },
        None => 0,
    };

    let started = std::time::Instant::now();
    let song = match legato_import::load(path, &ImportOptions::default()) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("✗ {path}: {e}");
            return ExitCode::FAILURE;
        }
    };
    let elapsed = started.elapsed();
    print_summary(&song);
    println!("  Okuma süresi : {:.1} ms", elapsed.as_secs_f64() * 1000.0);

    if show_notes > 0 {
        println!("\n  {:>9}  {:>9}  {:<5} {:>3}  iz/porte", "başlangıç", "bitiş", "nota", "hız");
        for n in song.timeline.notes().iter().take(show_notes) {
            println!(
                "  {:>9.3}  {:>9.3}  {:<5} {:>3}  {}/{}",
                n.start,
                n.end,
                note_name(n.pitch),
                n.velocity,
                n.track,
                n.channel
            );
        }
    }
    ExitCode::SUCCESS
}

fn print_summary(song: &Song) {
    let tl = &song.timeline;
    let notes = tl.notes();
    let lo = notes.iter().map(|n| n.pitch).min().unwrap_or(0);
    let hi = notes.iter().map(|n| n.pitch).max().unwrap_or(0);
    let vlo = notes.iter().map(|n| n.velocity).min().unwrap_or(0);
    let vhi = notes.iter().map(|n| n.velocity).max().unwrap_or(0);
    let mut groups: Vec<(u16, u8)> = notes.iter().map(|n| (n.track, n.channel)).collect();
    groups.sort_unstable();
    groups.dedup();

    // En yüksek eşzamanlı nota sayısı (çok sesli yoğunluk).
    let mut edges: Vec<(f64, i32)> = notes.iter().flat_map(|n| [(n.start, 1), (n.end, -1)]).collect();
    edges.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let max_poly = edges.iter().scan(0, |c, e| {
        *c += e.1;
        Some(*c)
    });
    let max_poly = max_poly.max().unwrap_or(0);

    let d = tl.duration();
    println!("Eqo Legato · dosya özeti\n");
    println!("  Biçim        : {:?}", song.format);
    println!("  Eser         : {}", song.title.as_deref().unwrap_or("—"));
    println!("  Besteci      : {}", song.composer.as_deref().unwrap_or("—"));
    println!("  Tempo        : ♩ = {:.2}", song.initial_bpm);
    println!("  Süre         : {}:{:06.3}", (d / 60.0).floor(), d % 60.0);
    println!("  Nota sayısı  : {}", notes.len());
    println!("  Aralık       : {} – {}", note_name(lo), note_name(hi));
    println!("  Vuruş gücü   : {vlo} – {vhi}");
    println!("  Eşzamanlı    : en fazla {max_poly} nota");
    println!("  İz / porte   : {}", groups.iter().map(|(t, c)| format!("{t}/{c}")).collect::<Vec<_>>().join(", "));
    println!("  Pedal        : {} basış", tl.pedal().len());
}

fn note_name(pitch: u8) -> String {
    const NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
    let name = NAMES.get(usize::from(pitch % 12)).copied().unwrap_or("?");
    format!("{name}{}", i32::from(pitch / 12) - 1)
}
