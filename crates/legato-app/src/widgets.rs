//! Diapason · Sahne arayüz yapı taşları (Eqo Partitura 1.1.1 ile aynı):
//! kart, numaralı bölüm başlığı, kapsül seçici, anahtar, kaydırıcı, düğmeler,
//! bırakma alanı, simgeler, sayfa giriş animasyonu ve render halkaları.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use eframe::egui::emath::GuiRounding as _;
use eframe::egui::{self, Color32, RichText, Sense, Stroke, text::LayoutJob};

use crate::theme;

/// Numaralı bölüm başlığı: "01  ESER ————" (numara mor, ad aralıklı büyük harf, sağda ince çizgi).
pub fn section(ui: &mut egui::Ui, number: usize, title: &str) {
    let mut job = LayoutJob::default();
    let font = |family| egui::FontId::new(12.0, family);
    job.append(
        &format!("{number:02}"),
        0.0,
        egui::TextFormat { font_id: font(theme::bold()), color: theme::ACCENT_TEXT, ..Default::default() },
    );
    let title = crate::i18n::t(title);
    job.append(
        &title,
        10.0,
        egui::TextFormat {
            font_id: font(theme::bold()),
            color: theme::MUTED,
            extra_letter_spacing: 1.7,
            ..Default::default()
        },
    );
    ui.horizontal(|ui| {
        let label = ui.label(job);
        let y = label.rect.center().y;
        let x0 = label.rect.right() + 12.0;
        let x1 = ui.max_rect().right();
        if x1 > x0 {
            ui.painter().hline(x0..=x1, y, Stroke::new(1.0, theme::LINE));
        }
    });
    ui.add_space(4.0);
}

pub fn hint(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(crate::i18n::t(text)).size(12.0).color(theme::SOFT));
}

/// Kapsül seçici: panel-2 rayı, seçili seçenek düz mor kapsül (.seg / .pill). `fill`: seçenekler
/// rayı eşit paylaşarak tüm genişliği doldurur. Seçim değişince `true`.
pub fn segmented<T: PartialEq + Copy>(ui: &mut egui::Ui, value: &mut T, options: &[(T, &str)], fill: bool) -> bool {
    pills(ui, value, options, fill, 32.0, 13.0)
}

/// Sekmeler: küçük kapsüller (yan kart sekmeleri, 12.5 px).
pub fn tabs<T: PartialEq + Copy>(ui: &mut egui::Ui, value: &mut T, options: &[(T, &str)]) -> bool {
    pills(ui, value, options, true, 30.0, 12.5)
}

fn pills<T: PartialEq + Copy>(
    ui: &mut egui::Ui,
    value: &mut T,
    options: &[(T, &str)],
    fill: bool,
    height: f32,
    size: f32,
) -> bool {
    let texts: Vec<&str> = options.iter().map(|(_, text)| *text).collect();
    let current = *value;
    let clicked = pill_row(ui, &texts, fill, height, size, &|i| options.get(i).is_some_and(|(v, _)| *v == current));
    match clicked.and_then(|i| options.get(i)) {
        Some((v, _)) if *v != current => {
            *value = *v;
            true
        }
        _ => false,
    }
}

/// Çoklu seçim kapsülleri: her kapsül ayrı ayrı açılıp kapanır (ör. birlikte seçilen
/// parçacık efektleri). Tıklanan seçeneği döndürür; seçimi çağıran günceller.
/// Dörtten çok seçenek iki satıra bölünür (dar kartta yazılar kesilmesin).
pub fn multi_tabs<T: Copy>(ui: &mut egui::Ui, options: &[(T, &str)], selected: impl Fn(T) -> bool) -> Option<T> {
    let per_row = if options.len() > 4 { options.len().div_ceil(2) } else { options.len().max(1) };
    let mut clicked = None;
    for row in options.chunks(per_row) {
        let texts: Vec<&str> = row.iter().map(|(_, text)| *text).collect();
        let hit = pill_row(ui, &texts, true, 30.0, 12.5, &|i| row.get(i).is_some_and(|(v, _)| selected(*v)));
        if let Some((v, _)) = hit.and_then(|i| row.get(i)) {
            clicked = Some(*v);
        }
    }
    clicked
}

