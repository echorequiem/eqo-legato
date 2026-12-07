//! Arka planda video çıktısı: arayüz donmaz, ilerleme izlenir, duraklatılıp iptal edilebilir.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use legato_core::Timeline;
use legato_export::{ExportError, Progress, Summary, VideoSettings, render_video};
use legato_render::Style;

#[derive(Debug)]
pub struct ExportJob {
    pub output: PathBuf,
    progress: Arc<Mutex<Option<Progress>>>,
    cancel: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    handle: Option<JoinHandle<Result<Summary, ExportError>>>,
}

/// Bitmiş bir işin sonucu.
#[derive(Debug)]
pub enum Finished {
    Done(Summary),
    Cancelled,
    Failed(String),
}

impl ExportJob {
    pub fn start(timeline: Timeline, style: Style, settings: VideoSettings) -> Self {
        let progress = Arc::new(Mutex::new(None));
        let cancel = Arc::new(AtomicBool::new(false));
        let paused = Arc::new(AtomicBool::new(false));
        let output = settings.output.clone();
        let (p, c, z) = (Arc::clone(&progress), Arc::clone(&cancel), Arc::clone(&paused));
        let handle = std::thread::Builder::new()
            .name("legato-video".into())
            .spawn(move || {
                render_video(&timeline, &style, &settings, |prog| {
                    if let Ok(mut slot) = p.lock() {
                        *slot = Some(*prog);
                    }
                    // Duraklatılmışsa bir sonraki kareye geçmeden bekler (iptal her zaman geçer).
                    while z.load(Ordering::Relaxed) && !c.load(Ordering::Relaxed) {
                        std::thread::sleep(std::time::Duration::from_millis(40));
                    }
                    !c.load(Ordering::Relaxed)
                })
            })
            .ok();
        Self { output, progress, cancel, paused, handle }
    }

    pub fn progress(&self) -> Option<Progress> {
        self.progress.lock().ok().and_then(|p| *p)
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    pub fn set_paused(&self, paused: bool) {
        self.paused.store(paused, Ordering::Relaxed);
    }

    pub fn is_paused(&self) -> bool {
        self.paused.load(Ordering::Relaxed)
    }

    pub fn is_cancelling(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    /// İş bittiyse sonucunu döndürür (bir kez).
    pub fn poll(&mut self) -> Option<Finished> {
        let finished = match &self.handle {
            Some(h) => h.is_finished(),
            None => true, // iş parçacığı hiç başlatılamadı
        };
        if !finished {
            return None;
        }
        Some(match self.handle.take().map(JoinHandle::join) {
            Some(Ok(Ok(summary))) => Finished::Done(summary),
            Some(Ok(Err(ExportError::Cancelled))) => Finished::Cancelled,
            Some(Ok(Err(e))) => Finished::Failed(e.to_string()),
            Some(Err(_)) => Finished::Failed("video iş parçacığı beklenmedik şekilde durdu".into()),
            None => Finished::Failed("video iş parçacığı başlatılamadı".into()),
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    use legato_core::{Note, Timeline};
    use legato_export::VideoSettings;
    use legato_render::{Gpu, Style};

    use super::{ExportJob, Finished};

    fn settings() -> VideoSettings {
        VideoSettings {
            width: 320,
            height: 180,
            fps: 30,
            output: PathBuf::from("kullanilmaz.mp4"),
            format: legato_export::VideoFormat::default(),
            encoder: None,
            tail: 0.5,
            max_seconds: Some(2.0),
            encode: false, // FFmpeg gerekmez: yalnızca render + okuma
            audio: None,
        }
    }

    fn timeline() -> Timeline {
        Timeline::new([Note { start: 0.0, end: 1.0, pitch: 60, velocity: 90, track: 0, channel: 0 }], [])
    }

    fn wait(job: &mut ExportJob) -> Finished {
        let started = Instant::now();
        loop {
            if let Some(f) = job.poll() {
                return f;
            }
            assert!(started.elapsed() < Duration::from_secs(60), "iş bitmedi");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn finishes_and_reports_progress() {
        if Gpu::headless().is_err() {
            eprintln!("ekran kartı yok, test atlandı");
            return;
        }
        let mut job = ExportJob::start(timeline(), Style::default(), settings());
        match wait(&mut job) {
            Finished::Done(s) => assert_eq!(s.frames, 60),
            other => panic!("beklenmeyen sonuç: {other:?}"),
        }
        let p = job.progress().unwrap();
        assert_eq!(p.frame, p.total);
    }

    #[test]
    fn can_be_cancelled() {
        if Gpu::headless().is_err() {
            eprintln!("ekran kartı yok, test atlandı");
            return;
        }
        let mut s = settings();
        s.max_seconds = None;
        s.tail = 600.0; // uzun bir iş: iptal edilmeden bitmez
        let mut job = ExportJob::start(timeline(), Style::default(), s);
        job.set_paused(true);
        assert!(job.is_paused());
        job.cancel();
        assert!(matches!(wait(&mut job), Finished::Cancelled));
    }
}
