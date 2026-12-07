//! Eqo Legato ana penceresi — Eqo Partitura 1.1.1 ile aynı "Diapason · Sahne" düzeni:
//! solda ince adım çubuğu (01–05; eser açılmadan 02–05 kilitli), üstte sayfa başlığı ve
//! sağ üstte geri / kaydet / ileri, altında numaralı bölümlü düz kartlar. Kartlar sayfa
//! açılırken sırayla aşağıdan yükselerek belirir.
//!
//! 1. **İçerik** — eser, kayıtlı projeler, müzik, video biçimi ve başlık kartı (7 şablon).
//! 2. **Arka plan** — sahne önizlemesi; sağda sekmeli kart (arka plan / müzik).
//! 3. **Ayarlar** — üstte sahne, ortada cam oynatma çubuğu, altta sekmeli ayar kartı.
//! 4. **Önizleme** — videonun render edilecek hâli, bölümler şeridiyle.
//! 5. **Render** — özet, dosya biçimi ve render halkaları (duraklat / iptal).
//!
//! İlkeler:
//! - Arayüz hiçbir zaman donmaz: video ayrı iş parçacığında üretilir.
//! - Önizleme her zaman tam netlikte çizilir (çözünürlük düşürülmez). Oynatırken bir
//!   ayar değiştirilirse önizleme kendiliğinden durur; ayar yerinde uygulanır.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use eframe::egui::emath::GuiRounding as _;
use eframe::egui::{self, RichText, Stroke};
use eframe::egui_wgpu::RenderState;
use legato_import::{ImportOptions, Song};
use legato_project::{Aspect, FRAME_RATES, Project, RESOLUTIONS, Settings, TextAlign, Theme, VideoFormat};
use legato_render::Gpu;
use legato_render::style::{
    Effects, KeyRange, ParticleEffect, TITLE_FADE_IN, TitleAlign, TitleCard, TitleTemplate, lead_in, title_intro,
};

use crate::audio::AudioPreview;
use crate::export_job::{ExportJob, Finished};
use crate::i18n::{t, tf};
use crate::intro::Intro;
use crate::preview::Preview;
use crate::theme;
use crate::widgets::{self, hint, section, segmented, slider, toggle_row};

mod content;
mod parts;
mod render_page;
mod sidebar;
mod stage;
mod tour;

use parts::*;
use sidebar::SIDEBAR_W;
use tour::Tour;

/// Ağır değişikliklerin (boyut, başlık yazısı, arka plan görseli) önizlemeye
/// yansıması için beklenen durulma süresi.
const REBUILD_DEBOUNCE: Duration = Duration::from_millis(220);
/// Son notadan sonra önizlemede ve videoda bırakılan süre.
const TAIL: f64 = 2.0;
/// Kartlar arası boşluk.
const GAP: f32 = 18.0;

/// Şablon önizlemelerinin kurulduğu yazılar ve vurgu rengi.
/// Şablon önizlemesinin anahtarı: yazılar, vurgu rengi, şablon, hiza ve önizleme ekranının boyutu.
#[derive(Debug, Clone, PartialEq)]
struct ThumbKey {
    title: String,
    opus: String,
    subtitle: String,
    accent: [u8; 3],
    template: TitleTemplate,
    align: TitleAlign,
    screen: (u32, u32),
}
/// Şablon önizlemelerinin çizildiği video boyutu (küçük kutulara mipmap ile küçültülür).
/// Kayıtlı projeler listesinde tutulan en fazla proje.
const RECENT_MAX: usize = 12;

/// 02 Arka plan sayfasının yan kart sekmeleri.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StageTab {
    Background,
    Music,
}

/// 03 Ayarlar sayfasının ayar kartı sekmeleri.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LookTab {
    View,
    Notes,
    Light,
    Particles,
}

struct Loaded {
    path: PathBuf,
    song: Song,
}

/// Önizlemenin kurulduğu ayarlar ve boyut.
#[derive(Clone, PartialEq)]
struct PreviewKey {
    settings: Settings,
    size: (u32, u32),
}

