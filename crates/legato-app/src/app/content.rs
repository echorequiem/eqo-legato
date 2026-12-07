//! 1. İçerik sayfası: eser, kayıtlı projeler, müzik, video biçimi ve başlık kartı.

use super::*;

impl EqoLegatoApp {
    pub(super) fn content_page(&mut self, ui: &mut egui::Ui) {
        let avail = ui.available_rect_before_wrap();
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let w = ui.available_width();
            let row1 = 188.0;
            let row2 = (avail.height() - row1 - GAP).max(372.0);
            let (total, _) = ui.allocate_exact_size(egui::vec2(w, row1 + GAP + row2), egui::Sense::hover());
            let fr = (w - 2.0 * GAP) / 2.95;
            let c0 = (fr * 0.95).max(300.0);
            let c = ((w - 2.0 * GAP - c0) / 2.0).max(200.0);
            let (x0, y0) = (total.left(), total.top());
            let x1 = x0 + c0 + GAP;
            let x2 = x1 + c + GAP;
            let y1 = y0 + row1 + GAP;
            let rect = |x: f32, y: f32, w: f32, h: f32| egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(w, h));
            widgets::card_at(ui, rect(x0, y0, c0, row1), 0, |ui| self.score_card(ui));
            widgets::card_at(ui, rect(x1, y0, c, row1), 1, |ui| self.projects_card(ui));
            widgets::card_at(ui, rect(x2, y0, c, row1), 2, |ui| self.audio_card(ui));
            widgets::card_at(ui, rect(x0, y1, c0, row2), 3, |ui| self.format_card(ui));
            widgets::card_at(ui, rect(x1, y1, 2.0 * c + GAP, row2), 4, |ui| self.title_card(ui));
        });
    }

    pub(super) fn files_hovering(ui: &egui::Ui) -> bool {
        ui.ctx().input(|i| !i.raw.hovered_files.is_empty())
    }

    /// Seçilmiş dosya kutusu (Partitura .drop-loaded): panel-2, ince iç çizgi, kalın ad.
    pub(super) fn loaded_box(
        ui: &mut egui::Ui,
        rect: egui::Rect,
        icon: widgets::Icon,
        add: impl FnOnce(&mut egui::Ui),
        actions: impl FnOnce(&mut egui::Ui),
    ) {
        let p = ui.painter();
        p.rect(rect, 16.0, theme::PANEL_2, Stroke::new(1.0, theme::LINE), egui::StrokeKind::Inside);
        let badge = egui::Rect::from_min_size(rect.min + egui::vec2(14.0, 14.0), egui::vec2(34.0, 34.0));
        p.rect_filled(badge, 10.0, theme::ACCENT.gamma_multiply(0.16));
        widgets::draw_icon(p, badge.shrink(8.0), icon, theme::ACCENT_TEXT);
        let row_h = 30.0;
        let inner = egui::Rect::from_min_max(
            egui::pos2(badge.right() + 12.0, rect.top() + 12.0),
            egui::pos2(rect.right() - 14.0, rect.bottom() - 12.0 - row_h - 6.0),
        );
        ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            ui.set_clip_rect(inner.expand2(egui::vec2(0.0, 2.0)));
            add(ui);
        });
        let row = egui::Rect::from_min_max(
            egui::pos2(inner.left(), rect.bottom() - 12.0 - row_h),
            egui::pos2(rect.right() - 14.0, rect.bottom() - 12.0),
        );
        ui.scope_builder(
            egui::UiBuilder::new().max_rect(row).layout(egui::Layout::left_to_right(egui::Align::Center)),
            |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                actions(ui);
            },
        );
    }

    pub(super) fn score_card(&mut self, ui: &mut egui::Ui) {
        section(ui, 1, "ESER");
        let rect = ui.available_rect_before_wrap();
        let hot = Self::files_hovering(ui);
        let mut pick = false;
        let mut clear = false;
        match &self.song {
            None => {
                pick = widgets::drop_zone(
                    ui,
                    rect,
                    widgets::Icon::Upload,
                    "MIDI, MusicXML ya da .legato dosyasını buraya bırakın",
                    "Gözat",
                    hot,
                )
                .clicked();
            }
            Some(s) => {
                let name = file_name(&s.path);
                let summary = song_summary(&s.song);
                let names: Vec<String> =
                    [s.song.title.clone(), s.song.composer.clone()].into_iter().flatten().collect();
                Self::loaded_box(
                    ui,
                    rect,
                    widgets::Icon::Music,
                    |ui| {
                        ui.add(egui::Label::new(RichText::new(name).family(theme::bold()).size(13.5)).truncate());
                        let mut line = summary;
                        for n in &names {
                            line.push_str("  ·  ");
                            line.push_str(n);
                        }
                        ui.add(egui::Label::new(RichText::new(line).size(12.0).color(theme::MUTED)).truncate());
                    },
                    |ui| {
                        pick = ui.add(widgets::secondary("Değiştir").height(30.0)).clicked();
                        clear = ui.add(widgets::danger("Temizle").height(30.0)).clicked();
                    },
                );
            }
        }
        ui.allocate_rect(rect, egui::Sense::hover());
        if pick {
            self.pick_score();
        }
        if clear {
            self.song = None;
            self.project_path = None;
            self.saved = None;
            self.playing = false;
            self.drop_preview();
            self.status = Status::None;
        }
    }

    /// Kayıtlı projeler: son açılan / kaydedilen projeler (Partitura .project-list).
    pub(super) fn projects_card(&mut self, ui: &mut egui::Ui) {
        section(ui, 2, "PROJELER");
        let rect = ui.available_rect_before_wrap();
        let list_rect = egui::Rect::from_min_max(rect.min, egui::pos2(rect.right(), rect.bottom() - 40.0));
        let mut open = None;
        let mut forget = None;
        ui.scope_builder(egui::UiBuilder::new().max_rect(list_rect), |ui| {
            if self.recent.is_empty() {
                ui.add_space(6.0);
                ui.label(RichText::new(t("Henüz kayıtlı proje yok.")).size(12.5).color(theme::MUTED));
                hint(ui, "Kaydettiğiniz projeler burada listelenir.");
                return;
            }
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                for (i, path) in self.recent.iter().enumerate() {
                    let current = self.project_path.as_ref() == Some(path);
                    match project_row(ui, path, current) {
                        Some(RowAction::Open) => open = Some(path.clone()),
                        Some(RowAction::Forget) => forget = Some(i),
                        None => {}
                    }
                }
            });
        });
        let buttons = egui::Rect::from_min_max(egui::pos2(rect.left(), rect.bottom() - 32.0), rect.max);
        ui.scope_builder(
            egui::UiBuilder::new().max_rect(buttons).layout(egui::Layout::left_to_right(egui::Align::Center)),
            |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if ui.add(widgets::secondary("Proje aç…").small().icon(widgets::Icon::Folder)).clicked() {
                    self.pick_score();
                }
                if ui.add_enabled(self.song.is_some(), widgets::ghost("Farklı kaydet…").small()).clicked() {
                    self.save_project(true);
                }
            },
        );
        ui.allocate_rect(rect, egui::Sense::hover());
        if let Some(i) = forget {
            self.recent.remove(i);
            save_recent(&self.recent);
        }
        if let Some(path) = open {
            if path.exists() {
                self.open_project(&path);
            } else {
                self.status = Status::Error(tf("Dosya bulunamadı: {}", &[&file_name(&path)]));
            }
        }
    }

    pub(super) fn audio_card(&mut self, ui: &mut egui::Ui) {
        section(ui, 3, "MÜZİK");
        let rect = ui.available_rect_before_wrap();
        let hot = Self::files_hovering(ui);
        let mut pick = false;
        let mut remove = false;
        match &self.settings.audio {
            None => {
                pick = widgets::drop_zone(
                    ui,
                    rect,
                    widgets::Icon::Music,
                    "MP3, WAV, FLAC ya da OGG (isteğe bağlı)",
                    "Gözat",
                    hot,
                )
                .clicked();
            }
            Some(path) => {
                let name = file_name(path);
                Self::loaded_box(
                    ui,
                    rect,
                    widgets::Icon::Music,
                    |ui| {
                        ui.add(egui::Label::new(RichText::new(name).family(theme::bold()).size(13.5)).truncate());
                        ui.label(
                            RichText::new(t("Ses düzeyi ve zamanlama 02 Arka plan sayfasında."))
                                .size(12.0)
                                .color(theme::SOFT),
                        );
                    },
                    |ui| {
                        pick = ui.add(widgets::secondary("Değiştir").height(30.0)).clicked();
                        remove = ui.add(widgets::danger("Kaldır").height(30.0)).clicked();
                    },
                );
            }
        }
        ui.allocate_rect(rect, egui::Sense::hover());
        if remove {
            self.settings.audio = None;
        }
        if pick && let Some(p) = rfd::FileDialog::new().add_filter(t("Ses"), AUDIO_EXTENSIONS).pick_file() {
            self.settings.audio = Some(p);
            self.audio_failed = None;
        }
    }

    pub(super) fn format_card(&mut self, ui: &mut egui::Ui) {
        section(ui, 4, "VİDEO BİÇİMİ");
        // Kart içeriği alçak ekranda (768 px) da sığsın: satır arası biraz daha dar.
        ui.spacing_mut().item_spacing.y = 5.0;
        let s = &mut self.settings;
        widgets::d_label(ui, "Kare hızı (FPS)");
        let labels: Vec<String> = FRAME_RATES.iter().map(u32::to_string).collect();
        let options: Vec<(u32, &str)> = FRAME_RATES.iter().zip(&labels).map(|(f, l)| (*f, l.as_str())).collect();
        segmented(ui, &mut s.fps, &options, true);
        widgets::d_label(ui, "En-boy oranı");
        segmented(ui, &mut s.aspect, &Aspect::FULL.map(|a| (a, a.ratio())), true);
        ui.horizontal(|ui| {
            widgets::d_label(ui, "Yarım boy");
            ui.label(RichText::new(format!("({})", t("iki video alt alta = tam boy"))).size(11.0).color(theme::MUTED));
        })
        .response
        .on_hover_text(t("Genişlik aynı, yükseklik yarı: iki yarım boy video alt alta konunca tam boy olur."));
        segmented(ui, &mut s.aspect, &Aspect::HALF.map(|a| (a, a.ratio())), true);
        widgets::d_label(ui, "Çözünürlük");
        let options: Vec<(usize, &str)> = RESOLUTIONS.iter().enumerate().map(|(i, r)| (i, r.0)).collect();
        segmented(ui, &mut s.resolution, &options, true);
        let (w, h) = s.video_size();
        hint(
            ui,
            &tf(
                "{} piksel · {} kare/sn. Dosya biçimi Render sayfasında seçilir.",
                &[&format!("{w} × {h}"), &s.fps.to_string()],
            ),
        );
    }

    /// Başlık kartı: solda yazılar ve hizalama, sağda büyük tek şablon önizlemesi;
    /// iki yandaki oklarla şablonlar arasında gezilir.
    pub(super) fn title_card(&mut self, ui: &mut egui::Ui) {
        section(ui, 5, "BAŞLIK KARTI");
        let rect = ui.available_rect_before_wrap();
        let left_w = (rect.width() * 0.36).clamp(230.0, 320.0);
        let left = egui::Rect::from_min_size(rect.min, egui::vec2(left_w, rect.height()));
        let right = egui::Rect::from_min_max(egui::pos2(rect.left() + left_w + 22.0, rect.top()), rect.max);
        {
            let s = &mut self.settings;
            ui.scope_builder(egui::UiBuilder::new().max_rect(left), |ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                toggle_row(ui, "Videonun başında başlık göster", &mut s.show_title);
                ui.add_space(2.0);
                ui.add_enabled_ui(s.show_title, |ui| {
                    for (label, value, hint_text) in [
                        ("Eser adı", &mut s.title, "Eser adı"),
                        ("Opus", &mut s.opus, "ör. Op. 2"),
                        ("Alt satır", &mut s.subtitle, "Besteci / sanatçı"),
                    ] {
                        widgets::d_label(ui, label);
                        widgets::input(ui, value, hint_text);
                    }
                    widgets::d_label(ui, "Hizalama");
                    segmented(
                        ui,
                        &mut s.title_align,
                        &[(TextAlign::Left, "Solda"), (TextAlign::Center, "Ortada"), (TextAlign::Right, "Sağda")],
                        true,
                    );
                    if s.title_align != TextAlign::Center {
                        // Eski "sola hizala" ayarı yeni seçimle çakışmasın.
                        s.title_left = false;
                    }
                });
            });
        }

        // --- Sağ: büyük önizleme ve oklar.
        let enabled = self.settings.show_title;
        let (vw, vh) = self.settings.video_size();
        let aspect = (vw as f32 / vh.max(1) as f32).clamp(0.5, 2.2);
        let label_h = 18.0;
        let footer_h = 44.0;
        let arrow = 34.0;
        let avail_w = right.width() - 2.0 * (arrow + 12.0);
        let avail_h = right.height() - label_h - footer_h;
        let mut size = egui::vec2(avail_w, avail_w / aspect);
        if size.y > avail_h {
            size = egui::vec2(avail_h * aspect, avail_h);
        }
        let screen = egui::Rect::from_center_size(
            egui::pos2(right.center().x, right.top() + label_h + 4.0 + size.y * 0.5),
            size,
        )
        .round_to_pixels(ui.pixels_per_point());
        let ppp = ui.pixels_per_point();
        let screen_px = ((size.x * ppp).round() as u32, (size.y * ppp).round() as u32);
        self.ensure_thumb(ui.ctx(), screen_px);

        let all = TitleTemplate::ALL;
        let current = TitleTemplate::from_id(&self.settings.title_template).unwrap_or_default();
        let index = all.iter().position(|t| *t == current).unwrap_or(0);
        let mut go: Option<usize> = None;

        ui.scope_builder(egui::UiBuilder::new().max_rect(right), |ui| {
            ui.add_enabled_ui(enabled, |ui| {
                widgets::d_label(ui, "Şablon");
                let mut p = ui.painter().clone();
                if !enabled {
                    p.multiply_opacity(0.45);
                }
                // Koyu sahne zemini ve ince kenar.
                let radius = egui::CornerRadius::same(12);
                p.rect_filled(screen, radius, egui::Color32::from_rgb(0x08, 0x06, 0x0D));
                if let Some((_, tex)) = &self.thumbs {
                    // Doku önizleme ekranının piksel boyutunda üretildi: birebir, net çizilir.
                    let tex_size = tex.size_vec2() / ppp;
                    let scale = (screen.width() * 0.92 / tex_size.x).min(screen.height() * 0.9 / tex_size.y).min(1.0);
                    let size = tex_size * scale;
                    let margin = screen.width() * 0.07;
                    let x = match self.settings.title_align {
                        TextAlign::Center => screen.center().x - size.x * 0.5,
                        TextAlign::Left => screen.left() + margin.min((screen.width() - size.x) * 0.5),
                        TextAlign::Right => screen.right() - margin.min((screen.width() - size.x) * 0.5) - size.x,
                    };
                    let img = egui::Rect::from_min_size(egui::pos2(x, screen.center().y - size.y * 0.5), size)
                        .round_to_pixels(ppp);
                    p.with_clip_rect(screen).image(
                        tex.id(),
                        img,
                        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        egui::Color32::WHITE,
                    );
                }
                p.rect_stroke(screen, radius, Stroke::new(1.0, theme::LINE), egui::StrokeKind::Inside);

                // Oklar.
                let cy = screen.center().y;
                let prev =
                    egui::Rect::from_center_size(egui::pos2(right.left() + arrow * 0.5, cy), egui::vec2(arrow, arrow));
                let next =
                    egui::Rect::from_center_size(egui::pos2(right.right() - arrow * 0.5, cy), egui::vec2(arrow, arrow));
                if round_arrow(ui, prev, widgets::Icon::Back, "Önceki şablon").clicked() {
                    go = Some((index + all.len() - 1) % all.len());
                }
                if round_arrow(ui, next, widgets::Icon::Next, "Sonraki şablon").clicked() {
                    go = Some((index + 1) % all.len());
                }
                // Önizlemeye tıklamak da sonraki şablona geçer.
                let screen_resp = ui.interact(screen, ui.scope_id().with("sablon-ekran"), egui::Sense::click());
                crate::sound::press(&screen_resp, true);
                if screen_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    go = Some((index + 1) % all.len());
                }

                // Alt bilgi: şablon adı, sırası ve noktalar.
                let name_y = screen.bottom() + 16.0;
                p.text(
                    egui::pos2(screen.center().x, name_y),
                    egui::Align2::CENTER_CENTER,
                    t(current.label()),
                    egui::FontId::new(13.5, theme::bold()),
                    theme::TEXT,
                );
                let dot_y = name_y + 18.0;
                let step = 12.0;
                let x0 = screen.center().x - step * (all.len() as f32 - 1.0) * 0.5;
                for (i, _) in all.iter().enumerate() {
                    let c = egui::pos2(x0 + step * i as f32, dot_y);
                    if i == index {
                        p.rect_filled(egui::Rect::from_center_size(c, egui::vec2(14.0, 5.0)), 3, theme::ACCENT);
                    } else {
                        p.circle_filled(c, 2.5, theme::MUTED.gamma_multiply(0.6));
                    }
                    let hit = egui::Rect::from_center_size(c, egui::vec2(step, 14.0));
                    let dot = ui.interact(hit, ui.scope_id().with(("sablon-nokta", i)), egui::Sense::click());
                    crate::sound::press(&dot, true);
                    if dot.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        go = Some(i);
                    }
                }
            });
        });
        if let Some(i) = go
            && let Some(template) = all.get(i)
            && i != index
        {
            template.id().clone_into(&mut self.settings.title_template);
        }
        ui.allocate_rect(rect, egui::Sense::hover());
    }

    /// Seçili şablonun önizlemesini, önizleme ekranının gerçek piksel boyutunda üretir
    /// (yazılar, vurgu rengi, hiza ya da boyut değişince yeniden).
    pub(super) fn ensure_thumb(&mut self, ctx: &egui::Context, screen: (u32, u32)) {
        let s = &self.settings;
        let pick = |v: &str, fallback: &str| if v.trim().is_empty() { t(fallback) } else { v.to_owned() };
        // Boyut 16 piksellik adımlarla: pencere sürüklenirken her karede yeniden üretilmez.
        let snap = |v: u32| (v / 16).max(1) * 16;
        let key = ThumbKey {
            title: pick(&s.title, "Eser adı"),
            opus: if s.title.trim().is_empty() && s.opus.trim().is_empty() {
                "Op. 2".to_owned()
            } else {
                s.opus.clone()
            },
            subtitle: pick(&s.subtitle, "Besteci"),
            accent: s.right_hand,
            template: TitleTemplate::from_id(&s.title_template).unwrap_or_default(),
            align: match s.title_align {
                TextAlign::Left => TitleAlign::Left,
                TextAlign::Center => TitleAlign::Center,
                TextAlign::Right => TitleAlign::Right,
            },
            screen: (snap(screen.0), snap(screen.1)),
        };
        if self.thumbs.as_ref().is_some_and(|(k, _)| *k == key) {
            return;
        }
        let accent = legato_render::style::Rgb(key.accent[0], key.accent[1], key.accent[2]);
        let options = egui::TextureOptions {
            magnification: egui::TextureFilter::Linear,
            minification: egui::TextureFilter::Linear,
            wrap_mode: egui::TextureWrapMode::ClampToEdge,
            mipmap_mode: None,
        };
        let card = TitleCard {
            title: key.title.clone(),
            opus: key.opus.clone(),
            subtitle: key.subtitle.clone(),
            align: key.align,
            template: key.template,
        };
        let Ok(img) = legato_render::title_preview(&card, accent, (key.screen.0 as f32, key.screen.1 as f32)) else {
            return;
        };
        let size = [img.width() as usize, img.height() as usize];
        let color = egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw());
        let tex = ctx.load_texture("sablon-onizleme", color, options);
        self.thumbs = Some((key, tex));
    }
}
