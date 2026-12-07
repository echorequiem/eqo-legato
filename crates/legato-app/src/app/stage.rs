//! 2–4. Sahneli sayfalar (Arka plan, Ayarlar, Önizleme): canlı önizleme, ayar kartları,
//! oynatma çubuğu, videoyu tam ekran oynatma ve kare kaydetme.

use super::*;

impl EqoLegatoApp {
    pub(super) fn stage_page(&mut self, ui: &mut egui::Ui) {
        let full = ui.available_rect_before_wrap();
        match self.page {
            Page::Background => {
                // Partitura "studio" ızgarası: [1fr | 360 px].
                let side_w = 360.0;
                let stage = egui::Rect::from_min_max(full.min, egui::pos2(full.right() - side_w - GAP, full.bottom()));
                let side = egui::Rect::from_min_max(egui::pos2(full.right() - side_w, full.top()), full.max);
                widgets::card_at_with(ui, stage, 0, egui::Margin::same(10), |ui| {
                    let r = ui.max_rect();
                    self.stage(ui, r, Some("Arka plan sahne önizlemesi"));
                });
                widgets::card_at(ui, side, 1, |ui| self.background_side(ui));
            }
            Page::Settings => {
                let player_h = 56.0;
                // Yeterince yüksek pencerede Partitura düzeni (sahne üstte, ayarlar altta);
                // alçak pencerede (ör. 1366×768) ayarlar sahnenin yanında, sahne büyük kalır.
                let stacked = full.height() >= 760.0;
                let (stage_area, settings) = if stacked {
                    let settings_h = (full.height() * 0.34).clamp(220.0, 300.0);
                    let settings =
                        egui::Rect::from_min_max(egui::pos2(full.left(), full.bottom() - settings_h), full.max);
                    (egui::Rect::from_min_max(full.min, egui::pos2(full.right(), settings.top() - 12.0)), settings)
                } else {
                    let side_w = 360.0;
                    let settings = egui::Rect::from_min_max(egui::pos2(full.right() - side_w, full.top()), full.max);
                    (egui::Rect::from_min_max(full.min, egui::pos2(settings.left() - GAP, full.bottom())), settings)
                };
                let stage = egui::Rect::from_min_max(
                    stage_area.min,
                    egui::pos2(stage_area.right(), stage_area.bottom() - player_h - 12.0),
                );
                let player =
                    egui::Rect::from_min_max(egui::pos2(stage_area.left(), stage.bottom() + 12.0), stage_area.max);
                widgets::card_at_with(ui, stage, 0, egui::Margin::same(10), |ui| {
                    let r = ui.max_rect();
                    self.stage(ui, r, None);
                });
                let (alpha, dy) = widgets::rise(ui.ctx(), 1);
                ui.scope_builder(egui::UiBuilder::new().max_rect(player.translate(egui::vec2(0.0, dy))), |ui| {
                    ui.multiply_opacity(alpha);
                    self.player_bar(ui);
                });
                let cols = if stacked { 4 } else { 1 };
                let margin = if stacked {
                    egui::Margin { left: 22, right: 22, top: 14, bottom: 14 }
                } else {
                    egui::Margin { left: 20, right: 14, top: 18, bottom: 14 }
                };
                widgets::card_at_with(ui, settings, 2, margin, |ui| self.look_settings(ui, cols));
            }
            _ => {
                widgets::card_at_with(ui, full, 0, egui::Margin { left: 12, right: 12, top: 12, bottom: 14 }, |ui| {
                    self.final_preview(ui)
                });
            }
        }
        ui.allocate_rect(full, egui::Sense::hover());
    }

