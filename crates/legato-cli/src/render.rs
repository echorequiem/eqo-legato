//! `eqo-legato-cli render`: dosyadan (ya da `.legato` projesinden) videoya.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use legato_export::ffmpeg::Encoder;
use legato_export::{Progress, render_video};
use legato_import::ImportOptions;
use legato_project::{Aspect, Project, Settings, TextAlign, Theme, VideoFormat};
use legato_render::style::{Effects, KeyRange, ParticleEffect, TitleTemplate};

use crate::USAGE;

/// Son notadan sonra bırakılan süre (saniye).
const TAIL: f64 = 2.0;

#[derive(Debug, Default)]
struct Options {
    input: PathBuf,
    output: Option<PathBuf>,
    /// Belirtilmediyse ayarlardaki (varsayılan 1080p) çözünürlük.
    size: Option<(u32, u32)>,
    fps: Option<u32>,
    portrait: bool,
    aspect: Option<Aspect>,
    speed: Option<f32>,
    encoder: Option<Encoder>,
    colors: Option<Vec<[u8; 3]>>,
    bloom: Option<f32>,
    seconds: Option<f64>,
    no_encode: bool,
    background: Option<PathBuf>,
    bg_brightness: Option<f32>,
    bg_blur: Option<f32>,
    title: Option<String>,
    subtitle: Option<String>,
    no_title: bool,
    audio: Option<PathBuf>,
    audio_offset: Option<f64>,
    audio_volume: Option<f32>,
    no_extend: bool,
    theme: Option<Theme>,
    opus: Option<String>,
    title_left: bool,
    title_right: bool,
    format: Option<VideoFormat>,
    effect: Option<String>,
    key_range: Option<KeyRange>,
    template: Option<String>,
    no_key_labels: bool,
    ring: bool,
    view_3d: Option<f32>,
    no_sparks: bool,
    sparks: Option<f32>,
    spark_color: Option<[u8; 3]>,
    line_color: Option<[u8; 3]>,
}

fn number<T: std::str::FromStr + PartialOrd + std::fmt::Display>(
    name: &str,
    v: &str,
    range: std::ops::RangeInclusive<T>,
) -> Result<T, String> {
    let x: T = v.parse().map_err(|_| format!("{name} bir sayı bekliyor"))?;
    if range.contains(&x) {
        Ok(x)
    } else {
        Err(format!("{name} {} ile {} arasında olmalı", range.start(), range.end()))
    }
}

fn hex(name: &str, v: &str) -> Result<[u8; 3], String> {
    legato_render::style::Rgb::from_hex(v)
        .map(|c| [c.0, c.1, c.2])
        .ok_or_else(|| format!("{name} #RRGGBB biçiminde olmalı"))
}

