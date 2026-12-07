//! FFmpeg'in bulunması, kodlayıcı seçimi ve ham karelerin boruyla aktarılması.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

/// H.264 kodlayıcıları, tercih sırasına göre (önce donanım, en son yazılım).
/// (Linux'ta VAAPI, ayrı bir donanım yükleme filtresi gerektirdiği için ileride eklenecek.)
pub const H264_PREFERENCE: &[Encoder] = &[
    Encoder { name: "h264_nvenc", hardware: true },
    Encoder { name: "h264_amf", hardware: true },
    Encoder { name: "h264_qsv", hardware: true },
    Encoder { name: "h264_mf", hardware: true },
    Encoder { name: "libx264", hardware: false },
];

/// H.265 / HEVC kodlayıcıları, tercih sırasına göre.
pub const HEVC_PREFERENCE: &[Encoder] = &[
    Encoder { name: "hevc_nvenc", hardware: true },
    Encoder { name: "hevc_amf", hardware: true },
    Encoder { name: "hevc_qsv", hardware: true },
    Encoder { name: "hevc_mf", hardware: true },
    Encoder { name: "libx265", hardware: false },
];

/// VP9 kodlayıcısı (WebM için; yazılım).
pub const VP9_PREFERENCE: &[Encoder] = &[Encoder { name: "libvpx-vp9", hardware: false }];

/// Bir video kodlayıcısı.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Encoder {
    pub name: &'static str,
    pub hardware: bool,
}

/// Video sıkıştırma biçimi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Codec {
    H264,
    Hevc,
    Vp9,
}

impl Codec {
    /// Bu biçimin kodlayıcıları, tercih sırasına göre.
    #[must_use]
    pub fn encoders(self) -> &'static [Encoder] {
        match self {
            Self::H264 => H264_PREFERENCE,
            Self::Hevc => HEVC_PREFERENCE,
            Self::Vp9 => VP9_PREFERENCE,
        }
    }

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::H264 => "H.264",
            Self::Hevc => "H.265",
            Self::Vp9 => "VP9",
        }
    }
}

/// Video dosyasının biçimi: kapsayıcı + video sıkıştırması (+ uygun ses biçimi).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VideoFormat {
    /// En uyumlu: her oynatıcı, YouTube, sosyal medya.
    #[default]
    Mp4H264,
    /// Aynı kalitede daha küçük dosya (yeni cihazlar).
    Mp4Hevc,
    /// Video düzenleme programları (Final Cut, Premiere, DaVinci).
    MovH264,
    /// Matroska: yarıda kesilse de açılabilir.
    MkvH264,
    /// Web için açık biçim (VP9 + Opus); yavaş kodlanır.
    WebmVp9,
}

impl VideoFormat {
    pub const ALL: [Self; 5] = [Self::Mp4H264, Self::Mp4Hevc, Self::MovH264, Self::MkvH264, Self::WebmVp9];

    #[must_use]
    pub fn codec(self) -> Codec {
        match self {
            Self::Mp4H264 | Self::MovH264 | Self::MkvH264 => Codec::H264,
            Self::Mp4Hevc => Codec::Hevc,
            Self::WebmVp9 => Codec::Vp9,
        }
    }

    /// Dosya uzantısı (noktasız).
    #[must_use]
    pub fn extension(self) -> &'static str {
        match self {
            Self::Mp4H264 | Self::Mp4Hevc => "mp4",
            Self::MovH264 => "mov",
            Self::MkvH264 => "mkv",
            Self::WebmVp9 => "webm",
        }
    }

    /// Kısa ad, ör. "MP4 · H.264".
    #[must_use]
    pub fn label(self) -> String {
        format!("{} · {}", self.extension().to_uppercase(), self.codec().label())
    }

    /// Kalıcı kimlik (proje dosyası, komut satırı).
    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            Self::Mp4H264 => "mp4",
            Self::Mp4Hevc => "mp4-h265",
            Self::MovH264 => "mov",
            Self::MkvH264 => "mkv",
            Self::WebmVp9 => "webm",
        }
    }

    #[must_use]
    pub fn from_id(id: &str) -> Option<Self> {
        let id = id.trim().to_ascii_lowercase();
        Self::ALL.into_iter().find(|f| f.id() == id || (matches!(id.as_str(), "hevc" | "h265") && *f == Self::Mp4Hevc))
    }

    /// Dosya uzantısından biçim (bilinmeyen uzantı: `None`).
    #[must_use]
    pub fn from_extension(path: &Path) -> Option<Self> {
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        match ext.as_str() {
            "mp4" | "m4v" => Some(Self::Mp4H264),
            "mov" => Some(Self::MovH264),
            "mkv" => Some(Self::MkvH264),
            "webm" => Some(Self::WebmVp9),
            _ => None,
        }
    }

    fn audio_args(self) -> &'static [&'static str] {
        match self {
            Self::WebmVp9 => &["-c:a", "libopus", "-b:a", "256k", "-ar", "48000"],
            _ => &["-c:a", "aac", "-b:a", "320k", "-ar", "48000"],
        }
    }
}

