//! Önizlemede ses çalma.
//!
//! Görüntü kendi saatiyle akıcı ilerler; ses her karede bu saate göre
//! denetlenir ve kayma belli bir sınırı aşarsa konumu düzeltilir. Böylece
//! görüntü hiçbir zaman sesi beklemez, ses de görüntüden kopmaz.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink, Player, Source};

/// Bu kadar kayma olursa ses yeniden konumlanır (saniye).
const MAX_DRIFT: f64 = 0.08;
/// İki düzeltme arasındaki en kısa süre (sürekli konumlanıp cızırdamasın).
const RESYNC_COOLDOWN: Duration = Duration::from_millis(400);

pub struct AudioPreview {
    // Çıkış açık kaldığı sürece ses çalar; sırası önemli değil ama saklanmalı.
    _output: MixerDeviceSink,
    player: Player,
    path: PathBuf,
    length: Option<f64>,
    last_resync: Instant,
}

impl AudioPreview {
    /// Varsayılan ses çıkışını açar ve dosyayı yükler.
    pub fn open(path: &Path) -> Result<Self, String> {
        let mut output = DeviceSinkBuilder::open_default_sink().map_err(|e| format!("ses çıkışı açılamadı: {e}"))?;
        output.log_on_drop(false);
        let player = Player::connect_new(output.mixer());
        player.pause();
        let mut audio =
            Self { _output: output, player, path: path.to_path_buf(), length: None, last_resync: Instant::now() };
        audio.reload()?;
        Ok(audio)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn reload(&mut self) -> Result<(), String> {
        let file = File::open(&self.path).map_err(|e| format!("ses dosyası açılamadı: {e}"))?;
        let decoder = Decoder::try_from(file).map_err(|e| format!("ses dosyası çözülemedi: {e}"))?;
        self.length = decoder.total_duration().map(|d| d.as_secs_f64());
        self.player.clear();
        self.player.append(decoder);
        self.player.pause();
        Ok(())
    }

    /// Sesi önizleme saatine uydurur. `t`: eser zamanı; `offset`: sesin
    /// başlangıcının eser zamanındaki yeri.
    pub fn sync(&mut self, t: f64, playing: bool, offset: f64, volume: f32) {
        self.player.set_volume(volume.max(0.0));
        let target = t - offset;
        let in_range = target >= 0.0 && self.length.is_none_or(|len| target < len);
        if !playing || !in_range {
            if !self.player.is_paused() {
                self.player.pause();
            }
            return;
        }
        if self.player.empty() && self.reload().is_err() {
            return;
        }
        let pos = Duration::from_secs_f64(target);
        if self.player.is_paused() {
            let _ = self.player.try_seek(pos);
            self.player.play();
            self.last_resync = Instant::now();
            return;
        }
        let drift = (self.player.get_pos().as_secs_f64() - target).abs();
        if drift > MAX_DRIFT && self.last_resync.elapsed() >= RESYNC_COOLDOWN {
            let _ = self.player.try_seek(pos);
            self.last_resync = Instant::now();
        }
    }
}