fn parse(args: &[String]) -> Result<Options, String> {
    let mut it = args.iter();
    let mut o = Options::default();
    let mut input = None;
    while let Some(a) = it.next() {
        let mut value = |name: &str| it.next().cloned().ok_or_else(|| format!("{name} bir değer bekliyor"));
        match a.as_str() {
            "-o" | "--output" => o.output = Some(PathBuf::from(value(a)?)),
            "--res" => o.size = Some(parse_res(&value(a)?)?),
            "--fps" => o.fps = Some(number(a, &value(a)?, 24..=240)?),
            "--portrait" => o.portrait = true,
            "--aspect" => {
                let v = value(a)?;
                o.aspect = Some(Aspect::from_id(&v).ok_or_else(|| format!("bilinmeyen en-boy oranı: {v}"))?);
            }
            "--seconds" => o.seconds = Some(number(a, &value(a)?, 0.01..=86_400.0)?),
            "--no-encode" => o.no_encode = true,
            "--speed" => o.speed = Some(number(a, &value(a)?, 0.5..=20.0)?),
            "--bloom" => o.bloom = Some(number(a, &value(a)?, 0.0..=3.0)?),
            "--encoder" => {
                let name = value(a)?;
                o.encoder = Some(Encoder::by_name(&name).ok_or_else(|| format!("bilinmeyen kodlayıcı: {name}"))?);
            }
            "--colors" => {
                let colors: Option<Vec<[u8; 3]>> = value(a)?
                    .split(',')
                    .map(|h| legato_render::style::Rgb::from_hex(h).map(|c| [c.0, c.1, c.2]))
                    .collect();
                o.colors = Some(colors.filter(|c| !c.is_empty()).ok_or("--colors #RRGGBB,#RRGGBB biçiminde olmalı")?);
            }
            "--background" => o.background = Some(PathBuf::from(value(a)?)),
            "--bg-brightness" => o.bg_brightness = Some(number(a, &value(a)?, 0.0..=1.5)?),
            "--bg-blur" => o.bg_blur = Some(number(a, &value(a)?, 0.0..=100.0)?),
            "--title" => o.title = Some(value(a)?),
            "--subtitle" => o.subtitle = Some(value(a)?),
            "--no-title" => o.no_title = true,
            "--audio" => o.audio = Some(PathBuf::from(value(a)?)),
            "--audio-offset" => o.audio_offset = Some(number(a, &value(a)?, -3600.0..=3600.0)?),
            "--audio-volume" => o.audio_volume = Some(number(a, &value(a)?, 0.0..=4.0)?),
            "--no-extend" => o.no_extend = true,
            "--theme" => {
                let name = value(a)?;
                let names: Vec<&str> = Theme::ALL.iter().map(|t| t.label()).collect();
                o.theme = Some(
                    Theme::from_name(&name)
                        .ok_or_else(|| format!("bilinmeyen tema: {name} (seçenekler: {})", names.join(", ")))?,
                );
            }
            "--opus" => o.opus = Some(value(a)?),
            "--title-left" => o.title_left = true,
            "--title-right" => o.title_right = true,
            "--effect" => {
                let id = value(a)?;
                let ids: Vec<&str> = ParticleEffect::ALL.iter().map(|e| e.id()).collect();
                let e = Effects::parse(&id).ok_or_else(|| {
                    format!("bilinmeyen efekt: {id} (seçenekler: {}; virgülle birleştirilebilir)", ids.join(", "))
                })?;
                o.effect = Some(e.ids());
            }
            "--keys" => {
                let id = value(a)?;
                o.key_range = Some(
                    KeyRange::from_id(&id)
                        .ok_or_else(|| format!("bilinmeyen klavye aralığı: {id} (otomatik, tam, calinan)"))?,
                );
            }
            "--template" => {
                let id = value(a)?;
                let ids: Vec<&str> = TitleTemplate::ALL.iter().map(|t| t.id()).collect();
                let t = TitleTemplate::from_id(&id)
                    .ok_or_else(|| format!("bilinmeyen şablon: {id} (seçenekler: {})", ids.join(", ")))?;
                o.template = Some(t.id().to_owned());
            }
            "--no-key-labels" => o.no_key_labels = true,
            "--ring" => o.ring = true,
            "--3d" => o.view_3d = Some(1.6),
            "--depth" => o.view_3d = Some(number(a, &value(a)?, 0.2..=4.0)?),
            "--format" => {
                let id = value(a)?;
                let ids: Vec<&str> = VideoFormat::ALL.iter().map(|f| f.id()).collect();
                o.format = Some(
                    VideoFormat::from_id(&id)
                        .ok_or_else(|| format!("bilinmeyen biçim: {id} (seçenekler: {})", ids.join(", ")))?,
                );
            }
            "--no-sparks" => o.no_sparks = true,
            "--sparks" => o.sparks = Some(number(a, &value(a)?, 0.0..=4.0)?),
            "--spark-color" => o.spark_color = Some(hex(a, &value(a)?)?),
            "--line-color" => o.line_color = Some(hex(a, &value(a)?)?),
            flag if flag.starts_with('-') && flag.len() > 1 => return Err(format!("bilinmeyen seçenek: {flag}")),
            path if input.is_none() => input = Some(PathBuf::from(path)),
            extra => return Err(format!("fazladan argüman: {extra}")),
        }
    }
    o.input = input.ok_or("girdi dosyası belirtilmedi")?;
    Ok(o)
}

fn parse_res(s: &str) -> Result<(u32, u32), String> {
    Ok(match s.to_ascii_lowercase().as_str() {
        "720p" => (1280, 720),
        "1080p" => (1920, 1080),
        "1440p" | "2k" => (2560, 1440),
        "2160p" | "4k" => (3840, 2160),
        other => {
            let (w, h) = other.split_once('x').ok_or_else(|| format!("geçersiz çözünürlük: {s}"))?;
            let w: u32 = w.parse().map_err(|_| format!("geçersiz çözünürlük: {s}"))?;
            let h: u32 = h.parse().map_err(|_| format!("geçersiz çözünürlük: {s}"))?;
            if !(64..=8192).contains(&w) || !(64..=8192).contains(&h) || !w.is_multiple_of(2) || !h.is_multiple_of(2) {
                return Err("çözünürlük 64–8192 arasında ve çift sayı olmalı".into());
            }
            (w, h)
        }
    })
}