enum Status {
    None,
    Info(String),
    Done(String),
    Error(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    Content,
    Background,
    Settings,
    Preview,
    Render,
}

impl Page {
    const ALL: [Self; 5] = [Self::Content, Self::Background, Self::Settings, Self::Preview, Self::Render];

    fn name(self) -> &'static str {
        match self {
            Self::Content => "İçerik",
            Self::Background => "Arka plan",
            Self::Settings => "Ayarlar",
            Self::Preview => "Önizleme",
            Self::Render => "Render",
        }
    }

    fn index(self) -> usize {
        match self {
            Self::Content => 0,
            Self::Background => 1,
            Self::Settings => 2,
            Self::Preview => 3,
            Self::Render => 4,
        }
    }

    /// Önizleme sahnesi olan (oynatılabilen) sayfa mı?
    fn has_stage(self) -> bool {
        matches!(self, Self::Background | Self::Settings | Self::Preview)
    }

    fn prev(self) -> Option<Self> {
        self.index().checked_sub(1).and_then(|i| Self::ALL.get(i).copied())
    }

    fn next(self) -> Option<Self> {
        Self::ALL.get(self.index() + 1).copied()
    }
}

pub struct EqoLegatoApp {
    gpu: Gpu,
    render_state: RenderState,
    settings: Settings,
    song: Option<Loaded>,
    page: Page,
    preview: Option<Preview>,
    applied: Option<PreviewKey>,
    pending: Option<(PreviewKey, Instant)>,
    playing: bool,
    time: f64,
    export: Option<ExportJob>,
    /// Render halkalarının durumu ve o duruma geçildiği an.
    spin: (widgets::SpinState, Instant),
    /// Render'ın dönerek geçirdiği süre (duraklatınca durur).
    run_t: f32,
    stage_tab: StageTab,
    look_tab: LookTab,
    /// Son açılan / kaydedilen projeler (en yenisi başta).
    recent: Vec<PathBuf>,
    /// Seçili başlık şablonunun önizlemesi.
    thumbs: Option<(ThumbKey, egui::TextureHandle)>,
    /// Video tam ekranda: `Some(pencere önceden tam ekran mıydı)`.
    video_full: Option<bool>,
    /// Tam ekranda farenin son kıpırdadığı an (denetimler bir süre sonra gizlenir).
    full_active: Instant,
    /// Kartların giriş animasyonu için son çizilen sayfa.
    shown_page: Option<Page>,
    /// Son render'ın ilerlemesi (bittikten sonra da yüzde görünsün).
    last_progress: f32,
    /// Render sayfasında seçilen çıktı dosyası (`None`: eserin yanına).
    output: Option<PathBuf>,
    /// Son başarıyla üretilen video (klasörünü açmak için).
    last_video: Option<PathBuf>,
    status: Status,
    /// Önizleme sesi (ses seçilmişse ve ses çıkışı varsa).
    audio: Option<AudioPreview>,
    /// Sesi açılamayan dosya: aynı hata her karede yeniden denenmesin.
    audio_failed: Option<PathBuf>,
    /// Açık projenin dosyası (kaydet ile aynı yere yazılır).
    project_path: Option<PathBuf>,
    /// Açılış animasyonu (oynarken uygulama arayüzü çizilmez).
    intro: Option<Intro>,
    /// Pencere açılış boyutundan (640×360, çerçevesiz) uygulama penceresine büyütüldü mü.
    window_opened: bool,
    /// Uygulama penceresinin belirdiği an (açılıştan sonra 260 ms'de yumuşakça belirir).
    revealed_at: Option<Instant>,
    /// Kaydedilmiş hâl: (eser dosyası, ayarlar). Farklıysa kaydedilmemiş değişiklik var.
    saved: Option<(PathBuf, Settings)>,
    /// Kapatma onayı penceresi açık mı.
    close_dialog: bool,
    /// Kullanıcı kapatmayı onayladı: bir sonraki kapatma isteği engellenmez.
    close_approved: bool,
    /// Geliştirme: ekran görüntüsü turu (bkz. [`TOUR`]).
    tour: Option<Tour>,
}

