//! 5. Render sayfası: özet, dosya biçimi, çıktı dosyası ve render ilerlemesi.

use super::*;

impl EqoLegatoApp {
    pub(super) fn render_page(&mut self, ui: &mut egui::Ui) {
        let full = ui.available_rect_before_wrap();
        let left_w = 340.0_f32.min(full.width() * 0.4);
        let summary_h = 278.0_f32.min(full.height() * 0.46);
        let summary = egui::Rect::from_min_size(full.min, egui::vec2(left_w, summary_h));
        let output = egui::Rect::from_min_max(
            egui::pos2(full.left(), summary.bottom() + GAP),
            egui::pos2(full.left() + left_w, full.bottom()),
        );
        let right = egui::Rect::from_min_max(egui::pos2(full.left() + left_w + GAP, full.top()), full.max);
        widgets::card_at(ui, summary, 0, |ui| self.summary_card(ui));
        let busy = self.export.is_some();
        widgets::card_at(ui, output, 1, |ui| {
            ui.add_enabled_ui(!busy, |ui| self.output_card(ui));
        });
        widgets::card_at(ui, right, 2, |ui| self.render_card(ui));
        ui.allocate_rect(full, egui::Sense::hover());
    }

    /// Özet listesi (Partitura .sum-list: soluk dt, kalın dd, aralarında ince çizgi).
    pub(super) fn summary_card(&mut self, ui: &mut egui::Ui) {
        section(ui, 1, "ÖZET");
        let s = &self.settings;
        let (w, h) = s.video_size();
        let seconds = self.song.as_ref().map_or(0.0, |l| l.song.timeline.duration()) + TAIL - self.time_range().0;
        let frames = (seconds * f64::from(s.fps)).ceil();
        let rows = [
            ("Eser", self.song.as_ref().map_or_else(|| t("eser açılmadı"), |l| file_name(&l.path))),
            ("Müzik", s.audio.as_deref().map_or_else(|| t("ses yok"), file_name)),
            ("Görüntü", format!("{w} × {h} · {} FPS", s.fps)),
            ("Süre", format!("{} · {}", fmt_time(seconds), tf("{} kare", &[&format!("{frames:.0}")]))),
            ("Tema", if s.theme.is_empty() { t("Özel") } else { s.theme.clone() }),
            ("Arka plan", s.background.as_deref().map_or_else(|| t("düz koyu zemin"), file_name)),
        ];
        // Satırlar: solda soluk ad, sağda kalın değer; aralarında ince çizgi (sabit 30 px).
        let area = ui.available_rect_before_wrap();
        let row_h = 30.0;
        let p = ui.painter();
        let n = rows.len();
        for (i, (label, value)) in rows.into_iter().enumerate() {
            let r = egui::Rect::from_min_size(
                area.min + egui::vec2(0.0, i as f32 * row_h),
                egui::vec2(area.width(), row_h),
            );
            if r.bottom() > area.bottom() + 1.0 {
                break;
            }
            let label = p.layout_no_wrap(t(label), egui::FontId::new(12.0, theme::bold()), theme::SOFT);
            let lw = label.size().x;
            p.galley(egui::pos2(r.left(), r.center().y - label.size().y * 0.5), label, theme::SOFT);
            let value_w = (r.width() - lw - 16.0).max(20.0);
            let mut job = egui::text::LayoutJob::single_section(
                value,
                egui::TextFormat {
                    font_id: egui::FontId::new(13.0, theme::bold()),
                    color: theme::TEXT,
                    ..Default::default()
                },
            );
            job.wrap = egui::text::TextWrapping::truncate_at_width(value_w);
            let value = p.layout_job(job);
            p.galley(egui::pos2(r.right() - value.size().x, r.center().y - value.size().y * 0.5), value, theme::TEXT);
            if i + 1 < n {
                p.hline(r.x_range(), r.bottom(), Stroke::new(1.0, theme::LINE));
            }
        }
        ui.allocate_rect(area, egui::Sense::hover());
    }

