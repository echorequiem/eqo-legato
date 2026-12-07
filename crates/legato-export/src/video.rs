//! Kare kare video çıktısı.
//!
//! Akış: GPU kareyi çizer → okuma halkası (3 yuva) kareyi alır → yazıcı iş
//! parçacığı FFmpeg'e aktarır. Kare tamponları baştan ayrılır ve dolaştırılır;
//! render sırasında bellek ayrılmaz. Zaman gerçek saate bağlı değildir:
//! her kare tam olarak `kare / fps` anında çizilir, bu yüzden çıktıda kare
//! atlaması olamaz — yavaş makine yalnızca daha uzun sürede bitirir.

use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use legato_core::Timeline;
use legato_render::{FrameReader, Gpu, PixelFormat, RenderError, Renderer, Style};

use crate::ffmpeg::{AudioInput, Encoder, Ffmpeg, FfmpegError, VideoFormat, VideoPipe};

/// Aynı anda yolda olan kare sayısı (GPU okuma halkası).
const READ_SLOTS: usize = 3;
/// Yazıcıya giden kuyruktaki en fazla kare.
const WRITE_QUEUE: usize = 3;

#[derive(Debug, Clone)]
pub struct VideoSettings {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub output: PathBuf,
    /// Dosya biçimi (kapsayıcı + sıkıştırma).
    pub format: VideoFormat,
    /// `None`: bu biçim ve çözünürlükte çalışan en iyi kodlayıcı otomatik seçilir.
    pub encoder: Option<Encoder>,
    /// Son notadan sonra eklenecek süre (saniye).
    pub tail: f64,
    /// Yalnızca videonun ilk bu kadar saniyesini üret (hızlı deneme için).
    pub max_seconds: Option<f64>,
    /// `false`: kareler çizilip okunur ama kodlanmaz/kaydedilmez (hız ölçümü).
    pub encode: bool,
    /// Videoya gömülecek ses parçası.
    pub audio: Option<AudioTrack>,
}

/// Ses parçası (MP3 / WAV / OGG / M4A / FLAC …).
#[derive(Debug, Clone, PartialEq)]
pub struct AudioTrack {
    pub path: PathBuf,
    /// Sesin başlangıcının eser zamanındaki yeri (saniye). Ses dosyasında ilk
    /// notadan önce sessizlik / giriş varsa negatif verilir. Videonun baştaki
    /// bekleme süresi otomatik eklenir: önizleme ile video aynı hizayı kullanır.
    pub offset: f64,
    /// Ses düzeyi çarpanı (1 = değişmez).
    pub volume: f32,
    /// Ses son notadan uzun sürüyorsa (yankı, kapanış) videoyu ses bitene kadar uzat.
    pub extend_video: bool,
}

/// İlerleme bilgisi.
#[derive(Debug, Clone, Copy)]
pub struct Progress {
    pub frame: u64,
    pub total: u64,
    pub elapsed: Duration,
}

impl Progress {
    /// Saniyedeki işlenen kare.
    #[must_use]
    pub fn fps(&self) -> f64 {
        self.frame as f64 / self.elapsed.as_secs_f64().max(1e-9)
    }

    /// Tahmini kalan süre.
    #[must_use]
    pub fn eta(&self) -> Duration {
        let fps = self.fps();
        if fps <= 0.0 {
            return Duration::ZERO;
        }
        Duration::from_secs_f64(self.total.saturating_sub(self.frame) as f64 / fps)
    }
}

/// Tamamlanan bir çıktının özeti.
#[derive(Debug, Clone)]
pub struct Summary {
    pub frames: u64,
    pub encoder: &'static str,
    pub gpu: String,
    pub elapsed: Duration,
    pub video_seconds: f64,
}

