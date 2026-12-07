//! Sol adım çubuğu (sayfalar, dil, arayüz sesleri) ve üstteki sayfa çubuğu.

use super::*;

/// Yan çubuğun genişliği (iki yanda eşit 12 px boşluk).
pub(super) const SIDEBAR_W: f32 = 96.0;

impl EqoLegatoApp {
    /// Eser açılmadan 02–05 kilitli (Partitura: .step-indicator.locked).
    pub(super) fn is_locked(&self, page: Page) -> bool {
        self.song.is_none() && page != Page::Content
    }

    /// Yan çubuk: ortalanmış, simetrik adım göstergesi. Her sayfa numaralı bir daire;
    /// etkin sayfa dolu mor, geçilen sayfalar mor çerçeveli.
    pub(super) fn sidebar(&mut self, ui: &mut egui::Ui) {
        // Zemin: hafif koyu yüzey ve sağda ince ayırıcı çizgi (bütün yükseklikte).
        let full = ui.max_rect().expand2(egui::vec2(12.0, 18.0));
        let ctx = ui.ctx().clone();
        let bg = ctx.layer_painter(egui::LayerId::background());
        bg.rect_filled(
            egui::Rect::from_min_max(full.min, egui::pos2(full.right(), ctx.content_rect().bottom())),
            0.0,
            theme::PANEL.gamma_multiply(0.55),
        );
        bg.vline(full.right() - 0.5, ctx.content_rect().y_range(), Stroke::new(1.0, theme::LINE));

        let w = ui.available_width();
        let item_h = 66.0;
        let radius = 15.0;
        let active_index = self.page.index();
        let mut centers: Vec<egui::Pos2> = Vec::new();
        let mut rows = Vec::new();
        for page in Page::ALL {
            let (rect, response) = ui.allocate_exact_size(
                egui::vec2(w, item_h),
                if self.is_locked(page) { egui::Sense::hover() } else { egui::Sense::click() },
            );
            centers.push(egui::pos2(rect.center().x, rect.top() + 20.0));
            rows.push((page, rect, response));
        }
        for ((page, rect, response), c) in rows.into_iter().zip(centers) {
            let locked = self.is_locked(page);
            let index = page.index();
            let active = index == active_index;
            let visited = index < active_index;
            let hover = ui.ctx().animate_bool_with_time(response.id.with("ust"), !locked && response.hovered(), 0.2);
            let on = ui.ctx().animate_bool_with_time(response.id.with("etkin"), active, 0.25);
            let mut p = ui.painter().clone();
            if locked {
                p.multiply_opacity(0.4);
            }
            // Daire: etkin sayfada dolu mor, geçilenlerde mor çerçeve, diğerlerinde ince çizgi.
            let ring = if visited { theme::ACCENT_TEXT } else { widgets::mix(theme::LINE_2, theme::MUTED, hover) };
            let fill = widgets::mix(widgets::mix(theme::PANEL, theme::PANEL_2, hover), theme::ACCENT, on);
            p.circle(c, radius, fill, Stroke::new(1.2, widgets::mix(ring, theme::ACCENT, on)));
            let num_color = widgets::mix(
                if visited { theme::ACCENT_TEXT } else { widgets::mix(theme::MUTED, theme::TEXT, hover) },
                egui::Color32::WHITE,
                on,
            );
            p.text(
                c,
                egui::Align2::CENTER_CENTER,
                format!("{:02}", index + 1),
                egui::FontId::new(12.5, theme::bold()),
                num_color,
            );
            let name_color = widgets::mix(widgets::mix(theme::SOFT, theme::MUTED, hover), theme::TEXT, on);
            let font = egui::FontId::new(11.0, if active { theme::bold() } else { egui::FontFamily::Proportional });
            p.text(egui::pos2(c.x, rect.top() + 49.0), egui::Align2::CENTER_CENTER, t(page.name()), font, name_color);
            if !locked {
                crate::sound::press(&response, true);
            }
            if !locked && response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                self.set_page(page);
            }
        }