impl EqoLegatoApp {
    pub fn new(ctx: &egui::Context, render_state: RenderState, initial: Option<PathBuf>) -> Self {
        crate::sound::init();
        let gpu = Gpu::from_device(&render_state.adapter, render_state.device.clone(), render_state.queue.clone());
        let tour = std::env::var_os("EQO_LEGATO_EKRAN").map(|dir| Tour {
            dir: PathBuf::from(dir),
            step: 0,
            frames: 0,
            requested: false,
            intro_shot: false,
            saved: Arc::new(AtomicBool::new(false)),
        });
        let mut app = Self {
            gpu,
            render_state,
            settings: Settings::default(),
            song: None,
            page: Page::Content,
            preview: None,
            applied: None,
            pending: None,
            playing: false,
            time: 0.0,
            export: None,
            spin: (widgets::SpinState::Idle, Instant::now()),
            run_t: 0.0,
            stage_tab: StageTab::Background,
            look_tab: LookTab::View,
            recent: load_recent(),
            thumbs: None,
            video_full: None,
            full_active: Instant::now(),
            shown_page: None,
            last_progress: 0.0,
            output: None,
            last_video: None,
            status: Status::None,
            audio: None,
            audio_failed: None,
            project_path: None,
            intro: Intro::new(ctx),
            window_opened: false,
            revealed_at: None,
            saved: None,
            close_dialog: false,
            close_approved: false,
            tour,
        };
        if let Some(path) = initial {
            app.open_any(&path);
        }
        app
    }

    /// Sürüklenen / komut satırından verilen dosyayı türüne göre açar.
    fn open_any(&mut self, path: &Path) {
        match kind_of(path) {
            FileKind::Project => self.open_project(path),
            FileKind::Image => self.settings.background = Some(path.to_path_buf()),
            FileKind::Audio => {
                self.settings.audio = Some(path.to_path_buf());
                self.audio_failed = None;
            }
            FileKind::Score => self.open(path),
        }
    }

    fn open_project(&mut self, path: &Path) {
        match Project::load(path) {
            Ok(project) => {
                self.open(&project.input);
                if self.song.is_some() {
                    // Eser açıldıktan sonra: başlık alanları projedekiyle değişsin.
                    self.settings = project.settings;
                    self.saved = self.song.as_ref().map(|s| (s.path.clone(), self.settings.clone()));
                    self.project_path = Some(path.to_path_buf());
                    self.audio_failed = None;
                    self.time = self.opening_time();
                    self.status = Status::Info(tf("Proje açıldı: {}", &[&file_name(path)]));
                    self.remember(path);
                }
            }
            Err(e) => self.status = Status::Error(format!("{}: {e}", file_name(path))),
        }
    }

    /// Projeyi kaydeder; kaydedildiyse `true` (iletişim kutusundan vazgeçildiyse `false`).
    fn save_project(&mut self, ask: bool) -> bool {
        let Some(loaded) = &self.song else { return false };
        let target = match (&self.project_path, ask) {
            (Some(p), false) => Some(p.clone()),
            _ => rfd::FileDialog::new()
                .add_filter(t("Eqo Legato projesi"), &[legato_project::EXTENSION])
                .set_file_name(file_name(&loaded.path.with_extension(legato_project::EXTENSION)))
                .save_file(),
        };
        let Some(path) = target else { return false };
        match Project::new(loaded.path.clone(), self.settings.clone()).save(&path) {
            Ok(()) => {
                self.status = Status::Done(tf("Kaydedildi: {}", &[&file_name(&path)]));
                self.saved = Some((loaded.path.clone(), self.settings.clone()));
                self.remember(&path);
                self.project_path = Some(path);
                true
            }
            Err(e) => {
                self.status = Status::Error(e.to_string());
                false
            }
        }
    }