/// Kapsül sırası: seçili kapsüller mor. Tıklanan kapsülün sırası döner.
fn pill_row(
    ui: &mut egui::Ui,
    options: &[&str],
    fill: bool,
    height: f32,
    size: f32,
    selected: &dyn Fn(usize) -> bool,
) -> Option<usize> {
    let mut clicked = None;
    let font = egui::FontId::new(size, theme::bold());
    let labels: Vec<_> = options
        .iter()
        .map(|text| ui.painter().layout_no_wrap(crate::i18n::t(text), font.clone(), Color32::WHITE))
        .collect();
    let n = options.len().max(1) as f32;
    let gap = 2.0;
    let natural: Vec<f32> = labels.iter().map(|g| g.size().x + 22.0).collect();
    let total = if fill { ui.available_width() } else { natural.iter().sum::<f32>() + gap * (n - 1.0) + 6.0 };
    let (rail, _) = ui.allocate_exact_size(egui::vec2(total, height + 6.0), Sense::hover());
    let enabled = ui.is_enabled();
    let mut painter = ui.painter().clone();
    if !enabled {
        painter.multiply_opacity(0.45);
    }
    painter.rect_filled(rail, theme::PILL, theme::PANEL_2);
    painter.rect_stroke(rail, theme::PILL, Stroke::new(1.0, theme::LINE), egui::StrokeKind::Inside);
    let inner = rail.shrink(3.0);
    // Doldururken artan yer eşit paylaşılır; uzun yazılı kapsül daha geniş kalır (yazı kesilmez).
    let spare = inner.width() - gap * (n - 1.0) - natural.iter().sum::<f32>();
    let shrink =
        if spare < 0.0 { (inner.width() - gap * (n - 1.0)) / natural.iter().sum::<f32>().max(1.0) } else { 1.0 };
    // CSS flex: 1 gibi: sığıyorsa hepsi eşit genişlikte.
    let even = (inner.width() - gap * (n - 1.0)) / n;
    let equal_fits = natural.iter().all(|w| *w <= even);
    let mut x = inner.left();
    for (i, (galley, own)) in labels.into_iter().zip(natural.iter().copied()).enumerate() {
        let w = if !fill {
            own
        } else if equal_fits {
            even
        } else if spare >= 0.0 {
            own + spare / n
        } else {
            own * shrink
        };
        let rect = egui::Rect::from_min_size(egui::pos2(x, inner.top()), egui::vec2(w, height));
        x += w + gap;
        let id = ui.scope_id().with(("kapsul", i, rail.min.x as i32, rail.min.y as i32));
        let response = ui.interact(rect, id, Sense::click());
        let is_on = selected(i);
        crate::sound::press(&response, true);
        if response.clicked() {
            clicked = Some(i);
        }
        let on = ui.ctx().animate_bool_with_time(id.with("secili"), is_on, 0.2);
        let hover = ui.ctx().animate_bool_with_time(id.with("ust"), enabled && response.hovered(), 0.2);
        let fill_c = mix(mix(Color32::TRANSPARENT, theme::CHIP, hover), theme::ACCENT, on);
        painter.rect_filled(rect, theme::PILL, fill_c);
        let color = mix(mix(theme::MUTED, theme::TEXT, hover), Color32::WHITE, on);
        let pos = rect.center() - galley.size() * 0.5;
        // Dar kapsülde yazı taşmasın.
        painter.with_clip_rect(rect.shrink2(egui::vec2(6.0, 0.0))).galley(pos, galley, color);
        if enabled {
            response.on_hover_cursor(egui::CursorIcon::PointingHand);
        }
    }
    clicked
}

/// Açma / kapama anahtarı (42×24; açıkken mor, top beyaz).
pub fn toggle(ui: &mut egui::Ui, on: &mut bool) -> egui::Response {
    let (rect, mut response) = ui.allocate_exact_size(egui::vec2(42.0, 24.0), Sense::click());
    crate::sound::press(&response, true);
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let t = ui.ctx().animate_bool_with_time_and_easing(response.id, *on, 0.2, ease_out);
    let fill = mix(theme::CHIP_2, theme::ACCENT, t);
    let p = ui.painter();
    p.rect_filled(rect, theme::PILL, fill);
    let x = egui::lerp((rect.left() + 12.0)..=(rect.right() - 12.0), t);
    p.circle_filled(egui::pos2(x, rect.center().y), 9.0, Color32::WHITE);
    response
}

/// Etiket solda, anahtar sağda; altında ince çizgi.
pub fn toggle_row(ui: &mut egui::Ui, label: &str, on: &mut bool) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(crate::i18n::t(label));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            changed = toggle(ui, on).changed();
        });
    });
    changed
}

/// Kaydırıcı: üstte etiket (solda) ve değer (sağda, mor), altında tam genişlik ray.
/// Ray dolu kısmı mor, top beyaz. Değer çift tıklanınca yazılabilir.
pub fn slider(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    format: impl Fn(f32) -> String,
) -> egui::Response {
    let (min, max) = (*range.start(), *range.end());
    let edit_id = ui.scope_id().with(("deger", label));
    let mut typed_change = false;
    ui.horizontal(|ui| {
        ui.label(crate::i18n::t(label));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            // Değere tıklanınca elle yazılabilir (Enter: uygula, Esc: vazgeç).
            let editing: Option<String> = ui.data(|d| d.get_temp(edit_id));
            match editing {
                Some(mut text) => {
                    let edit = ui.add(
                        egui::TextEdit::singleline(&mut text)
                            .desired_width(64.0)
                            .align(egui::Align2::RIGHT_CENTER)
                            .font(egui::FontId::new(13.0, theme::bold()))
                            .margin(egui::vec2(8.0, 3.0)),
                    );
                    if !edit.has_focus() && !edit.lost_focus() {
                        edit.request_focus();
                    }
                    let cancel = ui.input(|i| i.key_pressed(egui::Key::Escape));
                    if edit.lost_focus() || cancel {
                        if !cancel && let Some(v) = parse_typed(&text, &format) {
                            let v = v.clamp(min, max);
                            if (v - *value).abs() > f32::EPSILON {
                                *value = v;
                                typed_change = true;
                            }
                        }
                        ui.data_mut(|d| d.remove::<String>(edit_id));
                    } else {
                        ui.data_mut(|d| d.insert_temp(edit_id, text));
                    }
                }
                None => {
                    let shown = format(*value);
                    let response = ui
                        .add(
                            egui::Label::new(
                                RichText::new(&shown).family(theme::bold()).size(13.0).color(theme::ACCENT_TEXT),
                            )
                            .sense(Sense::click()),
                        )
                        .on_hover_cursor(egui::CursorIcon::Text)
                        .on_hover_text(crate::i18n::t("Tıklayıp değer yazın"));
                    if response.clicked() {
                        let number: String =
                            shown.chars().filter(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | '-')).collect();
                        ui.data_mut(|d| d.insert_temp(edit_id, number));
                    }
                }
            }
        });
    });
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 18.0), Sense::click_and_drag());
    let rail = egui::Rect::from_center_size(rect.center(), egui::vec2(rect.width() - 16.0, 4.0));
    let mut response = response;
    if typed_change {
        response.mark_changed();
    }
    if let Some(pos) = response.interact_pointer_pos()
        && (response.dragged() || response.clicked())
    {
        let f = ((pos.x - rail.left()) / rail.width().max(1.0)).clamp(0.0, 1.0);
        let new = min + (max - min) * f;
        if (new - *value).abs() > f32::EPSILON {
            *value = new;
            response.mark_changed();
        }
    }
    let f = ((*value - min) / (max - min).max(f32::EPSILON)).clamp(0.0, 1.0);
    let x = rail.left() + rail.width() * f;
    let p = ui.painter();
    p.rect_filled(rail, theme::PILL, theme::CHIP_2);
    p.rect_filled(egui::Rect::from_min_max(rail.min, egui::pos2(x, rail.max.y)), theme::PILL, theme::ACCENT);
    let r = if response.hovered() || response.dragged() { 9.0 } else { 8.0 };
    p.circle_filled(egui::pos2(x, rail.center().y), r, theme::TEXT);
    response
}