    pub(super) fn output_card(&mut self, ui: &mut egui::Ui) {
        section(ui, 2, "DOSYA BİÇİMİ VE ÇIKTI");
        let mut format = self.settings.video_format();
        let labels: Vec<(VideoFormat, String)> = VideoFormat::ALL.iter().map(|f| (*f, f.label())).collect();
        let (first, second) = labels.split_at(3);
        for group in [first, second] {
            let options: Vec<(VideoFormat, &str)> = group.iter().map(|(f, l)| (*f, l.as_str())).collect();
            if segmented(ui, &mut format, &options, true) {
                format.id().clone_into(&mut self.settings.format);
            }
        }
        hint(ui, format_note(format));
        ui.add_space(4.0);
        widgets::d_label(ui, "Çıktı dosyası");
        let path = self.output_path();
        let text = path.as_ref().map_or_else(String::new, |p| p.display().to_string());
        ui.add(egui::Label::new(RichText::new(text).size(12.5).color(theme::ACCENT_TEXT)).truncate());
        let change = ui.add(widgets::secondary("Değiştir…").small().icon(widgets::Icon::Folder)).clicked();
        if path.as_ref().is_some_and(|p| p.exists()) {
            hint(ui, "Bu adda bir dosya var; üzerine yazılacak.");
        }
        if change {
            let suggested = path.unwrap_or_else(|| PathBuf::from(format!("video.{}", format.extension())));
            let ext = format.extension();
            let picked = rfd::FileDialog::new()
                .add_filter(format.label(), &[ext])
                .set_directory(suggested.parent().unwrap_or(Path::new(".")))
                .set_file_name(file_name(&suggested))
                .save_file();
            if let Some(p) = picked {
                // Seçilen uzantı başka bir biçimse biçim de ona geçer.
                if let Some(f) = VideoFormat::from_extension(&p).filter(|f| f.extension() != ext) {
                    f.id().clone_into(&mut self.settings.format);
                }
                self.output = Some(p);
            }
        }
    }