    fn open(&mut self, path: &Path) {
        match legato_import::load(path, &ImportOptions::default()) {
            Ok(song) => {
                self.project_path = None;
                self.output = None;
                self.settings.adopt_song(&song);
                self.status = Status::Info(tf("Açıldı: {}", &[&file_name(path)]));
                self.song = Some(Loaded { path: path.to_path_buf(), song });
                // Yeni açılan eser henüz bir projeye kaydedilmedi.
                self.saved = None;
                self.time = self.opening_time();
                self.playing = false;
                self.drop_preview();
            }
            Err(e) => self.status = Status::Error(format!("{}: {e}", file_name(path))),
        }
    }

    fn pick_score(&mut self) {
        let picked = rfd::FileDialog::new()
            .add_filter(
                t("MIDI / MusicXML / Eqo Legato projesi"),
                &["mid", "midi", "musicxml", "xml", "mxl", legato_project::EXTENSION],
            )
            .pick_file();
        if let Some(path) = picked {
            self.open_any(&path);
        }
    }

    fn drop_preview(&mut self) {
        if let Some(p) = self.preview.take() {
            p.release(&self.render_state);
        }
        self.applied = None;
        self.pending = None;
    }

    /// Eser açıldığında önizlemenin durduğu an: başlık varsa tam görünür olduğu an,
    /// yoksa videonun başı (duraklatılmış önizleme boş görünmesin).
    fn opening_time(&self) -> f64 {
        let style = self.settings.style();
        let fade = if title_intro(&style) > 0.0 { TITLE_FADE_IN } else { 0.0 };
        -lead_in(&style) + fade
    }

    fn time_range(&self) -> (f64, f64) {
        let start = -lead_in(&self.settings.style());
        let end = self.song.as_ref().map_or(0.0, |s| s.song.timeline.duration()) + TAIL;
        (start, end.max(start + 0.1))
    }

    /// Projeyi kayıtlı projeler listesinin başına alır.
    fn remember(&mut self, path: &Path) {
        push_recent(&mut self.recent, path);
        save_recent(&self.recent);
    }

    fn set_page(&mut self, page: Page) {
        if self.page != page && !self.is_locked(page) {
            crate::sound::slide(page.index() < self.page.index());
            self.page = page;
            self.playing = false;
        }
    }

    /// Çıktı dosyası: seçilmemişse eserin yanına aynı adla; uzantı her zaman seçili biçimin.
    fn output_path(&self) -> Option<PathBuf> {
        let ext = self.settings.video_format().extension();
        self.output
            .as_ref()
            .map(|p| p.with_extension(ext))
            .or_else(|| self.song.as_ref().map(|s| s.path.with_extension(ext)))
    }

    /// "60 FPS • 1080p • 16:9 • MP4 · H.264"
    fn config_summary(&self) -> String {
        let s = &self.settings;
        let res = RESOLUTIONS.get(s.resolution).map_or("?", |r| r.0);
        let aspect = s.aspect.ratio();
        format!("{} FPS  •  {res}  •  {aspect}  •  {}", s.fps, s.video_format().label())
    }

    // -----------------------------------------------------------------------
    // Giriş, saat, ses, render
    // -----------------------------------------------------------------------