/// Gösterilen sayının ilk sayısal parçası ("%45", "3.0 sn", "12 px", "-1,5").
fn number_in(text: &str) -> Option<f32> {
    let start = text.find(|c: char| c.is_ascii_digit() || c == '-' || c == '.' || c == ',')?;
    let rest = text.get(start..)?;
    let end = rest.find(|c: char| !(c.is_ascii_digit() || c == '-' || c == '.' || c == ',')).unwrap_or(rest.len());
    rest.get(..end)?.replace(',', ".").parse().ok()
}

/// Yazılan sayıyı ayar değerine çevirir. Gösterim doğrusal olduğundan ölçek ve kayma
/// gösterim işlevinin kendisinden bulunur (ör. yüzde: ×100, "sn": ×1).
fn parse_typed(text: &str, format: &impl Fn(f32) -> String) -> Option<f32> {
    let typed = number_in(text)?;
    let zero = number_in(&format(0.0))?;
    let scale = number_in(&format(1000.0))? - zero;
    (scale.abs() > f32::EPSILON).then(|| (typed - zero) / (scale / 1000.0))
}

// ---------------------------------------------------------------------------
// Düğmeler (style.css: .d-btn, .is-primary, .is-ghost, .is-danger, .is-positive)
// ---------------------------------------------------------------------------

/// Partitura'daki düğme türleri.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Düz mor (ana eylem); üstüne gelince %15 beyaza karışır.
    Primary,
    /// Kapsül zemin + ince çizgi (.d-btn).
    Secondary,
    /// Çerçevesiz, soluk; üstüne gelince yazı aydınlanır ve altı çizilir.
    Ghost,
    /// Kırmızımsı yazı, %13 kırmızı zemin (.is-danger).
    Danger,
    /// Yeşilimsi yazı, %13 yeşil zemin (.is-positive).
    Positive,
    /// Düz yeşil, beyaz yazı (render'ı başlat).
    PositiveSolid,
}

/// Düğmede yazının solunda çizilen küçük simge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Play,
    Pause,
    Folder,
    Globe,
    Speaker,
    Upload,
    Music,
    Image,
    Expand,
    Close,
    Save,
    Back,
    Next,
    Restart,
    Camera,
}

/// Tıklandığında Echo arayüz sesini çalan, Partitura'daki gibi yumuşak geçişli düğme:
/// üstüne gelince renk 200 ms'de değişir, basılıyken %97'ye küçülür.
pub struct Btn {
    kind: Kind,
    text: String,
    icon: Option<Icon>,
    trailing: Option<Icon>,
    height: f32,
    min_width: f32,
    font: f32,
}

impl Btn {
    fn new(kind: Kind, text: impl Into<String>) -> Self {
        let text = text.into();
        let text = if text.is_empty() { text } else { crate::i18n::t(&text) };
        Self { kind, text, icon: None, trailing: None, height: 40.0, min_width: 0.0, font: 13.0 }
    }

    #[must_use]
    pub fn icon(self, icon: Icon) -> Self {
        Self { icon: Some(icon), ..self }
    }

    /// Yazının sağında simge ("İleri ›").
    #[must_use]
    pub fn trailing(self, icon: Icon) -> Self {
        Self { trailing: Some(icon), ..self }
    }

    /// Sayfa çubuğundaki gibi küçük düğme (32 px).
    #[must_use]
    pub fn small(self) -> Self {
        Self { height: 32.0, font: 12.5, ..self }
    }

    #[must_use]
    pub fn height(self, height: f32) -> Self {
        Self { height, ..self }
    }

    #[must_use]
    pub fn min_width(self, min_width: f32) -> Self {
        Self { min_width, ..self }
    }
}

/// İki rengin karışımı (`t` = 0: `a`, 1: `b`).
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
    Color32::from_rgba_premultiplied(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()), l(a.a(), b.a()))
}