#[derive(Debug, thiserror::Error)]
pub enum ExportError {
    #[error(transparent)]
    Ffmpeg(#[from] FfmpegError),
    #[error(transparent)]
    Render(#[from] RenderError),
    #[error("kullanıcı iptal etti")]
    Cancelled,
}

/// Eseri videoya dönüştürür. `progress` her karede çağrılır; `false` döndürürse
/// işlem iptal edilir ve yarım dosya silinir.
pub fn render_video(
    timeline: &Timeline,
    style: &Style,
    settings: &VideoSettings,
    mut progress: impl FnMut(&Progress) -> bool,
) -> Result<Summary, ExportError> {
    let (w, h, fps) = (settings.width, settings.height, settings.fps.max(1));

    let encoder = if settings.encode {
        let ffmpeg = Ffmpeg::locate()?;
        let codec = settings.format.codec();
        let encoder = match settings.encoder {
            Some(e) if e.codec() == codec && ffmpeg.encoder_works_at(&e, w, h, fps) => e,
            Some(_) | None => {
                ffmpeg.best_at(codec, w, h, fps).ok_or(FfmpegError::NoEncoder(codec.label(), w, h, fps))?
            }
        };
        Some((ffmpeg, encoder))
    } else {
        None
    };

    let gpu = Gpu::headless()?;
    let mut renderer = Renderer::new(&gpu, timeline, style, w, h)?;
    let mut reader = FrameReader::new(&gpu, w, h, READ_SLOTS, PixelFormat::Nv12)?;

    // İlk nota ekranın tepesinden düşmeye başlasın diye baştaki boşluk.
    let lead_in = legato_render::style::lead_in(style);
    let mut video_seconds = timeline.duration() + lead_in + settings.tail.max(0.0);

    // Ses: render başlamadan okunabildiği doğrulanır, videodaki yeri hesaplanır.
    let audio = match (&encoder, &settings.audio) {
        (Some((ffmpeg, _)), Some(track)) => {
            let length = ffmpeg.media_duration(&track.path)?;
            let delay = lead_in + track.offset;
            if track.extend_video {
                video_seconds = video_seconds.max(delay + length);
            }
            Some(AudioInput { path: track.path.clone(), delay, volume: track.volume })
        }
        _ => None,
    };

    if let Some(max) = settings.max_seconds.filter(|m| *m > 0.0) {
        video_seconds = video_seconds.min(max);
    }
    let total = (video_seconds * f64::from(fps)).ceil() as u64;

    let pipe = match &encoder {
        Some((ffmpeg, enc)) => {
            Some(ffmpeg.spawn_video(enc, settings.format, w, h, fps, audio.as_ref(), &settings.output)?)
        }
        None => None,
    };

    // Yazıcı iş parçacığı: kareleri FFmpeg'e aktarır, boşalan tamponu geri yollar.
    let frame_bytes = reader.frame_bytes();
    let (frame_tx, frame_rx) = mpsc::sync_channel::<Vec<u8>>(WRITE_QUEUE);
    let (pool_tx, pool_rx) = mpsc::channel::<Vec<u8>>();
    for _ in 0..WRITE_QUEUE + 1 {
        let _ = pool_tx.send(vec![0u8; frame_bytes]);
    }
    let writer = std::thread::spawn(move || -> Result<Option<VideoPipe>, FfmpegError> {
        let mut pipe = pipe;
        for buf in frame_rx {
            if let Some(p) = pipe.as_mut()
                && let Err(e) = p.write_frame(&buf)
            {
                if let Some(p) = pipe.take() {
                    p.abort();
                }
                return Err(e);
            }
            if pool_tx.send(buf).is_err() {
                break;
            }
        }
        Ok(pipe)
    });

    let stopped = || RenderError::Readback("video kodlayıcısı beklenmedik şekilde durdu".into());
    let mut sink = |rgba: &[u8]| -> Result<(), RenderError> {
        let mut buf = pool_rx.recv().map_err(|_| stopped())?;
        if let (Some(dst), Some(src)) = (buf.get_mut(..rgba.len()), rgba.get(..)) {
            dst.copy_from_slice(src);
        }
        frame_tx.send(buf).map_err(|_| stopped())
    };

    let started = Instant::now();
    let mut outcome: Result<(), ExportError> = Ok(());
    for frame in 0..total {
        let t = frame as f64 / f64::from(fps) - lead_in;
        if let Err(e) = reader.push(&gpu, &mut renderer, t, &mut sink) {
            outcome = Err(e.into());
            break;
        }
        let p = Progress { frame: frame + 1, total, elapsed: started.elapsed() };
        if !progress(&p) {
            outcome = Err(ExportError::Cancelled);
            break;
        }
    }
    if outcome.is_ok() {
        outcome = reader.flush(&gpu, &mut sink).map_err(Into::into);
    }
    // Kanalı kapat: yazıcı kuyruğu boşaltıp çıkar.
    drop(frame_tx);

    // Yazıcının sonucu: FFmpeg hata verdiyse asıl sebep odur.
    let pipe = match writer.join() {
        Ok(Ok(pipe)) => pipe,
        Ok(Err(e)) => {
            remove_partial(settings);
            return Err(e.into());
        }
        Err(_) => {
            remove_partial(settings);
            return Err(FfmpegError::Failed("yazıcı iş parçacığı çöktü".into()).into());
        }
    };
    if let Err(e) = outcome {
        if let Some(p) = pipe {
            p.abort();
        }
        remove_partial(settings);
        return Err(e);
    }
    if let Some(p) = pipe
        && let Err(e) = p.finish()
    {
        remove_partial(settings);
        return Err(e.into());
    }

    Ok(Summary {
        frames: total,
        encoder: encoder.map_or("yok (yalnızca render)", |(_, e)| e.name),
        gpu: gpu.describe(),
        elapsed: started.elapsed(),
        video_seconds,
    })
}

fn remove_partial(settings: &VideoSettings) {
    if settings.encode {
        let _ = std::fs::remove_file(&settings.output);
    }
}