    fn handle_input(&mut self, ctx: &egui::Context) {
        // Sürükle-bırak.
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).filter(|p| !p.as_os_str().is_empty()).collect()
        });
        for path in dropped {
            self.open_any(&path);
        }
        // Video tam ekranı: Esc ya da F ile çıkılır, boşluk oynatır / durdurur.
        if self.video_full.is_some() {
            if ctx.input_mut(|i| {
                i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)
                    || i.consume_key(egui::Modifiers::NONE, egui::Key::F)
                    || i.consume_key(egui::Modifiers::NONE, egui::Key::F11)
            }) {
                self.exit_video_full(ctx);
                return;
            }
        } else if self.page == Page::Preview
            && self.song.is_some()
            && !ctx.egui_wants_keyboard_input()
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F))
        {
            self.enter_video_full(ctx);
        }
        // F11: uygulama tam ekranı; Esc: tam ekrandan çık.
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F11)) {
            let full = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!full));
        }
        if ctx.input(|i| i.viewport().fullscreen.unwrap_or(false))
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
        }
        // Ctrl+S: projeyi kaydet; Ctrl+1/2/3: sayfalar (metin yazılırken de çalışır).
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::S)) {
            self.save_project(false);
        }
        for (key, page) in [egui::Key::Num1, egui::Key::Num2, egui::Key::Num3, egui::Key::Num4, egui::Key::Num5]
            .into_iter()
            .zip(Page::ALL)
        {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, key)) {
                self.set_page(page);
            }
        }

        // Oynatma kısayolları yalnızca Görünüm sayfasında (bir metin alanı yazılırken devre dışı).
        if ctx.egui_wants_keyboard_input()
            || self.song.is_none()
            || (!self.page.has_stage() && self.video_full.is_none())
        {
            return;
        }
        let (start, end) = self.time_range();
        ctx.input(|i| {
            if i.key_pressed(egui::Key::Space) {
                self.playing = !self.playing;
            }
            let step = if i.modifiers.shift { 1.0 } else { 5.0 };
            if i.key_pressed(egui::Key::ArrowLeft) {
                self.time = (self.time - step).max(start);
            }
            if i.key_pressed(egui::Key::ArrowRight) {
                self.time = (self.time + step).min(end);
            }
            if i.key_pressed(egui::Key::Home) {
                self.time = start;
            }
        });
    }

    fn advance_clock(&mut self, ctx: &egui::Context) {
        let dt = ctx.input(|i| i.stable_dt).min(0.1);
        if self.playing && self.export.is_none() && self.page.has_stage() {
            let (_, end) = self.time_range();
            self.time += f64::from(dt);
            if self.time >= end {
                self.time = end;
                self.playing = false;
            }
            ctx.request_repaint();
        }
        self.sync_audio();
    }

    /// Önizleme sesini açar / kapatır ve önizleme saatine uydurur.
    fn sync_audio(&mut self) {
        let wanted = self.settings.audio.clone();
        if self.audio.as_ref().map(AudioPreview::path) != wanted.as_deref() {
            self.audio = None;
            if let Some(path) = wanted.filter(|p| self.audio_failed.as_ref() != Some(p)) {
                match AudioPreview::open(&path) {
                    Ok(a) => self.audio = Some(a),
                    Err(e) => {
                        // Ses çıkışı yoksa ya da dosya çözülemiyorsa önizleme sessiz devam eder.
                        self.status = Status::Error(e);
                        self.audio_failed = Some(path);
                    }
                }
            }
        }
        if let Some(a) = &mut self.audio {
            let playing = self.playing && self.export.is_none() && self.page.has_stage();
            a.sync(self.time, playing, self.settings.audio_offset, self.settings.audio_volume);
        }
    }

    fn poll_export(&mut self, ctx: &egui::Context) {
        let Some(job) = &mut self.export else { return };
        if let Some(p) = job.progress() {
            self.last_progress = p.frame as f32 / p.total.max(1) as f32;
        }
        if !job.is_paused() {
            self.run_t += ctx.input(|i| i.stable_dt).min(0.1);
        }
        match job.poll() {
            // Spiral akıcı dönsün.
            None => ctx.request_repaint(),
            Some(result) => {
                let output = file_name(&job.output);
                let done = matches!(result, Finished::Done(_));
                self.spin = (if done { widgets::SpinState::Done } else { widgets::SpinState::Idle }, Instant::now());
                self.status = match result {
                    Finished::Done(s) => {
                        crate::sound::chime();
                        self.last_video = Some(job.output.clone());
                        self.last_progress = 1.0;
                        Status::Done(format!(
                            "{} · {} · {} · {}",
                            tf("{} hazır", &[&output]),
                            tf("{} kare", &[&s.frames.to_string()]),
                            fmt_dur(s.elapsed),
                            s.encoder
                        ))
                    }
                    Finished::Cancelled => Status::Info(t("Render iptal edildi.")),
                    Finished::Failed(e) => Status::Error(tf("Video oluşturulamadı: {}", &[&e.to_string()])),
                };
                self.export = None;
            }
        }
    }

    fn start_export(&mut self) {
        let (Some(loaded), Some(output)) = (&self.song, self.output_path()) else { return };
        let settings = self.settings.video_settings(output, TAIL);
        self.playing = false;
        self.export = Some(ExportJob::start(loaded.song.timeline.clone(), self.settings.style(), settings));
        self.spin = (widgets::SpinState::Running, Instant::now());
        self.run_t = 0.0;
        self.last_progress = 0.0;
        self.last_video = None;
        self.status = Status::Info(t("Video oluşturuluyor…"));
    }
}