    /// 02 Arka plan: sekmeli yan kart (Arka plan / Müzik).
    pub(super) fn background_side(&mut self, ui: &mut egui::Ui) {
        widgets::tabs(ui, &mut self.stage_tab, &[(StageTab::Background, "Arka plan"), (StageTab::Music, "Müzik")]);
        ui.add_space(6.0);
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            ui.set_width(ui.available_width() - 6.0);
            match self.stage_tab {
                StageTab::Background => self.background_pane(ui),
                StageTab::Music => self.music_pane(ui),
            }
        });
    }

    pub(super) fn background_pane(&mut self, ui: &mut egui::Ui) {
        let s = &mut self.settings;
        widgets::d_label(ui, "Arka plan görseli");
        let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 104.0), egui::Sense::hover());
        let mut pick = false;
        let mut remove = false;
        match &s.background {
            None => {
                pick = widgets::drop_zone(
                    ui,
                    rect,
                    widgets::Icon::Image,
                    "PNG, JPG ya da WebP",
                    "Gözat",
                    Self::files_hovering(ui),
                )
                .clicked();
            }
            Some(p) => {
                let name = file_name(p);
                Self::loaded_box(
                    ui,
                    rect,
                    widgets::Icon::Image,
                    |ui| {
                        ui.add(egui::Label::new(RichText::new(name).family(theme::bold()).size(13.0)).truncate());
                    },
                    |ui| {
                        pick = ui.add(widgets::secondary("Değiştir").height(30.0)).clicked();
                        remove = ui.add(widgets::danger("Kaldır").height(30.0)).clicked();
                    },
                );
            }
        }
        if remove {
            s.background = None;
        }
        if pick && let Some(p) = rfd::FileDialog::new().add_filter(t("Görsel"), IMAGE_EXTENSIONS).pick_file() {
            s.background = Some(p);
        }
        ui.add_enabled_ui(s.background.is_some(), |ui| {
            slider(ui, "Parlaklık", &mut s.bg_brightness, 0.0..=1.0, pct);
            slider(ui, "Bulanıklık", &mut s.bg_blur, 0.0..=40.0, |v| format!("{v:.0} px"));
            slider(ui, "Yakınlaşma", &mut s.bg_zoom, 0.0..=0.3, pct);
            slider(ui, "Kenar karartma", &mut s.bg_vignette, 0.0..=1.0, pct);
        });
        ui.add_space(4.0);
        widgets::d_label(ui, "Zemin rengi");
        ui.horizontal(|ui| {
            ui.label(RichText::new(t("Görselin altında ya da görsel yokken")).size(12.5).color(theme::MUTED));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.color_edit_button_srgb(&mut s.background_color);
                let d = legato_render::Style::default().background;
                if s.background_color != [d.0, d.1, d.2] && ui.add(widgets::ghost("Sıfırla").small()).clicked() {
                    s.background_color = [d.0, d.1, d.2];
                }
            });
        });
    }

    pub(super) fn music_pane(&mut self, ui: &mut egui::Ui) {
        let (start, end) = self.time_range();
        let enabled = self.song.is_some() && self.export.is_none();
        let label = if self.playing { "Durdur" } else { "Sesli önizle" };
        let icon = if self.playing { widgets::Icon::Pause } else { widgets::Icon::Play };
        let w = ui.available_width();
        if ui.add_enabled(enabled, widgets::primary(label).icon(icon).min_width(w)).clicked() {
            if !self.playing && self.time >= end {
                self.time = start;
            }
            self.playing = !self.playing;
        }
        ui.horizontal(|ui| {
            let time =
                |v: f64| RichText::new(fmt_time(v.max(0.0))).family(theme::bold()).size(12.0).color(theme::MUTED);
            ui.add_sized([46.0, 22.0], egui::Label::new(time(self.time)));
            let bar_w = (ui.available_width() - 52.0).max(40.0);
            timeline(ui, &mut self.time, start, end, bar_w, enabled);
            ui.add_sized([46.0, 22.0], egui::Label::new(time(end - TAIL)));
        });
        ui.add_space(4.0);
        let s = &mut self.settings;
        if s.audio.is_none() {
            hint(ui, "Müzik 01 İçerik sayfasında seçilir.");
        }
        ui.add_enabled_ui(s.audio.is_some(), |ui| {
            slider(ui, "Ses düzeyi", &mut s.audio_volume, 0.0..=2.0, pct);
            ui.horizontal(|ui| {
                ui.label(t("Kaydırma"));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add(
                        egui::DragValue::new(&mut s.audio_offset)
                            .speed(0.005)
                            .range(-600.0..=600.0)
                            .suffix(format!(" {}", t("sn"))),
                    )
                    .on_hover_text(t(
                        "Sesin başlangıcının eserdeki yeri. Ses dosyasında ilk notadan önce giriş varsa negatif girin. Sürükleyin ya da çift tıklayıp yazın.",
                    ));
                });
            });
            toggle_row(ui, "Videoyu ses bitene kadar uzat", &mut s.extend_to_audio);
            hint(ui, "Oynatıp sesi notalarla karşılaştırarak kaydırmayı ayarlayın.");
        });
    }

    /// 03 Ayarlar: sekmeli ayar kartı. `cols`: 4 → Partitura'daki gibi dört sütunlu satırlar
    /// (sahnenin altında), 1 → alt alta (alçak pencerede sahnenin yanında).
    pub(super) fn look_settings(&mut self, ui: &mut egui::Ui, cols: usize) {
        let tab_w = if cols > 1 { ui.available_width().min(560.0) } else { ui.available_width() };
        ui.allocate_ui_with_layout(egui::vec2(tab_w, 36.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            widgets::tabs(
                ui,
                &mut self.look_tab,
                &[
                    (LookTab::View, "Görünüm"),
                    (LookTab::Notes, "Notalar"),
                    (LookTab::Light, "Işık"),
                    (LookTab::Particles, "Parçacıklar"),
                ],
            );
        });
        ui.add_space(4.0);
        let themed = self.settings.clone();
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.set_width(ui.available_width() - 8.0);
            ui.spacing_mut().item_spacing = egui::vec2(28.0, 8.0);
            let s = &mut self.settings;
            match self.look_tab {
                LookTab::View => {
                    grid(ui, cols, 4, |ui, i| match i {
                        0 => {
                            widgets::d_label(ui, "Görünüm");
                            segmented(ui, &mut s.view_3d, &[(false, "2B · düz"), (true, "3B · derinlikli")], true);
                        }
                        1 => {
                            ui.add_enabled_ui(s.view_3d, |ui| {
                                slider(ui, "Derinlik", &mut s.depth_3d, 0.4..=3.0, pct);
                            });
                        }
                        2 => {
                            widgets::d_label(ui, "Tema");
                            let current = if s.theme.is_empty() { t("Özel") } else { s.theme.clone() };
                            let width = ui.available_width();
                            egui::ComboBox::from_id_salt("tema").selected_text(current).width(width).show_ui(
                                ui,
                                |ui| {
                                    for th in Theme::ALL {
                                        if ui.selectable_label(s.theme == th.label(), th.label()).clicked() {
                                            s.apply_theme(th);
                                        }
                                    }
                                },
                            );
                        }
                        _ => {
                            widgets::d_label(ui, "Klavye");
                            let mut range = s.key_range();
                            if segmented(ui, &mut range, &KeyRange::ALL.map(|k| (k, key_range_label(k))), true) {
                                range.id().clone_into(&mut s.key_range);
                            }
                            let (w, h) = s.video_size();
                            let shown = if range.fits_played(w, h) {
                                "Bu videoda yalnızca çalınan tuş aralığı görünür."
                            } else {
                                "Bu videoda 88 tuşun hepsi görünür."
                            };
                            hint(ui, &format!("{} {}", t(key_range_note(range)), t(shown)));
                            toggle_row(ui, "Tuş adları (C1–C8)", &mut s.key_labels);
                        }
                    });
                    hint(ui, "3B görünümde nota yolu uzağa doğru eğilir; klavye de aynı perspektifle çizilir.");
                }
                LookTab::Notes => {
                    grid(ui, cols, 6, |ui, i| match i {
                        0 => {
                            widgets::d_label(ui, "Renkler");
                            ui.horizontal(|ui| {
                                ui.color_edit_button_srgb(&mut s.right_hand).on_hover_text(t("Sağ el"));
                                ui.label(RichText::new(t("sağ")).size(12.0).color(theme::SOFT));
                                ui.add_space(8.0);
                                ui.color_edit_button_srgb(&mut s.left_hand).on_hover_text(t("Sol el"));
                                ui.label(RichText::new(t("sol")).size(12.0).color(theme::SOFT));
                            });
                        }
                        1 => {
                            slider(ui, "Düşüş süresi", &mut s.speed, 1.0..=8.0, |v| format!("{v:.1} {}", t("sn")));
                        }
                        2 => {
                            slider(ui, "İç parlaklık", &mut s.note_core, 0.0..=1.0, pct);
                        }
                        3 => {
                            slider(ui, "Hale", &mut s.note_glow, 0.0..=2.0, pct);
                        }
                        4 => {
                            slider(ui, "Genişlik", &mut s.note_width, 0.3..=1.0, pct);
                        }
                        _ => {
                            slider(ui, "Yuvarlaklık", &mut s.note_roundness, 0.0..=0.5, |v| pct(v * 2.0));
                        }
                    });
                }
                LookTab::Light => {
                    grid(ui, cols, 3, |ui, i| match i {
                        0 => {
                            widgets::d_label(ui, "Çizgi rengi");
                            ui.color_edit_button_srgb(&mut s.line_color)
                                .on_hover_text(t("Klavyenin üstündeki parlak çizgi ve yansıması"));
                        }
                        1 => {
                            slider(ui, "Buğu", &mut s.haze, 0.0..=2.0, pct);
                        }
                        _ => {
                            slider(ui, "Işıma", &mut s.bloom, 0.0..=2.0, pct);
                        }
                    });
                    hint(
                        ui,
                        "Buğu: klavyenin üstünden yükselen duman; ışıma: parlak notaların çevresindeki yumuşak ışık.",
                    );
                }
                LookTab::Particles => {
                    toggle_row(ui, "Vuruşlarda parçacık efekti", &mut s.sparks);
                    ui.add_enabled_ui(s.sparks, |ui| {
                        // Efektler birlikte seçilebilir: her kapsül ayrı açılıp kapanır.
                        let mut effects = Effects::parse(&s.spark_effect).unwrap_or_default();
                        let options: Vec<(ParticleEffect, &str)> =
                            ParticleEffect::ALL.iter().map(|e| (*e, e.label())).collect();
                        if let Some(e) = widgets::multi_tabs(ui, &options, |e| effects.contains(e))
                            && effects.toggle(e)
                        {
                            s.spark_effect = effects.ids();
                        }
                        hint(ui, &effect_note(effects));
                        grid(ui, cols, 8, |ui, i| match i {
                            0 => {
                                slider(ui, "Yoğunluk", &mut s.spark_amount, 0.0..=3.0, pct);
                            }
                            1 => {
                                slider(ui, "Zerre boyutu", &mut s.spark_size, 0.3..=3.0, pct);
                            }
                            2 => {
                                slider(ui, "Girdap", &mut s.spark_turbulence, 0.0..=3.0, pct);
                            }
                            3 => {
                                slider(ui, "Işık izleri", &mut s.spark_streaks, 0.0..=3.0, pct);
                            }
                            4 => {
                                toggle_row(ui, "Vuruş halkası", &mut s.spark_ring);
                            }
                            5 => optional_color(ui, "Toz rengi", &mut s.spark_color, s.right_hand, "nota rengi"),
                            6 => optional_color(ui, "İkinci renk", &mut s.spark_accent, s.line_color, "çizgi rengi"),
                            _ => {}
                        });
                    });
                }
            }
        });
        // Tema seçildikten sonra görünüm elle değiştirildiyse tema adı "Özel" olur.
        if !themed.same_theme_look(&self.settings) && themed.theme == self.settings.theme {
            self.settings.theme.clear();
        }
    }

    /// Cam oynatma çubuğu (Partitura .player-bar): kapsül; Oynat, Başa, süre ve zaman ekseni.
    pub(super) fn player_bar(&mut self, ui: &mut egui::Ui) {
        let (start, end) = self.time_range();
        let rect = ui.max_rect();
        ui.painter().rect(
            rect,
            theme::PILL,
            theme::PANEL.gamma_multiply(0.92),
            Stroke::new(1.0, theme::LINE_2),
            egui::StrokeKind::Inside,
        );
        let inner = rect - egui::Margin::symmetric(14, 10);
        ui.scope_builder(
            egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::left_to_right(egui::Align::Center)),
            |ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                let enabled = self.song.is_some() && self.export.is_none();
                let (label, icon) =
                    if self.playing { ("Durdur", widgets::Icon::Pause) } else { ("Oynat", widgets::Icon::Play) };
                if ui
                    .add_enabled(enabled, widgets::primary(label).icon(icon).height(inner.height()).min_width(112.0))
                    .clicked()
                {
                    if !self.playing && self.time >= end {
                        self.time = start;
                    }
                    self.playing = !self.playing;
                }
                if ui
                    .add_enabled(enabled, widgets::secondary("").icon(widgets::Icon::Restart).height(inner.height()))
                    .on_hover_text(t("Başa"))
                    .clicked()
                {
                    self.time = start;
                }
                let time =
                    |v: f64| RichText::new(fmt_time(v.max(0.0))).family(theme::bold()).size(13.0).color(theme::MUTED);
                ui.add_sized([52.0, 24.0], egui::Label::new(time(self.time)));
                let bar_w = (ui.available_width() - 62.0).max(60.0);
                timeline(ui, &mut self.time, start, end, bar_w, enabled);
                ui.add_sized([52.0, 24.0], egui::Label::new(time(end - TAIL)));
            },
        );
    }

    /// 04 Önizleme: tek kart; duraklatılmışken sahnenin üstünde "Önizlemeyi oynat",
    /// altta oynatma satırı ve bölümler şeridi (başlık / giriş / notalar).
    pub(super) fn final_preview(&mut self, ui: &mut egui::Ui) {
        let rect = ui.max_rect();
        let controls_h = 36.0;
        let sections_h = 18.0;
        let stage = egui::Rect::from_min_max(
            rect.min,
            egui::pos2(rect.right(), rect.bottom() - controls_h - sections_h - 20.0),
        );
        self.stage(ui, stage, None);
        let (start, end) = self.time_range();
        let enabled = self.song.is_some() && self.export.is_none();

        // Duraklatılmışken: koyu örtü + "Önizlemeyi oynat" + ipucu.
        let veil = ui.ctx().animate_bool_with_time(egui::Id::unique("onizleme-ortu"), !self.playing && enabled, 0.45);
        if veil > 0.01 {
            let p = ui.painter();
            p.rect_filled(
                stage,
                egui::CornerRadius { nw: 14, ne: 14, se: 14, sw: 10 },
                egui::Color32::from_rgba_unmultiplied(8, 7, 12, (0.6 * 255.0 * veil) as u8),
            );
            let center = stage.center();
            let button_rect = egui::Rect::from_center_size(center - egui::vec2(0.0, 14.0), egui::vec2(220.0, 44.0));
            let mut clicked = false;
            ui.scope_builder(
                egui::UiBuilder::new()
                    .max_rect(button_rect)
                    .layout(egui::Layout::centered_and_justified(egui::Direction::LeftToRight)),
                |ui| {
                    ui.multiply_opacity(veil);
                    clicked =
                        ui.add(widgets::primary("Önizlemeyi oynat").icon(widgets::Icon::Play).height(44.0)).clicked();
                },
            );
            ui.painter().text(
                center + egui::vec2(0.0, 30.0),
                egui::Align2::CENTER_CENTER,
                t("Video, render edilecek hâliyle baştan sona oynatılır. Boşluk: oynat / durdur"),
                egui::FontId::new(12.5, egui::FontFamily::Proportional),
                theme::MUTED.gamma_multiply(veil),
            );
            if clicked {
                if self.time >= end - 0.01 {
                    self.time = start;
                }
                self.playing = true;
            }
        }

        // Oynatma satırı.
        let controls = egui::Rect::from_min_size(
            egui::pos2(rect.left() + 4.0, stage.bottom() + 12.0),
            egui::vec2(rect.width() - 8.0, controls_h),
        );
        ui.scope_builder(
            egui::UiBuilder::new().max_rect(controls).layout(egui::Layout::left_to_right(egui::Align::Center)),
            |ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                let icon = if self.playing { widgets::Icon::Pause } else { widgets::Icon::Play };
                if ui.add_enabled(enabled, widgets::primary("").icon(icon).height(controls_h)).clicked() {
                    if !self.playing && self.time >= end {
                        self.time = start;
                    }
                    self.playing = !self.playing;
                }
                ui.label(
                    RichText::new(format!("{} / {}", fmt_time(self.time.max(0.0)), fmt_time(end - TAIL)))
                        .family(theme::bold())
                        .size(13.0)
                        .color(theme::MUTED),
                );
                // Simge düğmeleri sağdan yerleşir, zaman ekseni kalan yeri alır: hiçbir şey taşmaz.
                let (mut snap, mut full) = (false, false);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    full = ui
                        .add_enabled(enabled, widgets::secondary("").icon(widgets::Icon::Expand).height(controls_h))
                        .on_hover_text(t("Videoyu tam ekran oynat (F)"))
                        .clicked();
                    snap = ui
                        .add_enabled(enabled, widgets::secondary("").icon(widgets::Icon::Camera).height(controls_h))
                        .on_hover_text(t("Bu kareyi PNG olarak kaydet"))
                        .clicked();
                    let bar_w = ui.available_width().max(60.0);
                    timeline(ui, &mut self.time, start, end, bar_w, enabled);
                });
                if snap {
                    self.save_snapshot();
                }
                if full {
                    self.enter_video_full(ui.ctx());
                }
            },
        );

        // Bölümler şeridi: başlık kartı / giriş / notalar.
        let strip = egui::Rect::from_min_size(
            egui::pos2(rect.left() + 4.0, controls.bottom() + 8.0),
            egui::vec2(rect.width() - 8.0, sections_h),
        );
        let style = self.settings.style();
        let card = title_intro(&style).min(end - start);
        let lead = (-start - card).max(0.0);
        let span = (end - start).max(1e-6);
        let mut x = strip.left();
        let p = ui.painter();
        for (len, label, color) in [
            (card, "Başlık", theme::ACCENT.gamma_multiply(0.32)),
            (lead, "Giriş", theme::CHIP_2),
            (end - start - card - lead, "Notalar", theme::ACCENT.gamma_multiply(0.11)),
        ] {
            if len <= 0.0 {
                continue;
            }
            let w = strip.width() * (len / span) as f32;
            let seg = egui::Rect::from_min_size(egui::pos2(x, strip.top()), egui::vec2((w - 2.0).max(1.0), sections_h));
            p.rect_filled(seg, 6.0, color);
            if w > 60.0 {
                p.with_clip_rect(seg).text(
                    seg.left_center() + egui::vec2(8.0, 0.0),
                    egui::Align2::LEFT_CENTER,
                    t(label),
                    egui::FontId::new(10.5, theme::bold()),
                    theme::MUTED,
                );
            }
            x += w;
        }
        let f = (((self.time - start) / span) as f32).clamp(0.0, 1.0);
        let px = strip.left() + strip.width() * f;
        p.vline(px, strip.y_range(), Stroke::new(1.5, theme::TEXT));
    }

    pub(super) fn enter_video_full(&mut self, ctx: &egui::Context) {
        if self.video_full.is_some() || self.song.is_none() {
            return;
        }
        let was_full = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
        self.video_full = Some(was_full);
        self.full_active = Instant::now();
        if !was_full {
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
        }
    }

    pub(super) fn exit_video_full(&mut self, ctx: &egui::Context) {
        if let Some(was_full) = self.video_full.take()
            && !was_full
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
        }
    }

    /// Video tam ekranı: yalnızca video; fare kıpırdayınca altta oynatma çubuğu belirir.
    pub(super) fn video_fullscreen(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let rect = ui.max_rect();
        ui.painter().rect_filled(rect, 0.0, egui::Color32::BLACK);
        self.stage(ui, rect, None);

        let moved = ctx.input(|i| i.pointer.delta() != egui::Vec2::ZERO || i.pointer.any_down());
        if moved {
            self.full_active = Instant::now();
        }
        let idle = self.full_active.elapsed().as_secs_f32();
        let show = !self.playing || idle < 2.2;
        let a = ctx.animate_bool_with_time(egui::Id::unique("tam-ekran-denetim"), show, 0.3);
        if !show {
            ctx.set_cursor_icon(egui::CursorIcon::None);
        } else if self.playing {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
        if a <= 0.01 {
            return;
        }
        let (start, end) = self.time_range();
        let h = 52.0;
        let w = (rect.width() * 0.7).clamp(420.0, 980.0);
        let bar =
            egui::Rect::from_center_size(egui::pos2(rect.center().x, rect.bottom() - 28.0 - h * 0.5), egui::vec2(w, h))
                .round_to_pixels(ui.pixels_per_point());
        let mut exit = false;
        let mut snap = false;
        ui.scope_builder(egui::UiBuilder::new().max_rect(bar), |ui| {
            ui.multiply_opacity(a);
            ui.painter().rect(
                bar,
                theme::PILL,
                egui::Color32::from_rgba_unmultiplied(14, 10, 20, 225),
                Stroke::new(1.0, theme::LINE_2),
                egui::StrokeKind::Inside,
            );
            let inner = bar - egui::Margin::symmetric(10, 8);
            ui.scope_builder(
                egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::left_to_right(egui::Align::Center)),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    let icon = if self.playing { widgets::Icon::Pause } else { widgets::Icon::Play };
                    if ui.add(widgets::primary("").icon(icon).height(inner.height())).clicked() {
                        if !self.playing && self.time >= end {
                            self.time = start;
                        }
                        self.playing = !self.playing;
                    }
                    ui.label(
                        RichText::new(format!("{} / {}", fmt_time(self.time.max(0.0)), fmt_time(end - TAIL)))
                            .family(theme::bold())
                            .size(13.0)
                            .color(theme::MUTED),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        exit = ui
                            .add(widgets::secondary("").icon(widgets::Icon::Close).height(inner.height()))
                            .on_hover_text(t("Tam ekrandan çık (Esc)"))
                            .clicked();
                        snap = ui
                            .add(widgets::secondary("").icon(widgets::Icon::Camera).height(inner.height()))
                            .on_hover_text(t("Bu kareyi PNG olarak kaydet"))
                            .clicked();
                        let bar_w = ui.available_width().max(60.0);
                        timeline(ui, &mut self.time, start, end, bar_w, true);
                    });
                },
            );
        });
        if snap {
            self.save_snapshot();
        }
        if exit {
            self.exit_video_full(&ctx);
        }
    }

    /// Önizlemedeki anı videonun tam çözünürlüğünde yeniden çizer ve PNG olarak kaydeder.
    pub(super) fn save_snapshot(&mut self) {
        let Some(loaded) = &self.song else { return };
        let was_playing = self.playing;
        self.playing = false;
        let stem = loaded.path.file_stem().map_or_else(|| "kare".to_owned(), |s| s.to_string_lossy().into_owned());
        let secs = self.time.max(0.0);
        let name = format!("{stem}-{:02}-{:02}.png", (secs / 60.0) as u32, (secs % 60.0) as u32);
        let mut dialog = rfd::FileDialog::new().add_filter("PNG", &["png"]).set_file_name(name);
        if let Some(dir) = loaded.path.parent() {
            dialog = dialog.set_directory(dir);
        }
        let Some(mut path) = dialog.save_file() else {
            self.playing = was_playing;
            return;
        };
        if path.extension().is_none() {
            path.set_extension("png");
        }
        self.write_snapshot(&path);
    }

    /// Şu anki kareyi videonun tam çözünürlüğünde çizip `path`'e PNG olarak yazar.
    pub(super) fn write_snapshot(&mut self, path: &Path) {
        let Some(loaded) = &self.song else { return };
        let (w, h) = self.settings.video_size();
        let style = self.settings.style();
        let result = (|| -> Result<(), String> {
            let mut renderer = legato_render::Renderer::new(&self.gpu, &loaded.song.timeline, &style, w, h)
                .map_err(|e| e.to_string())?;
            let mut reader = legato_render::FrameReader::new(&self.gpu, w, h, 1, legato_render::PixelFormat::Rgba)
                .map_err(|e| e.to_string())?;
            let mut pixels: Vec<u8> = Vec::new();
            let mut sink = |frame: &[u8]| {
                pixels = frame.to_vec();
                Ok(())
            };
            reader.push(&self.gpu, &mut renderer, self.time, &mut sink).map_err(|e| e.to_string())?;
            reader.flush(&self.gpu, &mut sink).map_err(|e| e.to_string())?;
            // Video karesi saydam değildir: alfa tam opak yazılır.
            for [_, _, _, a] in pixels.as_chunks_mut::<4>().0 {
                *a = 255;
            }
            image::save_buffer(path, &pixels, w, h, image::ExtendedColorType::Rgba8).map_err(|e| e.to_string())
        })();
        self.status = match result {
            Ok(()) => Status::Done(tf("Kare kaydedildi: {}", &[&file_name(path)])),
            Err(e) => Status::Error(tf("Kare kaydedilemedi: {}", &[&e])),
        };
    }

    /// Sahne: siyah görüntü alanı (14/14/14/10 köşeler), ortasında çıktı oranında önizleme.
    pub(super) fn stage(&mut self, ui: &mut egui::Ui, inner: egui::Rect, badge: Option<&str>) {
        let radius = if self.video_full.is_some() {
            egui::CornerRadius::ZERO
        } else {
            egui::CornerRadius { nw: 14, ne: 14, se: 14, sw: 10 }
        };
        ui.painter().rect_filled(inner, radius, egui::Color32::from_rgb(0x05, 0x04, 0x08));

        if self.song.is_none() {
            let hovering = Self::files_hovering(ui);
            let text = t(if hovering { "Bırakın" } else { "MIDI veya MusicXML dosyasını buraya sürükleyin" });
            ui.painter().text(
                inner.center(),
                egui::Align2::CENTER_CENTER,
                text,
                egui::FontId::new(16.0, egui::FontFamily::Proportional),
                theme::MUTED,
            );
            return;
        }

        // Çıktı oranına sığan önizleme alanı (nokta) ve tam netlikte piksel boyutu.
        let (vw, vh) = self.settings.video_size();
        let aspect = vw as f32 / vh as f32;
        let avail = inner.size().max(egui::vec2(64.0, 64.0));
        let display = if avail.x / avail.y > aspect {
            egui::vec2(avail.y * aspect, avail.y)
        } else {
            egui::vec2(avail.x, avail.x / aspect)
        };
        let ppp = ui.ctx().pixels_per_point();
        // 16 piksele yuvarlanır: küçük pencere değişiklikleri yeniden kurulum gerektirmesin.
        let snap = |v: f32| ((v / 16.0).round() * 16.0).clamp(64.0, 4096.0) as u32;
        let px_w = snap((display.x * ppp).min(vw as f32));
        let size = (px_w, ((px_w as f32 / aspect) as u32).max(64) & !1);

        self.maintain_preview(PreviewKey { settings: self.settings.clone(), size });

        if let Some(p) = &mut self.preview {
            if self.export.is_none() {
                p.render(&self.gpu, self.time);
                if let Some(e) = self.gpu.take_error() {
                    self.status = Status::Error(tf("Önizleme hatası: {}", &[&e.to_string()]));
                }
            }
            let image_rect = egui::Rect::from_center_size(inner.center(), display);
            let image = egui::Image::new(egui::load::SizedTexture::new(p.texture_id, display)).corner_radius(radius);
            ui.put(image_rect, image);
        }
        if let Some(badge) = badge {
            let font = egui::FontId::new(11.5, theme::bold());
            let galley = ui.painter().layout_no_wrap(t(badge), font, theme::TEXT);
            let chip =
                egui::Rect::from_min_size(inner.min + egui::vec2(14.0, 14.0), galley.size() + egui::vec2(24.0, 12.0));
            ui.painter().rect(
                chip,
                theme::PILL,
                egui::Color32::from_rgba_unmultiplied(12, 10, 18, 190),
                Stroke::new(1.0, theme::LINE_2),
                egui::StrokeKind::Inside,
            );
            ui.painter().galley(chip.min + egui::vec2(12.0, 6.0), galley, theme::TEXT);
        }
        if self.export.is_some() {
            ui.painter().text(
                inner.center_bottom() - egui::vec2(0.0, 22.0),
                egui::Align2::CENTER_BOTTOM,
                t("Video oluşturulurken önizleme duraklatıldı"),
                egui::FontId::new(13.0, egui::FontFamily::Proportional),
                theme::MUTED,
            );
        }
    }

    /// Önizlemeyi ayarlarla ve boyutla uyumlu tutar. Boyut aynıysa görünüm yerinde
    /// güncellenir (hızlı); boyut değiştiyse ya da başlık yazısı / arka plan görseli
    /// değiştiyse, değişiklik durulunca uygulanır.
    pub(super) fn maintain_preview(&mut self, key: PreviewKey) {
        if self.applied.as_ref() == Some(&key) {
            self.pending = None;
            return;
        }
        let same_size = self.preview.is_some() && self.applied.as_ref().is_some_and(|a| a.size == key.size);
        let heavy = !same_size || self.applied.as_ref().is_none_or(|a| overlay_changed(&a.settings, &key.settings));
        if heavy {
            let ready = match &self.pending {
                Some((k, since)) if *k == key => since.elapsed() >= REBUILD_DEBOUNCE || self.preview.is_none(),
                _ => {
                    self.pending = Some((key.clone(), Instant::now()));
                    self.preview.is_none()
                }
            };
            if !ready {
                return;
            }
        }
        let Some(loaded) = &self.song else { return };
        let style = key.settings.style();
        let result = if same_size && let Some(p) = &mut self.preview {
            p.restyle(&self.gpu, &style)
        } else {
            if let Some(p) = self.preview.take() {
                p.release(&self.render_state);
            }
            Preview::new(&self.gpu, &self.render_state, &loaded.song.timeline, &style, key.size)
                .map(|p| self.preview = Some(p))
        };
        match result {
            Ok(()) => {
                if matches!(self.status, Status::Error(_)) {
                    self.status = Status::None;
                }
            }
            Err(e) => self.status = Status::Error(e.to_string()),
        }
        // Hata olsa bile aynı ayarla tekrar tekrar denenmez.
        self.applied = Some(key);
        self.pending = None;
    }
}