fn is_project(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case(legato_project::EXTENSION))
}

/// Komut satırı seçeneklerini ayarlara uygular (yalnızca verilenleri).
fn apply(o: &Options, s: &mut Settings) {
    // Önce tema, sonra tek tek seçenekler (renkler temanın üstüne yazar).
    if let Some(t) = o.theme {
        s.apply_theme(t);
    }
    if let Some(v) = &o.opus {
        s.opus.clone_from(v);
    }
    if o.title_left {
        s.title_align = TextAlign::Left;
    }
    if o.title_right {
        s.title_align = TextAlign::Right;
    }
    if let Some(f) = o.format {
        f.id().clone_into(&mut s.format);
    }
    if let Some(e) = &o.effect {
        s.spark_effect.clone_from(e);
    }
    if let Some(k) = o.key_range {
        k.id().clone_into(&mut s.key_range);
    }
    if let Some(t) = &o.template {
        s.title_template.clone_from(t);
    }
    if o.no_key_labels {
        s.key_labels = false;
    }
    if o.ring {
        s.spark_ring = true;
    }
    if let Some(d) = o.view_3d {
        s.view_3d = true;
        s.depth_3d = d;
    }
    if o.no_sparks {
        s.sparks = false;
    }
    if let Some(v) = o.sparks {
        s.spark_amount = v;
    }
    if let Some(c) = o.spark_color {
        s.spark_color = Some(c);
    }
    if let Some(c) = o.line_color {
        s.line_color = c;
    }
    if let Some(v) = o.speed {
        s.speed = v;
    }
    if let Some(c) = &o.colors {
        if let Some(&rh) = c.first() {
            s.right_hand = rh;
        }
        if let Some(&lh) = c.get(1) {
            s.left_hand = lh;
        }
    }
    if let Some(v) = o.bloom {
        s.bloom = v;
    }
    if let Some(p) = &o.background {
        s.background = Some(p.clone());
    }
    if let Some(v) = o.bg_brightness {
        s.bg_brightness = v;
    }
    if let Some(v) = o.bg_blur {
        s.bg_blur = v;
    }
    if let Some(t) = &o.title {
        s.title.clone_from(t);
    }
    if let Some(t) = &o.subtitle {
        s.subtitle.clone_from(t);
    }
    if o.no_title {
        s.show_title = false;
    }
    if let Some(p) = &o.audio {
        s.audio = Some(p.clone());
    }
    if let Some(v) = o.audio_offset {
        s.audio_offset = v;
    }
    if let Some(v) = o.audio_volume {
        s.audio_volume = v;
    }
    if o.no_extend {
        s.extend_to_audio = false;
    }
    if let Some(f) = o.fps {
        s.fps = f;
    }
}

fn fmt_duration(d: Duration) -> String {
    let s = d.as_secs();
    format!("{:02}:{:02}", s / 60, s % 60)
}