impl EqoLegatoApp {
    /// Kaydedilmemiş değişiklik var mı? (Eser açılıp hiç kaydedilmediyse de var sayılır.)
    fn is_dirty(&self) -> bool {
        self.song.as_ref().is_some_and(|s| {
            self.saved.as_ref().is_none_or(|(path, settings)| *path != s.path || *settings != self.settings)
        })
    }

    fn close_now(&mut self, ctx: &egui::Context) {
        self.close_approved = true;
        self.close_dialog = false;
        if let Some(job) = &self.export {
            job.cancel();
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    /// Pencerenin kapat düğmesi (Eqo Partitura'daki gibi): kaydedilmemiş proje ya da süren bir
    /// render yanlışlıkla kaybolmaz. Pencere açık tutulur ve kullanıcıya sorulur:
    /// İptal / Kaydetme / Kaydet. Kaydetmekten vazgeçilirse uygulama açık kalır.
    fn handle_close(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.viewport().close_requested())
            && !self.close_approved
            && (self.is_dirty() || self.export.is_some())
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.close_dialog = true;
        }
        if !self.close_dialog {
            return;
        }
        let rendering = self.export.is_some();
        let dirty = self.is_dirty();
        let name = self
            .song
            .as_ref()
            .and_then(|s| s.path.file_stem())
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let mut choice = None;
        // Partitura .d-modal: koyu örtü, 440 px kart (28/28/28/10), 20 px başlık, üst çizgili alt satır.
        let modal = egui::Modal::new(egui::Id::unique("kapatma-onayi"))
            .backdrop_color(egui::Color32::from_rgba_unmultiplied(5, 4, 8, 153))
            .frame(
                egui::Frame::new()
                    .fill(theme::PANEL)
                    .stroke(Stroke::new(1.0, theme::LINE_2))
                    .corner_radius(egui::CornerRadius { nw: 28, ne: 28, se: 28, sw: 10 })
                    .inner_margin(egui::Margin { left: 24, right: 24, top: 24, bottom: 16 }),
            )
            .show(ctx, |ui| {
                ui.set_width(440.0);
                let (title, message) = if rendering {
                    (
                        t("Render sürüyor"),
                        t("Video hâlâ oluşturuluyor. Kapatırsanız render iptal edilir ve yarım kalan dosya silinir."),
                    )
                } else {
                    (
                        t("Proje kaydedilmedi"),
                        tf(
                            "“{}” projesinde kaydedilmemiş değişiklikler var. Kapatmadan önce kaydetmek ister misiniz?",
                            &[&name],
                        ),
                    )
                };
                ui.label(RichText::new(title).family(theme::heavy()).size(20.0));
                ui.add_space(8.0);
                ui.label(RichText::new(message).color(theme::MUTED));
                ui.add_space(18.0);
                let line = ui.available_rect_before_wrap();
                ui.painter().hline(line.x_range(), line.top(), Stroke::new(1.0, theme::LINE));
                ui.add_space(14.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if rendering {
                        if ui.add(widgets::danger("Render'ı iptal et ve kapat")).clicked() {
                            choice = Some(if dirty { "render-then-ask" } else { "discard" });
                        }
                    } else {
                        if ui.add(widgets::primary("Kaydet").min_width(96.0)).clicked() {
                            choice = Some("save");
                        }
                        if ui.add(widgets::danger("Kaydetme")).clicked() {
                            choice = Some("discard");
                        }
                    }
                    if ui.add(widgets::secondary("İptal")).clicked() {
                        choice = Some("cancel");
                    }
                });
            });
        if modal.should_close() && choice.is_none() {
            choice = Some("cancel");
        }
        match choice {
            Some("cancel") => self.close_dialog = false,
            Some("discard") => self.close_now(ctx),
            Some("save") => {
                if self.save_project(false) {
                    self.close_now(ctx);
                }
            }
            Some("render-then-ask") => {
                // Önce render durur; ardından kaydedilmemiş proje için aynı soru gelir.
                if let Some(job) = &self.export {
                    job.cancel();
                }
            }
            _ => {}
        }
    }

    /// Açılış bitti: küçük, çerçevesiz 16:9 açılış penceresi uygulama penceresine dönüşür
    /// (çerçeve gelir, ekranı kaplar). Arayüz bir sonraki karede, büyümüş pencerede çizilir.
    fn open_main_window(&mut self, ctx: &egui::Context) {
        if self.window_opened {
            return;
        }
        self.window_opened = true;
        self.revealed_at = Some(Instant::now());
        for command in [
            egui::ViewportCommand::Decorations(true),
            egui::ViewportCommand::Resizable(true),
            egui::ViewportCommand::MinInnerSize(egui::vec2(960.0, 600.0)),
            egui::ViewportCommand::InnerSize(egui::vec2(1280.0, 760.0)),
            egui::ViewportCommand::Maximized(true),
            egui::ViewportCommand::Focus,
        ] {
            ctx.send_viewport_cmd(command);
        }
        ctx.request_repaint();
    }
}