    /// Render kartı: ortada halkalar, altında yüzde, kalan süre ve durum; ince ilerleme
    /// çubuğu ve sağ altta [Klasörde göster] [Duraklat] [İptal] [Render'ı başlat].
    pub(super) fn render_card(&mut self, ui: &mut egui::Ui) {
        let inner = ui.max_rect();
        let running = self.export.is_some();
        let progress = self.export.as_ref().and_then(ExportJob::progress);
        let fraction = progress.map_or(self.last_progress, |p| p.frame as f32 / p.total.max(1) as f32);
        let paused = self.export.as_ref().is_some_and(ExportJob::is_paused);

        let buttons_h = 40.0;
        let bar_y = inner.bottom() - buttons_h - 20.0;
        let bar =
            egui::Rect::from_min_max(egui::pos2(inner.left(), bar_y - 2.0), egui::pos2(inner.right(), bar_y + 2.0));
        let p = ui.painter();
        p.rect_filled(bar, theme::PILL, theme::CHIP_2);
        if fraction > 0.0 {
            let filled = egui::Rect::from_min_max(bar.min, egui::pos2(bar.left() + bar.width() * fraction, bar.max.y));
            p.rect_filled(filled, theme::PILL, theme::ACCENT);
        }

        // Halkalar + yüzde + kalan süre + durum, dikeyde ortada.
        let area = egui::Rect::from_min_max(inner.min, egui::pos2(inner.right(), bar_y - 16.0));
        let size = 240.0_f32.min(area.height() * 0.48).max(90.0);
        let block_h = size + 14.0 + 50.0 + 24.0 + 22.0;
        let top = area.center().y - block_h * 0.5;
        let spin_rect =
            egui::Rect::from_center_size(egui::pos2(area.center().x, top + size * 0.5), egui::vec2(size, size));
        let (state, since) = self.spin;
        let spin_t = since.elapsed().as_secs_f32();
        widgets::spinner(p, spin_rect, state, spin_t, self.run_t, fraction);
        if state != widgets::SpinState::Paused
            && (state != widgets::SpinState::Done || spin_t < widgets::SPIN_DONE + 1.5)
        {
            ui.ctx().request_repaint();
        }
        let mut y = spin_rect.bottom() + 14.0;
        let pct_color = if running { theme::TEXT } else { theme::SOFT };
        p.text(
            egui::pos2(area.center().x, y),
            egui::Align2::CENTER_TOP,
            format!("%{:.0}", fraction * 100.0),
            egui::FontId::new(44.0, theme::heavy()),
            pct_color,
        );
        y += 54.0;
        let eta = match progress {
            Some(_) if paused => t("Duraklatıldı"),
            Some(pr) => tf("Kalan süre ≈ {}", &[&fmt_dur(pr.eta())]),
            None => String::new(),
        };
        p.text(
            egui::pos2(area.center().x, y),
            egui::Align2::CENTER_TOP,
            eta,
            egui::FontId::new(13.0, theme::bold()),
            theme::SOFT,
        );
        y += 24.0;
        let (w, h) = self.settings.video_size();
        let detail = match (progress, &self.status) {
            (Some(pr), _) => tf(
                "Render ({}): kare {} / {} · {} kare/sn",
                &[
                    &format!("{w}×{h} @ {} FPS", self.settings.fps),
                    &pr.frame.to_string(),
                    &pr.total.to_string(),
                    &format!("{:.1}", pr.fps()),
                ],
            ),
            (None, Status::Done(d)) => d.clone(),
            (None, Status::Error(e)) => e.clone(),
            _ if running => t("Hazırlanıyor…"),
            _ => tf(
                "Hazır: {}",
                &[&format!("{w}×{h} · {} FPS · {}", self.settings.fps, self.settings.video_format().label())],
            ),
        };
        let detail_color = match &self.status {
            Status::Error(_) if !running => theme::DANGER,
            Status::Done(_) if !running => theme::ACCENT_TEXT,
            _ => theme::MUTED,
        };
        let galley = p.layout(
            detail,
            egui::FontId::new(13.0, egui::FontFamily::Proportional),
            detail_color,
            area.width() - 40.0,
        );
        p.galley(egui::pos2(area.center().x - galley.size().x * 0.5, y), galley, detail_color);

        // Sağ altta düğmeler.
        let buttons = egui::Rect::from_min_max(egui::pos2(inner.left(), inner.bottom() - buttons_h), inner.max);
        let mut start = false;
        let mut toggle_pause = false;
        let mut cancel = false;
        ui.scope_builder(
            egui::UiBuilder::new().max_rect(buttons).layout(egui::Layout::right_to_left(egui::Align::Center)),
            |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let can_start = self.song.is_some() && !running;
                start = ui
                    .add_enabled(
                        can_start,
                        widgets::positive_solid("Render'ı başlat").icon(widgets::Icon::Play).min_width(170.0),
                    )
                    .clicked();
                if let Some(job) = &self.export {
                    cancel = ui.add_enabled(!job.is_cancelling(), widgets::danger("İptal")).clicked();
                    let (label, icon) =
                        if paused { ("Sürdür", widgets::Icon::Play) } else { ("Duraklat", widgets::Icon::Pause) };
                    toggle_pause = ui.add_enabled(!job.is_cancelling(), widgets::secondary(label).icon(icon)).clicked();
                } else if let Some(video) = &self.last_video
                    && ui.add(widgets::ghost("Klasörde göster").icon(widgets::Icon::Folder)).clicked()
                {
                    reveal(video);
                }
                if self.song.is_none() {
                    ui.label(
                        RichText::new(t("Önce 01 İçerik sayfasında bir eser açın.")).size(12.5).color(theme::MUTED),
                    );
                }
            },
        );
        if start {
            self.start_export();
        }
        if toggle_pause && let Some(job) = &self.export {
            let now = !job.is_paused();
            job.set_paused(now);
            self.spin = (if now { widgets::SpinState::Paused } else { widgets::SpinState::Running }, Instant::now());
        }
        if cancel && let Some(job) = &self.export {
            job.set_paused(false);
            job.cancel();
        }
    }
}