const POSITIVE: Color32 = Color32::from_rgb(0x5F, 0xCF, 0x95);
const POSITIVE_SOLID: Color32 = Color32::from_rgb(0x2F, 0x9E, 0x66);

/// Saydam renk (düz renk + oran).
fn tint(c: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a * 255.0).round() as u8)
}

impl egui::Widget for Btn {
    fn ui(self, ui: &mut egui::Ui) -> egui::Response {
        let font = egui::FontId::new(self.font, theme::bold());
        let galley = ui.painter().layout_no_wrap(self.text.clone(), font, Color32::WHITE);
        let icon_w =
            |i: Option<Icon>| if i.is_some() { 16.0 + if self.text.is_empty() { 0.0 } else { 8.0 } } else { 0.0 };
        let pad = if self.kind == Kind::Ghost {
            8.0
        } else if self.height < 36.0 {
            14.0
        } else {
            18.0
        };
        let content_w = galley.size().x + icon_w(self.icon) + icon_w(self.trailing);
        let width = (content_w + 2.0 * pad).max(self.min_width).max(self.height);
        let (rect, response) = ui.allocate_exact_size(egui::vec2(width, self.height), Sense::click());
        let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
        crate::sound::press(&response, !matches!(self.kind, Kind::Primary | Kind::PositiveSolid));
        if !ui.is_rect_visible(rect) {
            return response;
        }
        let ctx = ui.ctx();
        let enabled = ui.is_enabled();
        let hover = ctx.animate_bool_with_time_and_easing(
            response.id.with("ust"),
            enabled && response.hovered(),
            0.2,
            ease_out,
        );
        let press =
            ctx.animate_bool_with_time(response.id.with("bas"), enabled && response.is_pointer_button_down_on(), 0.1);
        let scale = 1.0 - 0.03 * press;
        let r = egui::Rect::from_center_size(rect.center(), rect.size() * scale);

        let (fill, stroke, text) = match self.kind {
            Kind::Primary => {
                (mix(theme::ACCENT, mix(theme::ACCENT, Color32::WHITE, 0.15), hover), None, Color32::WHITE)
            }
            Kind::Secondary => (mix(theme::CHIP, theme::CHIP_2, hover), Some(theme::LINE), theme::TEXT),
            Kind::Ghost => (Color32::TRANSPARENT, None, mix(theme::MUTED, theme::TEXT, hover)),
            Kind::Danger => (
                tint(Color32::from_rgb(255, 110, 100), 0.13 + 0.07 * hover),
                Some(tint(theme::DANGER, 0.3)),
                theme::DANGER,
            ),
            Kind::Positive => (tint(POSITIVE, 0.13 + 0.07 * hover), Some(tint(POSITIVE, 0.3)), POSITIVE),
            Kind::PositiveSolid => {
                (mix(POSITIVE_SOLID, mix(POSITIVE_SOLID, Color32::WHITE, 0.12), hover), None, Color32::WHITE)
            }
        };
        let mut painter = ui.painter().clone();
        if !enabled {
            painter.multiply_opacity(0.4);
        }
        painter.rect_filled(r, theme::PILL, fill);
        if let Some(s) = stroke {
            painter.rect_stroke(r, theme::PILL, Stroke::new(1.0, s), egui::StrokeKind::Inside);
        }
        let mut x = r.center().x - content_w * scale * 0.5;
        let cy = r.center().y;
        if let Some(i) = self.icon {
            draw_icon(&painter, egui::Rect::from_center_size(egui::pos2(x + 8.0, cy), egui::vec2(16.0, 16.0)), i, text);
            x += icon_w(self.icon);
        }
        let text_pos = egui::pos2(x, cy - galley.size().y * 0.5);
        if self.kind == Kind::Ghost && hover > 0.01 {
            let y = text_pos.y + galley.size().y - 1.0;
            painter.hline(text_pos.x..=text_pos.x + galley.size().x, y, Stroke::new(1.0, tint(text, 0.7 * hover)));
        }
        let gw = galley.size().x;
        painter.galley(text_pos, galley, text);
        if let Some(i) = self.trailing {
            let tx = x + gw + if self.text.is_empty() { 0.0 } else { 8.0 };
            draw_icon(
                &painter,
                egui::Rect::from_center_size(egui::pos2(tx + 8.0, cy), egui::vec2(16.0, 16.0)),
                i,
                text,
            );
        }
        response
    }
}

pub fn primary(text: impl Into<String>) -> Btn {
    Btn::new(Kind::Primary, text)
}

pub fn secondary(text: impl Into<String>) -> Btn {
    Btn::new(Kind::Secondary, text)
}

pub fn ghost(text: impl Into<String>) -> Btn {
    Btn::new(Kind::Ghost, text)
}

pub fn danger(text: impl Into<String>) -> Btn {
    Btn::new(Kind::Danger, text)
}

pub fn positive(text: impl Into<String>) -> Btn {
    Btn::new(Kind::Positive, text)
}

pub fn positive_solid(text: impl Into<String>) -> Btn {
    Btn::new(Kind::PositiveSolid, text)
}

/// CSS `cubic-bezier(.16, 1, .3, 1)` (Partitura --ease) yaklaşık karşılığı: hızlı başlayıp yumuşakça oturur.
pub fn ease_out(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    1.0 - (1.0 - x).powi(4)
}

// ---------------------------------------------------------------------------
// Simgeler (Partitura'daki ince çizgili d-ico simgeleri: 1.6 px, yuvarlak uçlar)
// ---------------------------------------------------------------------------