        // Altta (Partitura .side-foot): dil küresi ve arayüz sesleri (hoparlör + anahtar).
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.y = 12.0;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let toggle_w = 42.0 + 6.0 + 18.0;
                ui.add_space(((ui.available_width() - toggle_w) * 0.5).max(0.0).round());
                let (icon, _) = ui.allocate_exact_size(egui::vec2(18.0, 24.0), egui::Sense::hover());
                widgets::draw_icon(
                    ui.painter(),
                    egui::Rect::from_center_size(icon.center(), egui::vec2(18.0, 18.0)),
                    widgets::Icon::Speaker,
                    theme::SOFT,
                );
                let mut on = crate::sound::enabled();
                if widgets::toggle(ui, &mut on).on_hover_text(t("Arayüz sesleri")).changed() {
                    crate::sound::set_enabled(on);
                }
            });
            self.language_button(ui);
            let (line, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), egui::Sense::hover());
            ui.painter().hline(line.x_range().shrink(6.0), line.center().y, Stroke::new(1.0, theme::LINE));
        });
    }

    /// Dil küresi: tıklanınca yukarı doğru açılan, kaydırılabilir cam menüde 31 dil.
    pub(super) fn language_button(&mut self, ui: &mut egui::Ui) {
        let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 40.0), egui::Sense::click());
        let response = response.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(t("Dil"));
        let popup_id = response.id.with("menu");
        let open = egui::Popup::is_id_open(ui.ctx(), popup_id);
        let hover = ui.ctx().animate_bool_with_time(response.id.with("ust"), response.hovered(), 0.2);
        let p = ui.painter();
        p.rect_filled(rect, 12.0, widgets::mix(theme::PANEL, theme::PANEL_2, hover));
        let ring = if open { Stroke::new(1.5, theme::ACCENT) } else { Stroke::new(1.0, theme::LINE) };
        p.rect_stroke(rect, 12.0, ring, egui::StrokeKind::Inside);
        widgets::draw_icon(
            p,
            egui::Rect::from_center_size(rect.center(), egui::vec2(18.0, 18.0)),
            widgets::Icon::Globe,
            widgets::mix(theme::SOFT, theme::TEXT, hover),
        );
        crate::sound::press(&response, true);
        let current = crate::i18n::lang();
        egui::Popup::menu(&response)
            .id(popup_id)
            .align(egui::RectAlign::TOP_START)
            .gap(8.0)
            .width(200.0)
            .frame(
                egui::Frame::new()
                    .fill(theme::PANEL.gamma_multiply(0.97))
                    .stroke(Stroke::new(1.0, theme::LINE_2))
                    .corner_radius(egui::CornerRadius { nw: 16, ne: 16, se: 16, sw: 8 })
                    .inner_margin(6),
            )
            .show(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                egui::ScrollArea::vertical().max_height(400.0).show(ui, |ui| {
                    for lang in crate::i18n::Lang::ALL {
                        if widgets::menu_item(ui, lang == current, lang.native()).clicked() {
                            crate::i18n::set_lang(lang);
                            theme::set_fonts(ui.ctx(), lang);
                            ui.close();
                        }
                    }
                });
            });
    }

    /// Sayfa çubuğu: solda yapılandırma özeti ve başlık; sağda durum yazısı,
    /// "‹ Geri", yeşil "Projeyi kaydet" ve mor "İleri ›".
    pub(super) fn page_bar(&mut self, ui: &mut egui::Ui) {
        let full = ui.available_rect_before_wrap();
        let bar = egui::Rect::from_min_size(full.min, egui::vec2(full.width(), 50.0));
        ui.allocate_rect(bar, egui::Sense::hover());

        let mut summary = egui::text::LayoutJob::default();
        summary.append(
            &self.config_summary().to_uppercase(),
            0.0,
            egui::TextFormat {
                font_id: egui::FontId::new(10.5, theme::bold()),
                color: theme::SOFT,
                extra_letter_spacing: 1.7,
                ..Default::default()
            },
        );
        let mut title = egui::text::LayoutJob::default();
        title.append(
            &t(self.page.name()),
            0.0,
            egui::TextFormat {
                font_id: egui::FontId::new(18.0, theme::heavy()),
                color: theme::TEXT,
                extra_letter_spacing: -0.6,
                ..Default::default()
            },
        );
        let p = ui.painter();
        let summary = p.layout_job(summary);
        let title = p.layout_job(title);
        let left_w = summary.size().x.max(title.size().x);
        p.galley(egui::pos2(bar.left(), bar.top() + 4.0), summary, theme::SOFT);
        p.galley(egui::pos2(bar.left(), bar.top() + 20.0), title, theme::TEXT);

        let right = egui::Rect::from_min_max(egui::pos2(bar.left() + left_w + 24.0, bar.top()), bar.max);
        ui.scope_builder(
            egui::UiBuilder::new().max_rect(right).layout(egui::Layout::right_to_left(egui::Align::Center)),
            |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if let Some(next) = self.page.next() {
                    let label = tf("İleri: {}", &[&t(next.name())]);
                    let button = widgets::primary(label).small().trailing(widgets::Icon::Next);
                    if ui.add_enabled(!self.is_locked(next), button).clicked() {
                        self.set_page(next);
                    }
                }
                let has_song = self.song.is_some();
                if ui
                    .add_enabled(has_song, widgets::positive("Projeyi kaydet").small().icon(widgets::Icon::Save))
                    .on_hover_text("Ctrl+S")
                    .clicked()
                {
                    self.save_project(false);
                }
                if let Some(prev) = self.page.prev() {
                    let label = tf("Geri: {}", &[&t(prev.name())]);
                    if ui.add(widgets::ghost(label).small().icon(widgets::Icon::Back)).clicked() {
                        self.set_page(prev);
                    }
                }
                ui.add_space(8.0);
                let (text, color) = match &self.status {
                    Status::Error(e) => (e.as_str(), theme::DANGER),
                    Status::Done(d) => (d.as_str(), theme::SUCCESS),
                    Status::Info(i) => (i.as_str(), theme::SOFT),
                    Status::None => ("", theme::SOFT),
                };
                ui.add(egui::Label::new(RichText::new(text).size(12.0).color(color)).truncate());
            },
        );
    }
}