impl eframe::App for EqoLegatoApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();

        // Açılış animasyonu: bitene (ya da geçilene) kadar yalnızca o çizilir.
        if let Some(intro) = &mut self.intro {
            let mut running = true;
            let mut elapsed = 0.0;
            egui::CentralPanel::no_frame().show(ui, |ui| {
                running = intro.show(ui);
                elapsed = intro.elapsed();
            });
            if let Some(tour) = &mut self.tour
                && !tour.intro_shot
                && elapsed > 2.2
            {
                tour.intro_shot = true;
                // Bu ekran görüntüsü tur adımlarını ilerletmez.
                self.shoot(&ctx, "0-acilis", None, false);
            }
            if !running {
                self.intro = None;
                self.open_main_window(&ctx);
            }
            return;
        }
        // Açılış yüklenemediyse de pencere uygulama boyutuna gelir.
        if !self.window_opened {
            self.open_main_window(&ctx);
            theme::paint_ground(&ctx.layer_painter(egui::LayerId::background()), ctx.content_rect());
            return;
        }

        self.handle_close(&ctx);
        let before = self.settings.clone();
        self.run_tour(&ctx);
        self.handle_input(&ctx);
        self.advance_clock(&ctx);
        self.poll_export(&ctx);

        theme::paint_ground(&ctx.layer_painter(egui::LayerId::background()), ctx.content_rect());
        if self.shown_page != Some(self.page) {
            self.shown_page = Some(self.page);
            widgets::page_entered(&ctx);
        }

        if self.video_full.is_some() {
            egui::CentralPanel::no_frame().show(ui, |ui| self.video_fullscreen(ui));
            if self.playing && self.settings != before {
                self.playing = false;
            }
            return;
        }

        egui::Panel::left("adimlar")
            .resizable(false)
            .exact_size(SIDEBAR_W)
            .frame(egui::Frame::new().inner_margin(egui::Margin { left: 12, right: 12, top: 18, bottom: 16 }))
            .show(ui, |ui| self.sidebar(ui));
        egui::CentralPanel::no_frame().show(ui, |ui| {
            egui::Frame::new().inner_margin(egui::Margin { left: 20, right: 20, top: 12, bottom: 20 }).show(ui, |ui| {
                self.page_bar(ui);
                ui.add_space(12.0);
                match self.page {
                    Page::Content => self.content_page(ui),
                    Page::Background | Page::Settings | Page::Preview => self.stage_page(ui),
                    Page::Render => self.render_page(ui),
                }
            });
        });

        // Oynatırken bir ayar değişirse önizleme durur: değişiklik sabit, net bir karede görülür.
        if self.playing && self.settings != before {
            self.playing = false;
            ctx.request_repaint();
        }

        // Ayar durulmasını beklerken de yeniden çizim iste.
        if self.pending.is_some() {
            ctx.request_repaint_after(REBUILD_DEBOUNCE);
        }

        // Açılıştan sonra uygulama penceresi 260 ms'de yumuşakça belirir (standart §7).
        if let Some(at) = self.revealed_at {
            let t = at.elapsed().as_secs_f32() / 0.26;
            if t >= 1.0 {
                self.revealed_at = None;
            } else {
                let a = 1.0 - (1.0 - (1.0 - t).powi(3));
                let veil = egui::Color32::from_rgba_unmultiplied(0x0B, 0x09, 0x0F, (a * 255.0) as u8);
                ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("belirme")))
                    .rect_filled(ctx.content_rect(), 0.0, veil);
                ctx.request_repaint();
            }
        }
    }

    /// Pencere zemini: açılış penceresiyle aynı koyu renk (ilk karede beyaz parlama olmaz).
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0x0B as f32 / 255.0, 0x09 as f32 / 255.0, 0x0F as f32 / 255.0, 1.0]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dropped_files_are_classified() {
        assert_eq!(kind_of(Path::new("a.LEGATO")), FileKind::Project);
        assert_eq!(kind_of(Path::new("kapak.JPG")), FileKind::Image);
        assert_eq!(kind_of(Path::new("ses.flac")), FileKind::Audio);
        assert_eq!(kind_of(Path::new("eser.mxl")), FileKind::Score);
        assert_eq!(kind_of(Path::new("uzantisiz")), FileKind::Score);
    }

    #[test]
    fn color_drags_restyle_in_place_but_title_edits_wait() {
        let a = Settings::default();
        let colors = Settings { left_hand: [1, 2, 3], note_glow: 0.3, bloom: 1.2, ..a.clone() };
        assert!(!overlay_changed(&a, &colors), "renk ve ışık ayarları önizlemeyi beklemeden güncellemeli");
        let title = Settings { title_align: TextAlign::Right, ..a.clone() };
        assert!(overlay_changed(&a, &title));
    }

    #[test]
    fn recent_projects_keep_the_newest_first_without_duplicates() {
        let mut list = Vec::new();
        for name in ["a.legato", "b.legato", "a.legato"] {
            push_recent(&mut list, Path::new(name));
        }
        assert_eq!(list, vec![PathBuf::from("a.legato"), PathBuf::from("b.legato")]);
        for i in 0..20 {
            push_recent(&mut list, Path::new(&format!("{i}.legato")));
        }
        assert_eq!(list.len(), RECENT_MAX);
    }

    #[test]
    fn template_and_key_label_changes_rebuild_the_overlay() {
        let a = Settings::default();
        let b = Settings { title_template: "sinema".into(), ..a.clone() };
        assert!(overlay_changed(&a, &b));
        let c = Settings { key_labels: !a.key_labels, ..a.clone() };
        assert!(overlay_changed(&a, &c));
    }

    #[test]
    fn pages_link_back_and_forth() {
        assert_eq!(Page::Content.prev(), None);
        assert_eq!(Page::Content.next(), Some(Page::Background));
        assert_eq!(Page::Render.prev(), Some(Page::Preview));
        assert_eq!(Page::ALL.len(), 5);
        assert_eq!(Page::Render.next(), None);
    }
}