pub fn draw_icon(p: &egui::Painter, rect: egui::Rect, icon: Icon, color: Color32) {
    let s = rect.width() / 24.0;
    let o = rect.min;
    let pt = |x: f32, y: f32| o + egui::vec2(x * s, y * s);
    let stroke = Stroke::new((1.7 * s).max(1.2), color);
    let line = |pts: &[(f32, f32)]| {
        p.add(egui::Shape::line(pts.iter().map(|&(x, y)| pt(x, y)).collect(), stroke));
    };
    match icon {
        Icon::Play => {
            p.add(egui::Shape::convex_polygon(vec![pt(8.0, 5.5), pt(18.5, 12.0), pt(8.0, 18.5)], color, Stroke::NONE));
        }
        Icon::Pause => {
            p.rect_filled(egui::Rect::from_min_max(pt(7.0, 5.5), pt(10.5, 18.5)), 1.0, color);
            p.rect_filled(egui::Rect::from_min_max(pt(13.5, 5.5), pt(17.0, 18.5)), 1.0, color);
        }
        Icon::Folder => {
            line(&[(3.5, 7.0), (3.5, 18.5), (20.5, 18.5), (20.5, 8.5), (11.5, 8.5), (9.5, 6.0), (3.5, 6.0), (3.5, 7.0)])
        }
        Icon::Globe => {
            p.circle_stroke(pt(12.0, 12.0), 8.5 * s, stroke);
            line(&[(3.5, 12.0), (20.5, 12.0)]);
            let meridian: Vec<(f32, f32)> = (0..=16)
                .map(|i| (i as f32 / 16.0 * PI, ()))
                .map(|(a, ())| (12.0 + 3.6 * a.sin(), 3.5 + 17.0 * (1.0 - a.cos()) * 0.5))
                .collect();
            line(&meridian);
            let other: Vec<(f32, f32)> = meridian.iter().map(|&(x, y)| (24.0 - x, y)).collect();
            line(&other);
        }
        Icon::Speaker => {
            line(&[(4.0, 9.0), (8.0, 9.0), (13.0, 5.0), (13.0, 19.0), (8.0, 15.0), (4.0, 15.0), (4.0, 9.0)]);
            let arc: Vec<(f32, f32)> = (0..=10)
                .map(|i| {
                    let a = -0.8 + 1.6 * i as f32 / 10.0;
                    (13.0 + 4.6 * a.cos(), 12.0 + 4.6 * a.sin())
                })
                .collect();
            line(&arc);
        }
        Icon::Upload => {
            line(&[(12.0, 15.5), (12.0, 4.5)]);
            line(&[(7.5, 9.0), (12.0, 4.5), (16.5, 9.0)]);
            line(&[(4.5, 15.0), (4.5, 19.5), (19.5, 19.5), (19.5, 15.0)]);
        }
        Icon::Music => {
            line(&[(9.0, 17.5), (9.0, 5.5), (19.0, 3.5), (19.0, 15.5)]);
            p.circle_filled(pt(6.8, 17.5), 2.6 * s, color);
            p.circle_filled(pt(16.8, 15.5), 2.6 * s, color);
        }
        Icon::Image => {
            p.rect_stroke(
                egui::Rect::from_min_max(pt(3.5, 5.0), pt(20.5, 19.0)),
                2.0 * s,
                stroke,
                egui::StrokeKind::Middle,
            );
            line(&[(4.0, 17.0), (9.5, 11.5), (13.0, 15.0), (15.5, 12.5), (20.0, 17.0)]);
            p.circle_filled(pt(15.5, 8.8), 1.6 * s, color);
        }
        Icon::Expand => {
            line(&[(4.5, 9.0), (4.5, 4.5), (9.0, 4.5)]);
            line(&[(15.0, 4.5), (19.5, 4.5), (19.5, 9.0)]);
            line(&[(19.5, 15.0), (19.5, 19.5), (15.0, 19.5)]);
            line(&[(9.0, 19.5), (4.5, 19.5), (4.5, 15.0)]);
        }
        Icon::Close => {
            line(&[(6.5, 6.5), (17.5, 17.5)]);
            line(&[(17.5, 6.5), (6.5, 17.5)]);
        }
        Icon::Save => {
            line(&[(4.5, 4.5), (16.5, 4.5), (19.5, 7.5), (19.5, 19.5), (4.5, 19.5), (4.5, 4.5)]);
            line(&[(8.0, 4.5), (8.0, 9.0), (15.0, 9.0), (15.0, 4.5)]);
            line(&[(8.0, 19.5), (8.0, 14.0), (16.0, 14.0), (16.0, 19.5)]);
        }
        Icon::Camera => {
            line(&[
                (3.5, 8.0),
                (8.0, 8.0),
                (9.5, 5.5),
                (14.5, 5.5),
                (16.0, 8.0),
                (20.5, 8.0),
                (20.5, 18.5),
                (3.5, 18.5),
                (3.5, 8.0),
            ]);
            p.circle_stroke(pt(12.0, 13.0), 3.6 * s, stroke);
        }
        Icon::Back => line(&[(14.5, 6.0), (8.5, 12.0), (14.5, 18.0)]),
        Icon::Next => line(&[(9.5, 6.0), (15.5, 12.0), (9.5, 18.0)]),
        Icon::Restart => {
            let arc: Vec<(f32, f32)> = (0..=20)
                .map(|i| {
                    let a = -2.4 + 4.6 * i as f32 / 20.0;
                    (12.0 + 7.0 * a.cos(), 12.0 + 7.0 * a.sin())
                })
                .collect();
            line(&arc);
            let (ex, ey) = (12.0 + 7.0 * (-2.4f32).cos(), 12.0 + 7.0 * (-2.4f32).sin());
            line(&[(ex - 0.5, ey - 4.0), (ex, ey), (ex + 4.0, ey + 0.5)]);
        }
    }
}

