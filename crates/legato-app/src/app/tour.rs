//! Geliştirme: ekran görüntüsü turu (`EQO_LEGATO_EKRAN=<klasör>`).

use super::*;

/// Geliştirme yardımcısı: `EQO_LEGATO_EKRAN=<klasör>` ile başlatılan uygulama
/// açılış animasyonunun ve sayfaların ekran görüntüsünü PNG olarak kaydedip kapanır.
/// Görsel denetim için masaüstüne fare / klavye girdisi göndermek gerekmez.
#[derive(Debug)]
pub(super) struct Tour {
    pub(super) dir: PathBuf,
    pub(super) step: usize,
    pub(super) frames: u32,
    pub(super) requested: bool,
    pub(super) intro_shot: bool,
    /// Ekran görüntüsü kaydedildi (çizim iş parçacığından işaretlenir).
    pub(super) saved: Arc<AtomicBool>,
}

/// Tur adımları: (sayfa, oynatılsın mı, beklenecek kare, dosya adı).
pub(super) const TOUR: [(Page, bool, u32, &str); 14] = [
    (Page::Content, false, 90, "1-icerik"),
    (Page::Content, false, 60, "1-sablon-konser-2x1"),
    (Page::Content, false, 40, "1-dikey-yarim"),
    (Page::Background, false, 90, "2-arka-plan"),
    (Page::Background, false, 40, "2-muzik"),
    (Page::Settings, false, 90, "3-ayarlar"),
    (Page::Settings, false, 40, "3-parcaciklar"),
    (Page::Settings, true, 100, "3-kabarcik-yaprak"),
    (Page::Settings, false, 60, "3-dikey-klavye"),
    (Page::Settings, true, 240, "3-ayar-degisince"),
    (Page::Preview, false, 90, "4-onizleme-durdu"),
    (Page::Preview, true, 200, "4-onizleme"),
    (Page::Preview, true, 120, "4-tam-ekran"),
    (Page::Render, false, 90, "5-render"),
];

impl EqoLegatoApp {
    /// `advance`: kaydedilince tur bir sonraki adıma geçer.
    pub(super) fn shoot(&mut self, ctx: &egui::Context, name: &str, note: Option<String>, advance: bool) {
        let Some(tour) = &mut self.tour else { return };
        if let Some(note) = note
            && let Err(e) = std::fs::write(tour.dir.join(format!("{name}.txt")), note)
        {
            eprintln!("{e}");
        }
        let path = tour.dir.join(format!("{name}.png"));
        let saved = Arc::clone(&tour.saved);
        let repaint = ctx.clone();
        let callback = egui::ScreenshotCallback::new(move |image| {
            let bytes: Vec<u8> = image.pixels.iter().flat_map(|c| c.to_array()).collect();
            if let Some(img) = image::RgbaImage::from_raw(image.size[0] as u32, image.size[1] as u32, bytes)
                && let Err(e) = img.save(&path)
            {
                eprintln!("{}: {e}", path.display());
            }
            if advance {
                saved.store(true, Ordering::Release);
            }
            repaint.request_repaint();
        });
        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(callback));
    }

    /// Ekran görüntüsü turunu bir kare ilerletir.
    pub(super) fn run_tour(&mut self, ctx: &egui::Context) {
        let Some(tour) = &mut self.tour else { return };
        if tour.requested && tour.saved.swap(false, Ordering::AcqRel) {
            tour.step += 1;
            tour.frames = 0;
            tour.requested = false;
        }
        let Some(&(page, play, wait, name)) = TOUR.get(tour.step) else {
            // Tur bitti: kapatma uyarısı (kaydedilmemiş proje) turu bekletmesin.
            self.close_approved = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        };
        let first_frame = tour.frames == 0;
        tour.frames += 1;
        let frames = tour.frames;
        let shoot_now = frames >= wait && !tour.requested;
        if shoot_now {
            tour.requested = true;
        }
        if first_frame {
            self.set_page(page);
            match name {
                "2-muzik" => self.stage_tab = StageTab::Music,
                "3-parcaciklar" => {
                    self.look_tab = LookTab::Particles;
                    "toz,kivilcim".clone_into(&mut self.settings.spark_effect);
                }
                "1-sablon-konser-2x1" => {
                    "konser".clone_into(&mut self.settings.title_template);
                    self.settings.aspect = Aspect::Wide;
                }
                "1-dikey-yarim" => self.settings.aspect = Aspect::PortraitHalf,
                "3-ayarlar" => self.settings.aspect = Aspect::Landscape,
                "3-kabarcik-yaprak" => "kabarcik,yaprak".clone_into(&mut self.settings.spark_effect),
                "3-dikey-klavye" => {
                    self.settings.aspect = Aspect::Portrait;
                    self.look_tab = LookTab::View;
                }
                "3-ayar-degisince" => {
                    self.look_tab = LookTab::Notes;
                    self.settings.aspect = Aspect::Landscape;
                    "toz,kivilcim".clone_into(&mut self.settings.spark_effect);
                }
                _ => {}
            }
            if name == "4-onizleme-durdu" {
                let target = self.tour.as_ref().map(|t| t.dir.join("kare.png"));
                if let Some(target) = target {
                    self.write_snapshot(&target);
                }
            }
            if name == "4-tam-ekran" {
                self.enter_video_full(ctx);
            } else {
                self.exit_video_full(ctx);
            }
            if play {
                // Eserin hareketli bir yerinden oynat; biraz sonra bir ayar değişir.
                self.time = 20.0;
                self.playing = true;
            }
        }
        if name == "3-ayar-degisince" && frames == 150 {
            // Kullanıcı panelden bir ayarı değiştiriyormuş gibi: önizleme kendiliğinden durmalı.
            self.settings.note_glow += 0.3;
        }
        if shoot_now {
            let note = (name == "3-ayar-degisince").then(|| {
                let state = if self.playing { "oynuyor (HATA)" } else { "durdu" };
                format!("ayar değişince önizleme: {state}\n")
            });
            self.shoot(ctx, name, note, true);
        }
        ctx.request_repaint();
    }
}