impl Encoder {
    /// Ada göre kodlayıcı (listede yoksa yazılım kodlayıcısı sayılır).
    #[must_use]
    pub fn by_name(name: &str) -> Option<Self> {
        [H264_PREFERENCE, HEVC_PREFERENCE, VP9_PREFERENCE].into_iter().flatten().copied().find(|e| e.name == name)
    }

    /// Bu kodlayıcının sıkıştırma biçimi.
    #[must_use]
    pub fn codec(&self) -> Codec {
        if self.name.starts_with("hevc") || self.name == "libx265" {
            Codec::Hevc
        } else if self.name.contains("vp9") {
            Codec::Vp9
        } else {
            Codec::H264
        }
    }

    /// Yüksek kalite için kodlayıcıya özel ayarlar.
    fn quality_args(&self, width: u32, height: u32, fps: u32) -> Vec<String> {
        // Bit hızı gerektiren kodlayıcılar için: piksel/sn başına ~0.12 bit.
        let bitrate = (f64::from(width) * f64::from(height) * f64::from(fps) * 0.12) as u64;
        let s = |v: &[&str]| v.iter().map(|x| (*x).to_owned()).collect::<Vec<_>>();
        match self.name {
            "libx264" => s(&["-preset", "medium", "-crf", "17", "-pix_fmt", "nv12"]),
            "h264_nvenc" => {
                s(&["-preset", "p6", "-tune", "hq", "-rc", "vbr", "-cq", "19", "-b:v", "0", "-pix_fmt", "nv12"])
            }
            "h264_amf" => s(&["-quality", "quality", "-rc", "cqp", "-qp_i", "18", "-qp_p", "20", "-pix_fmt", "nv12"]),
            "h264_qsv" => s(&["-preset", "slow", "-global_quality", "20", "-pix_fmt", "nv12"]),
            "libx265" => s(&["-preset", "medium", "-crf", "19", "-pix_fmt", "yuv420p", "-tag:v", "hvc1"]),
            "hevc_nvenc" => s(&[
                "-preset", "p6", "-tune", "hq", "-rc", "vbr", "-cq", "21", "-b:v", "0", "-pix_fmt", "nv12", "-tag:v",
                "hvc1",
            ]),
            "hevc_amf" => s(&[
                "-quality", "quality", "-rc", "cqp", "-qp_i", "20", "-qp_p", "22", "-pix_fmt", "nv12", "-tag:v", "hvc1",
            ]),
            "hevc_qsv" => s(&["-preset", "slow", "-global_quality", "22", "-pix_fmt", "nv12", "-tag:v", "hvc1"]),
            "libvpx-vp9" => s(&[
                "-crf",
                "24",
                "-b:v",
                "0",
                "-deadline",
                "good",
                "-cpu-used",
                "4",
                "-row-mt",
                "1",
                "-pix_fmt",
                "yuv420p",
            ]),
            _ => {
                let mut v = s(&["-pix_fmt", "nv12", "-b:v"]);
                v.push(bitrate.to_string());
                v
            }
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum FfmpegError {
    #[error("FFmpeg bulunamadı. Uygulamanın yanındaki 'ffmpeg' klasörüne koyun ya da sisteme kurun.")]
    NotFound,
    #[error("FFmpeg çalıştırılamadı: {0}")]
    Io(#[from] std::io::Error),
    #[error("bu çözünürlükte ({1}×{2} @ {3} FPS) çalışan bir {0} kodlayıcısı yok")]
    NoEncoder(&'static str, u32, u32, u32),
    #[error("FFmpeg hata verdi: {0}")]
    Failed(String),
}

/// Bulunmuş bir FFmpeg programı.
#[derive(Debug, Clone)]
pub struct Ffmpeg {
    path: PathBuf,
}

impl Ffmpeg {
    /// FFmpeg'i arar: önce `EQO_LEGATO_FFMPEG` ortam değişkeni, sonra uygulamanın
    /// yanındaki `ffmpeg/` klasörü (paketlenmiş sürüm), en son sistem PATH'i.
    pub fn locate() -> Result<Self, FfmpegError> {
        let exe = if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" };
        let mut candidates: Vec<PathBuf> = Vec::new();
        if let Some(p) = std::env::var_os("EQO_LEGATO_FFMPEG") {
            candidates.push(PathBuf::from(p));
        }
        if let Some(dir) = std::env::current_exe().ok().as_deref().and_then(Path::parent) {
            candidates.push(dir.join("ffmpeg").join(exe));
            candidates.push(dir.join(exe));
        }
        candidates.push(PathBuf::from(exe));

        candidates.into_iter().map(|path| Self { path }).find(|f| f.version().is_ok()).ok_or(FfmpegError::NotFound)
    }

    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// `ffmpeg -version` çıktısının ilk satırı.
    pub fn version(&self) -> Result<String, FfmpegError> {
        let out = self.command().arg("-version").output()?;
        if !out.status.success() {
            return Err(FfmpegError::NotFound);
        }
        Ok(String::from_utf8_lossy(&out.stdout).lines().next().unwrap_or_default().to_owned())
    }

    /// Kodlayıcıyı küçük bir test videosuyla gerçekten dener. Listede görünen
    /// ama bu donanımda çalışmayan kodlayıcılar (ör. NVIDIA olmayan makinede
    /// NVENC) böylece elenir.
    #[must_use]
    pub fn encoder_works(&self, encoder: &Encoder) -> bool {
        self.encoder_works_at(encoder, 256, 256, 30)
    }

    /// Kodlayıcıyı tam olarak kullanılacak çözünürlük ve kare hızıyla, aynı
    /// ayarlarla dener (eski donanım kodlayıcıları 4K / 120 FPS'i desteklemeyebilir).
    #[must_use]
    pub fn encoder_works_at(&self, encoder: &Encoder, width: u32, height: u32, fps: u32) -> bool {
        self.command()
            .args(["-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i"])
            .arg(format!("color=c=black:s={width}x{height}:r={fps}:d=0.2"))
            .args(["-c:v", encoder.name])
            .args(encoder.quality_args(width, height, fps))
            .args(["-f", "null", "-"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }

    /// Bu makinede çalışan en iyi H.264 kodlayıcısı (küçük deneme boyutunda).
    #[must_use]
    pub fn best_h264(&self) -> Option<Encoder> {
        H264_PREFERENCE.iter().copied().find(|e| self.encoder_works(e))
    }

    /// Verilen çözünürlük ve kare hızında çalışan en iyi H.264 kodlayıcısı.
    #[must_use]
    pub fn best_h264_at(&self, width: u32, height: u32, fps: u32) -> Option<Encoder> {
        self.best_at(Codec::H264, width, height, fps)
    }

    /// Verilen biçim, çözünürlük ve kare hızında çalışan en iyi kodlayıcı.
    #[must_use]
    pub fn best_at(&self, codec: Codec, width: u32, height: u32, fps: u32) -> Option<Encoder> {
        codec.encoders().iter().copied().find(|e| self.encoder_works_at(e, width, height, fps))
    }

    /// Bir ses / video dosyasının süresi (saniye). Dosya okunamıyorsa hata döner;
    /// böylece bozuk ses dosyası render başlamadan fark edilir.
    pub fn media_duration(&self, path: &Path) -> Result<f64, FfmpegError> {
        // Çıktı belirtilmeden çalıştırılan ffmpeg bilgileri stderr'e yazar ve hata koduyla çıkar.
        let out = self.command().args(["-hide_banner", "-i"]).arg(path).output()?;
        let text = String::from_utf8_lossy(&out.stderr);
        parse_duration(&text).ok_or_else(|| {
            let reason = text.lines().last().unwrap_or("bilinmeyen biçim").trim().to_owned();
            FfmpegError::Failed(format!("{} okunamadı: {reason}", path.display()))
        })
    }

    /// Ham NV12 kareleri (GPU'da BT.709'a çevrilmiş) stdin'den okuyup `output`
    /// dosyasına MP4 yazan bir FFmpeg süreci başlatır. İşlemcide renk dönüşümü yapılmaz.
    /// `audio` verilirse ses parçası AAC olarak eklenir; video süresine göre
    /// sessizlikle doldurulur ya da kesilir.
    #[allow(clippy::too_many_arguments)]
    pub fn spawn_video(
        &self,
        encoder: &Encoder,
        format: VideoFormat,
        width: u32,
        height: u32,
        fps: u32,
        audio: Option<&AudioInput>,
        output: &Path,
    ) -> Result<VideoPipe, FfmpegError> {
        let mut cmd = self.command();
        cmd.args(["-hide_banner", "-loglevel", "error", "-nostats", "-y"])
            .args(["-f", "rawvideo", "-pix_fmt", "nv12", "-s", &format!("{width}x{height}"), "-r", &fps.to_string()])
            .args(["-color_range", "tv", "-colorspace", "bt709", "-i", "-"]);
        if let Some(a) = audio {
            cmd.arg("-i").arg(&a.path);
            cmd.args(["-map", "0:v:0", "-map", "1:a:0", "-af", &a.filter()]);
            cmd.args(format.audio_args()).arg("-shortest");
        }
        cmd.args(["-c:v", encoder.name]).args(encoder.quality_args(width, height, fps)).args([
            "-colorspace",
            "bt709",
            "-color_primaries",
            "bt709",
            "-color_trc",
            "bt709",
            "-color_range",
            "tv",
        ]);
        // Bazı donanım kodlayıcıları (ör. AMF) renk etiketlerini akışa yazmaz; bu
        // filtre BT.709 bilgisini her kodlayıcıda H.264 / H.265 akışına işler.
        let tags = "colour_primaries=1:transfer_characteristics=1:matrix_coefficients=1:video_full_range_flag=0";
        match encoder.codec() {
            Codec::H264 => {
                cmd.args(["-bsf:v", &format!("h264_metadata={tags}")]);
            }
            Codec::Hevc => {
                cmd.args(["-bsf:v", &format!("hevc_metadata={tags}")]);
            }
            Codec::Vp9 => {}
        }
        cmd.args(["-r", &fps.to_string()]);
        if matches!(format.extension(), "mp4" | "mov") {
            cmd.args(["-movflags", "+faststart"]);
        }
        cmd.arg(output).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped());

        let mut child = cmd.spawn()?;
        let stdin = child.stdin.take().ok_or_else(|| FfmpegError::Failed("stdin açılamadı".into()))?;

        // stderr okunmazsa FFmpeg tampon dolunca durur; ayrı iş parçacığında topla.
        let log = Arc::new(Mutex::new(String::new()));
        let stderr_thread = child.stderr.take().map(|mut stderr| {
            let log = Arc::clone(&log);
            std::thread::spawn(move || {
                let mut buf = [0u8; 4096];
                while let Ok(n) = stderr.read(&mut buf) {
                    if n == 0 {
                        break;
                    }
                    if let (Ok(mut l), Some(chunk)) = (log.lock(), buf.get(..n)) {
                        l.push_str(&String::from_utf8_lossy(chunk));
                        // Yalnızca son 16 KB tutulur.
                        if l.len() > 16_384 {
                            let cut = l.len() - 16_384;
                            let cut = (cut..l.len()).find(|&i| l.is_char_boundary(i)).unwrap_or(l.len());
                            l.drain(..cut);
                        }
                    }
                }
            })
        });

        Ok(VideoPipe { child, stdin: Some(stdin), log, stderr_thread })
    }

    fn command(&self) -> Command {
        let mut cmd = Command::new(&self.path);
        cmd.stdin(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        cmd
    }
}

/// Videoya eklenecek ses.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioInput {
    pub path: std::path::PathBuf,
    /// Ses dosyasının başlangıcının videodaki konumu (saniye). Negatifse sesin
    /// baş kısmı kırpılır.
    pub delay: f64,
    /// Ses düzeyi çarpanı (1 = değişmez).
    pub volume: f32,
}

impl AudioInput {
    /// FFmpeg ses filtresi: konuma oturt, video süresine kadar sessizlikle doldur, düzeyi ayarla.
    fn filter(&self) -> String {
        let place = if self.delay >= 0.0 {
            format!("adelay=delays={}:all=1", (self.delay * 1000.0).round() as i64)
        } else {
            format!("atrim=start={:.6},asetpts=PTS-STARTPTS", -self.delay)
        };
        format!("{place},apad,volume={:.4}", self.volume.max(0.0))
    }
}

/// `Duration: 00:02:31.25` satırını saniyeye çevirir.
fn parse_duration(ffmpeg_log: &str) -> Option<f64> {
    let rest = ffmpeg_log.split("Duration: ").nth(1)?;
    let stamp = rest.split(',').next()?.trim();
    let mut parts = stamp.split(':');
    let (h, m, s) = (parts.next()?, parts.next()?, parts.next()?);
    let secs = h.parse::<f64>().ok()? * 3600.0 + m.parse::<f64>().ok()? * 60.0 + s.parse::<f64>().ok()?;
    (secs.is_finite() && secs > 0.0).then_some(secs)
}

/// Çalışan bir FFmpeg kodlama süreci.
#[derive(Debug)]
pub struct VideoPipe {
    child: Child,
    stdin: Option<ChildStdin>,
    log: Arc<Mutex<String>>,
    stderr_thread: Option<JoinHandle<()>>,
}

impl VideoPipe {
    /// Bir kareyi (sıkı paketlenmiş RGBA) gönderir.
    pub fn write_frame(&mut self, rgba: &[u8]) -> Result<(), FfmpegError> {
        let Some(stdin) = self.stdin.as_mut() else {
            return Err(FfmpegError::Failed("kodlayıcı kapatılmış".into()));
        };
        stdin.write_all(rgba).map_err(|e| {
            // FFmpeg erken çıktıysa asıl sebep stderr'dedir.
            let log = self.log();
            FfmpegError::Failed(if log.is_empty() { e.to_string() } else { log })
        })
    }

    /// Girişi kapatır ve FFmpeg'in dosyayı tamamlamasını bekler.
    pub fn finish(mut self) -> Result<(), FfmpegError> {
        drop(self.stdin.take());
        let status = self.child.wait()?;
        if let Some(t) = self.stderr_thread.take() {
            let _ = t.join();
        }
        if status.success() { Ok(()) } else { Err(FfmpegError::Failed(self.log())) }
    }

    /// İşlemi yarıda keser (kısmi dosya kalabilir).
    pub fn abort(mut self) {
        drop(self.stdin.take());
        let _ = self.child.kill();
        let _ = self.child.wait();
    }

    fn log(&self) -> String {
        self.log.lock().map(|l| l.trim().to_owned()).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn software_fallback_is_last() {
        assert_eq!(H264_PREFERENCE.last().map(|e| e.name), Some("libx264"));
        assert!(H264_PREFERENCE.iter().filter(|e| !e.hardware).count() == 1);
    }

    #[test]
    fn duration_parsing() {
        let log = "Input #0, mp3, from 'a.mp3':\n  Duration: 00:02:31.25, start: 0.025057, bitrate: 96 kb/s";
        assert!((parse_duration(log).unwrap_or_default() - 151.25).abs() < 1e-9);
        assert_eq!(parse_duration("Duration: N/A, bitrate: N/A"), None);
        assert_eq!(parse_duration("hiçbir şey"), None);
    }

    #[test]
    fn audio_filter_places_and_trims() {
        let a = AudioInput { path: "a.mp3".into(), delay: 3.5, volume: 0.8 };
        assert_eq!(a.filter(), "adelay=delays=3500:all=1,apad,volume=0.8000");
        let b = AudioInput { delay: -1.25, ..a };
        assert_eq!(b.filter(), "atrim=start=1.250000,asetpts=PTS-STARTPTS,apad,volume=0.8000");
    }

    #[test]
    fn every_encoder_sets_pixel_format() {
        for e in [H264_PREFERENCE, HEVC_PREFERENCE, VP9_PREFERENCE].into_iter().flatten() {
            assert!(e.quality_args(1920, 1080, 60).iter().any(|a| a == "-pix_fmt"), "{}", e.name);
        }
    }

    #[test]
    fn formats_round_trip_and_match_their_encoders() {
        for f in VideoFormat::ALL {
            assert_eq!(VideoFormat::from_id(f.id()), Some(f));
            assert!(f.codec().encoders().iter().all(|e| e.codec() == f.codec()), "{f:?}");
            assert!(f.codec().encoders().last().is_some_and(|e| !e.hardware), "yazılım yedeği en sonda: {f:?}");
        }
        assert_eq!(VideoFormat::from_extension(Path::new("a.WEBM")), Some(VideoFormat::WebmVp9));
        assert_eq!(Encoder::by_name("libx265").map(|e| e.codec()), Some(Codec::Hevc));
    }
}