// ---------------------------------------------------------------------------
// Kartlar ve sayfa girişi (d-rise: 14 px aşağıdan, 800 ms, kart başına 70 ms gecikme)
// ---------------------------------------------------------------------------

fn page_epoch_id() -> egui::Id {
    egui::Id::unique("sayfa-girisi")
}

/// Sayfa değişti: kartlar yeniden yükselerek belirsin.
pub fn page_entered(ctx: &egui::Context) {
    let now = ctx.input(|i| i.time);
    ctx.data_mut(|d| d.insert_temp(page_epoch_id(), now));
}

/// `index`. kartın giriş durumu: (opaklık, dikey kayma px).
pub fn rise(ctx: &egui::Context, index: usize) -> (f32, f32) {
    let start: f64 = ctx.data(|d| d.get_temp(page_epoch_id())).unwrap_or(f64::NEG_INFINITY);
    let now = ctx.input(|i| i.time);
    let x = ((now - start - 0.07 * index as f64) / 0.8) as f32;
    if x < 1.0 {
        ctx.request_repaint();
    }
    let e = ease_out(x);
    // Tam piksele yuvarlanır: yazılar kayarken alt piksel titremesi olmaz.
    (e, (14.0 * (1.0 - e)).round())
}

/// Belirli bir dikdörtgende kart (Partitura .d-card: 20/22 px iç boşluk, sol alt kesik,
/// ince iç çizgi) — sayfa açılırken sırasıyla yükselerek belirir.
pub fn card_at<R>(ui: &mut egui::Ui, rect: egui::Rect, index: usize, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    card_at_with(ui, rect, index, egui::Margin { left: 22, right: 22, top: 20, bottom: 20 }, add)
}

pub fn card_at_with<R>(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    index: usize,
    margin: egui::Margin,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let (alpha, dy) = rise(ui.ctx(), index);
    let r = rect.translate(egui::vec2(0.0, dy));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(r).layout(egui::Layout::top_down(egui::Align::Min)));
    child.multiply_opacity(alpha);
    child.painter().rect(r, theme::CARD_RADIUS, theme::PANEL, Stroke::new(1.0, theme::LINE), egui::StrokeKind::Inside);
    let inner = r - margin;
    let mut content =
        child.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::top_down(egui::Align::Min)));
    content.set_clip_rect(r.intersect(ui.clip_rect()));
    content.spacing_mut().item_spacing.y = 10.0;
    add(&mut content)
}

/// Kart içindeki küçük büyük harfli alan başlığı (.d-label: 11 px, 600, .12em aralık, soluk).
pub fn d_label(ui: &mut egui::Ui, text: &str) {
    ui.label(
        RichText::new(crate::i18n::upper(&crate::i18n::t(text)))
            .family(theme::bold())
            .size(11.0)
            .color(theme::SOFT)
            .extra_letter_spacing(1.3),
    );
}

/// Tek satırlık yazı alanı (.d-input: 42 px, panel-2, odakta 1.5 px mor iç halka).
pub fn input(ui: &mut egui::Ui, value: &mut String, hint_text: &str) -> egui::Response {
    let response = ui.add(
        egui::TextEdit::singleline(value)
            .hint_text(RichText::new(crate::i18n::t(hint_text)).color(theme::SOFT))
            .desired_width(f32::INFINITY)
            .background_color(theme::PANEL_2)
            .margin(egui::Margin::symmetric(14, 10)),
    );
    let stroke = if response.has_focus() { Stroke::new(1.5, theme::ACCENT) } else { Stroke::new(1.0, theme::LINE) };
    ui.painter().rect_stroke(response.rect, egui::CornerRadius::same(12), stroke, egui::StrokeKind::Inside);
    response
}

// ---------------------------------------------------------------------------
// Bırakma alanı (.drop-zone: 1.5 px kesikli çizgi, ortada simge, yazı ve "Gözat" kapsülü)
// ---------------------------------------------------------------------------