pub fn run(args: &[String]) -> ExitCode {
    let o = match parse(args) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("✗ {e}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };

    // Proje dosyası: eser ve bütün ayarlar projeden; komut satırı seçenekleri üstüne yazar.
    let (input, project_settings) = if is_project(&o.input) {
        match Project::load(&o.input) {
            Ok(p) => (p.input, Some(p.settings)),
            Err(e) => {
                eprintln!("✗ {}: {e}", o.input.display());
                return ExitCode::FAILURE;
            }
        }
    } else {
        (o.input.clone(), None)
    };

    let song = match legato_import::load(&input, &ImportOptions::default()) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("✗ {}: {e}", input.display());
            return ExitCode::FAILURE;
        }
    };

    let mut settings = project_settings.unwrap_or_else(|| {
        let mut s = Settings { bg_blur: 0.0, ..Settings::default() };
        s.adopt_song(&song);
        s
    });
    apply(&o, &mut settings);
    if let Some(a) = o.aspect {
        settings.aspect = a;
    }

    // Biçim verilmediyse çıktı dosyasının uzantısından (ör. video.webm) anlaşılır.
    if o.format.is_none()
        && let Some(f) = o.output.as_deref().and_then(VideoFormat::from_extension)
    {
        f.id().clone_into(&mut settings.format);
    }
    let output = o.output.clone().unwrap_or_else(|| o.input.with_extension(settings.video_format().extension()));
    let mut video = settings.video_settings(output.clone(), TAIL);
    if let Some((w, h)) = o.size {
        (video.width, video.height) = (w, h);
        // --res bir ön ayarsa (kısa kenar) seçilen en-boy oranı korunur.
        if let Some(a) = o.aspect {
            (video.width, video.height) = a.size(w.min(h));
        }
    }
    if o.portrait && video.width > video.height {
        (video.width, video.height) = (video.height, video.width);
    }
    video.encoder = o.encoder;
    video.max_seconds = o.seconds;
    video.encode = !o.no_encode;
    let style = settings.style();

    println!("Eqo Legato · render");
    println!("  Eser       : {}", song.title.as_deref().unwrap_or("—"));
    println!("  Notalar    : {}", song.timeline.notes().len());
    if let Some(a) = &video.audio {
        println!("  Ses        : {} (kaydırma {:+.3} sn)", a.path.display(), a.offset);
    }
    println!("  Çıktı      : {} ({}×{} @ {} FPS)", output.display(), video.width, video.height, video.fps);

    let mut last_print = Duration::ZERO;
    let result = render_video(&song.timeline, &style, &video, |p: &Progress| {
        // Ekranı her karede değil, saniyede ~4 kez güncelle.
        if p.elapsed - last_print >= Duration::from_millis(250) || p.frame == p.total {
            last_print = p.elapsed;
            print!(
                "\r  İlerleme   : %{:>5.1}  kare {}/{}  {:.1} kare/sn  kalan {}   ",
                p.frame as f64 / p.total.max(1) as f64 * 100.0,
                p.frame,
                p.total,
                p.fps(),
                fmt_duration(p.eta())
            );
            let _ = std::io::stdout().flush();
        }
        true
    });
    println!();

    match result {
        Ok(s) => {
            println!("  Ekran kartı: {}", s.gpu);
            println!("  Kodlayıcı  : {}", s.encoder);
            println!(
                "✓ {} kare ({} video) {} içinde üretildi ({:.1} kare/sn).",
                s.frames,
                fmt_duration(Duration::from_secs_f64(s.video_seconds)),
                fmt_duration(s.elapsed),
                s.frames as f64 / s.elapsed.as_secs_f64().max(1e-9)
            );
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("✗ {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn args(s: &str) -> Vec<String> {
        s.split_whitespace().map(str::to_owned).collect()
    }

    #[test]
    fn parses_options() {
        let o = parse(&args(
            "eser.mid --res 4k --fps 120 --portrait --speed 2.5 -o x.mp4 --colors #FF0000,00FF00 \
             --audio ses.mp3 --audio-offset -0.5 --audio-volume 0.8 --no-extend",
        ))
        .unwrap();
        assert_eq!((o.size, o.fps), (Some((3840, 2160)), Some(120)));
        assert!(o.portrait && o.no_extend);
        assert_eq!(o.output, Some(PathBuf::from("x.mp4")));
        assert_eq!(o.colors.unwrap().len(), 2);
        assert_eq!(o.audio_offset, Some(-0.5));

        let mut s = Settings::default();
        let o = parse(&args("e.mid --audio a.mp3 --audio-offset 1.5 --no-title --bloom 0")).unwrap();
        apply(&o, &mut s);
        assert_eq!(s.audio, Some(PathBuf::from("a.mp3")));
        assert!(!s.show_title && s.bloom == 0.0 && (s.audio_offset - 1.5).abs() < 1e-9);
    }

    #[test]
    fn rejects_bad_input() {
        assert!(parse(&args("")).is_err());
        assert!(parse(&args("a.mid --fps 5")).is_err());
        assert!(parse(&args("a.mid --res 1921x1080")).is_err());
        assert!(parse(&args("a.mid --encoder yok")).is_err());
        assert!(parse(&args("a.mid --bilinmeyen")).is_err());
        assert!(parse(&args("a.mid --colors kirmizi")).is_err());
        assert!(parse(&args("a.mid --audio-volume 9")).is_err());
    }

    #[test]
    fn detects_project_files() {
        assert!(is_project(Path::new("proje.legato")));
        assert!(is_project(Path::new("PROJE.LEGATO")));
        assert!(!is_project(Path::new("eser.musicxml")));
    }
}