/// Dosya bırakma / seçme alanı; tıklanınca `clicked()`. `hot`: pencerenin üstünde dosya sürükleniyor.
pub fn drop_zone(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    icon: Icon,
    label: &str,
    browse: &str,
    hot: bool,
) -> egui::Response {
    let response = ui.allocate_rect(rect, Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    crate::sound::press(&response, true);
    let lit = ui.ctx().animate_bool_with_time(response.id.with("ust"), response.hovered() || hot, 0.2);
    let p = ui.painter();
    let radius = egui::CornerRadius { nw: 22, ne: 22, sw: 10, se: 22 };
    p.rect_filled(rect, radius, mix(theme::PANEL_2, mix(theme::PANEL_2, theme::ACCENT, 0.06), lit));
    let r = rect.shrink(0.75);
    let path = rounded_path(r, [22.0, 22.0, 22.0, 10.0]);
    let mut closed = path.clone();
    closed.extend(path.first().copied());
    if lit > 0.5 {
        p.add(egui::Shape::line(closed, Stroke::new(1.5, theme::ACCENT)));
    } else {
        p.extend(egui::Shape::dashed_line(&closed, Stroke::new(1.5, theme::LINE_2), 6.0, 5.0));
    }
    // Simge, yazı ve "Gözat" kapsülü tek blok olarak dikeyde ortalanır; yazı iki satıra
    // kırılsa da blok kesikli çerçevenin içinde kalır (sığmazsa önce simge çıkarılır).
    let c = rect.center();
    let ppp = ui.pixels_per_point();
    let label_g = p.layout(
        crate::i18n::t(label),
        egui::FontId::new(13.0, egui::FontFamily::Proportional),
        theme::MUTED,
        (rect.width() - 48.0).max(40.0),
    );
    let browse_g = p.layout_no_wrap(crate::i18n::t(browse), egui::FontId::new(12.0, theme::bold()), theme::ACCENT_TEXT);
    let (icon_h, icon_gap, chip_gap, chip_h) = (22.0, 10.0, 12.0, 26.0);
    let text_h = label_g.size().y + chip_gap + chip_h;
    let with_icon = text_h + icon_h + icon_gap <= rect.height() - 20.0;
    let block_h = if with_icon { text_h + icon_h + icon_gap } else { text_h };
    let mut y = (c.y - block_h * 0.5).round();
    if with_icon {
        draw_icon(
            p,
            egui::Rect::from_min_size(egui::pos2((c.x - icon_h * 0.5).round(), y), egui::vec2(icon_h, icon_h)),
            icon,
            theme::ACCENT_TEXT,
        );
        y += icon_h + icon_gap;
    }
    let lw = label_g.size().x;
    let lh = label_g.size().y;
    p.galley(egui::pos2(c.x - lw * 0.5, y).round_to_pixels(ppp), label_g, theme::MUTED);
    y += lh + chip_gap;
    let bw = browse_g.size().x + 24.0;
    let chip_rect =
        egui::Rect::from_min_size(egui::pos2(c.x - bw * 0.5, y), egui::vec2(bw, chip_h)).round_to_pixels(ppp);
    p.rect_filled(chip_rect, theme::PILL, theme::ACCENT.gamma_multiply(0.16 + 0.08 * lit));
    p.galley((chip_rect.center() - browse_g.size() * 0.5).round_to_pixels(ppp), browse_g, theme::ACCENT_TEXT);
    response
}

/// Köşeleri yuvarlatılmış dikdörtgenin çevresi (nw, ne, se, sw sırasıyla yarıçaplar).
fn rounded_path(r: egui::Rect, radii: [f32; 4]) -> Vec<egui::Pos2> {
    let [nw, ne, se, sw] = radii;
    let mut pts = Vec::with_capacity(48);
    let corner = |pts: &mut Vec<egui::Pos2>, c: egui::Pos2, rad: f32, a0: f32| {
        for i in 0..=8 {
            let a = a0 + FRAC_PI_2 * i as f32 / 8.0;
            pts.push(c + egui::vec2(a.cos(), a.sin()) * rad);
        }
    };
    corner(&mut pts, egui::pos2(r.left() + nw, r.top() + nw), nw, PI);
    corner(&mut pts, egui::pos2(r.right() - ne, r.top() + ne), ne, -FRAC_PI_2);
    corner(&mut pts, egui::pos2(r.right() - se, r.bottom() - se), se, 0.0);
    corner(&mut pts, egui::pos2(r.left() + sw, r.bottom() - sw), sw, FRAC_PI_2);
    pts
}

// ---------------------------------------------------------------------------
// Render halkaları (Eqo Partitura 1.1.1 · src/ui/renderSpinner.js'in karşılığı)
// ---------------------------------------------------------------------------

const RINGS: usize = 9;
/// Bitiş animasyonunun süresi (sn).
pub const SPIN_DONE: f32 = 1.0;

/// Render animasyonunun durumu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpinState {
    /// Bekliyor: tam halkalar, içten dışa yavaş nefes.
    Idle,
    /// Render sürüyor: kesikli halkalar karşılıklı döner, ilerledikçe içten dışa morla dolar.
    Running,
    /// Duraklatıldı: dönüş durur, halkalar soluklaşır.
    Paused,
    /// Bitti: kesikler kapanır, tek halkalar söner, çiftler eşit aralıklı beş halkaya toplanır.
    Done,
}

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Halkaları `rect`'e (kare) çizer. `t`: durumun başından beri geçen süre (sn),
/// `run_t`: render'ın dönerek geçirdiği süre (duraklatma / bitişte dönüş buradan sürer),
/// `progress`: 0–1.
pub fn spinner(painter: &egui::Painter, rect: egui::Rect, state: SpinState, t: f32, run_t: f32, progress: f32) {
    let w = rect.width().min(rect.height());
    let c = rect.center();
    let big_r = w * 0.44;
    let line = (w * 0.017).max(1.2);
    let p = progress.clamp(0.0, 1.0);
    for i in 0..RINGS {
        let k = i as f32 / (RINGS - 1) as f32;
        let mut r = big_r * (0.16 + 0.84 * k);
        let segs = 2 + (i / 2) * 2;
        let odd = i % 2 == 1;
        let dir = if odd { -1.0 } else { 1.0 };
        let speed = 0.35 + 0.5 * (1.0 - k);
        let (rot, gap, color, alpha) = match state {
            SpinState::Idle => {
                let a = 0.16 + 0.22 * (0.5 + 0.5 * (t * 1.4 - k * 3.2).sin());
                (0.0, 0.0, theme::TEXT, a)
            }
            SpinState::Running | SpinState::Paused => {
                let filled = k <= p + 1e-6;
                let (color, mut a) = if filled { (theme::ACCENT, 1.0) } else { (theme::TEXT, 0.55) };
                if state == SpinState::Paused {
                    a *= 0.7;
                }
                (dir * run_t * speed, 0.28, color, a)
            }
            SpinState::Done => {
                let x = (t / 0.5).clamp(0.0, 1.0);
                let rot = dir * speed * (run_t + 0.25 * (1.0 - (1.0 - x).powi(2)));
                let gap = 0.28 * (1.0 - smooth(x));
                let g = smooth((t - 0.1) / 0.5);
                let j = (i / 2) as f32;
                let r_end = big_r * (0.22 + 0.38 * j / 4.0);
                let keep = if odd {
                    r *= 1.0 - 0.35 * g;
                    1.0 - g
                } else {
                    r += (r_end - r) * g;
                    1.0
                };
                let pulse = (-((t - 0.45 - 0.35 * k) * 6.0).powi(2)).exp();
                let a = keep * (1.0 - 0.3 * (j / 4.0) * g + 0.35 * pulse).min(1.0);
                (rot, gap, theme::ACCENT, a)
            }
        };
        if alpha <= 0.003 {
            continue;
        }
        let stroke = Stroke::new(line, color.gamma_multiply(alpha.clamp(0.0, 1.0)));
        if gap <= 0.002 {
            painter.circle_stroke(c, r, stroke);
            continue;
        }
        let seg = TAU / segs as f32;
        let len = seg * (1.0 - gap);
        for s in 0..segs {
            let a = rot + s as f32 * seg + (seg - len) * 0.5 + if odd { seg * 0.5 } else { 0.0 };
            arc(painter, c, r, a, a + len, stroke);
        }
    }
}

/// Yuvarlak uçlu yay (açılar ekranda saat yönünde, y aşağı — tuvaldeki gibi).
fn arc(painter: &egui::Painter, c: egui::Pos2, r: f32, a0: f32, a1: f32, stroke: Stroke) {
    if a1 <= a0 {
        return;
    }
    let steps = (((a1 - a0) / TAU) * 120.0).ceil().max(2.0) as usize;
    let points: Vec<egui::Pos2> = (0..=steps)
        .map(|s| {
            let a = a0 + (a1 - a0) * s as f32 / steps as f32;
            c + egui::vec2(a.cos(), a.sin()) * r
        })
        .collect();
    let ends = [points.first().copied(), points.last().copied()];
    painter.add(egui::Shape::line(points, stroke));
    // Yuvarlak uçlar (canvas lineCap = "round").
    for end in ends.into_iter().flatten() {
        painter.circle_filled(end, stroke.width * 0.5, stroke.color);
    }
}

/// Menü satırı: tam genişlik, yazı ortada; seçili satır vurgu zeminli kapsül.
pub fn menu_item(ui: &mut egui::Ui, selected: bool, text: &str) -> egui::Response {
    let width = ui.available_width().max(150.0);
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 32.0), egui::Sense::click());
    crate::sound::press(&response, true);
    let hovered = response.hovered();
    let fill = if selected {
        theme::ACCENT.gamma_multiply(0.22)
    } else if hovered {
        theme::CHIP_2
    } else {
        egui::Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect.shrink2(egui::vec2(2.0, 1.0)), theme::PILL, fill);
    let family = if selected { theme::bold() } else { egui::FontFamily::Proportional };
    let color = if selected || hovered { theme::TEXT } else { theme::MUTED };
    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, text, egui::FontId::new(13.5, family), color);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_values_follow_the_display_unit() {
        let pct = |v: f32| format!("%{:.0}", v * 100.0);
        let sec = |v: f32| format!("{v:.1} sn");
        let half_pct = |v: f32| format!("%{:.0}", v * 200.0);
        let close = |a: Option<f32>, b: f32| a.is_some_and(|a| (a - b).abs() < 1e-4);
        assert!(close(parse_typed("45", &pct), 0.45));
        assert!(close(parse_typed("%150", &pct), 1.5));
        assert!(close(parse_typed("4,5", &sec), 4.5));
        assert!(close(parse_typed("60", &half_pct), 0.3));
        assert_eq!(parse_typed("abc", &pct), None);
    }

    #[test]
    fn colors_mix_linearly_between_ends() {
        let a = Color32::from_rgb(0, 0, 0);
        let b = Color32::from_rgb(200, 100, 50);
        assert_eq!(mix(a, b, 0.0), a);
        assert_eq!(mix(a, b, 1.0), b);
        assert_eq!(mix(a, b, 0.5), Color32::from_rgb(100, 50, 25));
        assert!((ease_out(1.0) - 1.0).abs() < 1e-6 && ease_out(0.0).abs() < 1e-6);
    }

    #[test]
    fn rounded_path_stays_inside_its_rect() {
        let r = egui::Rect::from_min_size(egui::pos2(10.0, 20.0), egui::vec2(200.0, 120.0));
        for p in rounded_path(r, [22.0, 22.0, 22.0, 10.0]) {
            assert!(r.expand(0.01).contains(p), "{p:?}");
        }
    }
}
