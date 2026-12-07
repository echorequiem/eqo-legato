//! "Diapason · Sahne" görünümü — Eqo Partitura 1.0.1 ile aynı tasarım dili
//! (`Eqo Partitura 1.0.1/src/styles/style.css` + `diapason.css`, Studio ailesi, koyu tema).
//!
//! - Düz paneller, ince çizgiler (hairline), kapsül denetimler, bol boşluk.
//! - Studio moru (#9A15EE) yalnızca düz vurgu: seçili durum, ana eylem, ilerleme.
//! - Neon yok: arayüzde ışıma, hale ya da renkli gölge yok (Echo Masterworks kuralı).
//! - Tek yazı tipi Montserrat (rakamlar dahil).

use std::sync::Arc;

use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle};

/// Değişken Montserrat: tek dosyadan her ağırlık (ince ağırlıklar statik dosyalardan daha düzgün).
const FONT_VARIABLE: &[u8] = include_bytes!("../../../assets/fonts/Montserrat-Variable.ttf");

// --- Studio ailesi (diapason.css: data-family="studio").
/// Ana vurgu rengi (--ana).
pub const ACCENT: Color32 = Color32::from_rgb(0x9A, 0x15, 0xEE);
/// Koyu zeminde okunur vurgu yazısı (--accent-text: ana %72 + beyaz).
pub const ACCENT_TEXT: Color32 = Color32::from_rgb(0xB6, 0x56, 0xF3);

// --- Koyu tema yüzeyleri (style.css §0).
/// Pencere zemini (--ground: derin %52 + #08090b).
pub const GROUND: Color32 = Color32::from_rgb(0x0E, 0x08, 0x15);
/// Kart ve çubuk yüzeyi (--panel: derin %38 + #111216).
pub const PANEL: Color32 = Color32::from_rgb(0x12, 0x0E, 0x19);
/// Panel içindeki gömme alanlar (--panel-2: derin %30 + #17181d).
pub const PANEL_2: Color32 = Color32::from_rgb(0x16, 0x13, 0x1D);
pub const TEXT: Color32 = Color32::from_rgb(0xEE, 0xF2, 0xF3);
/// İkincil yazı (--muted, %62).
pub const MUTED: Color32 = Color32::from_rgba_premultiplied(148, 150, 151, 158);
/// Soluk yazı (--soft, %40).
pub const SOFT: Color32 = Color32::from_rgba_premultiplied(95, 97, 97, 102);
/// İnce çizgiler (--line %8, --line-2 %16).
pub const LINE: Color32 = Color32::from_rgba_premultiplied(20, 20, 20, 20);
pub const LINE_2: Color32 = Color32::from_rgba_premultiplied(41, 41, 41, 41);
/// Kapsül zeminleri (--chip %6, --chip-2 %11).
pub const CHIP: Color32 = Color32::from_rgba_premultiplied(15, 15, 15, 15);
pub const CHIP_2: Color32 = Color32::from_rgba_premultiplied(28, 28, 28, 28);
pub const DANGER: Color32 = Color32::from_rgb(0xFF, 0x8A, 0x84);
pub const SUCCESS: Color32 = Color32::from_rgb(0x5B, 0xE3, 0x8A);

/// Kart köşeleri: 20 px, sol alt köşe Echo kesiği (10 px).
pub const CARD_RADIUS: CornerRadius = CornerRadius { nw: 20, ne: 20, sw: 10, se: 20 };
/// Kapsül (tam yuvarlak uçlar).
pub const PILL: CornerRadius = CornerRadius::same(255);

/// Kalın Montserrat için yazı ailesi.
pub fn bold() -> FontFamily {
    FontFamily::Name("Montserrat Bold".into())
}

/// İnce Montserrat (300): yan çubuktaki adım numaraları.
pub fn light() -> FontFamily {
    FontFamily::Name("Montserrat Light".into())
}

/// Koyu Montserrat (700+): sayfa başlığı ve büyük yüzde.
pub fn heavy() -> FontFamily {
    FontFamily::Name("Montserrat Black".into())
}

pub fn apply(ctx: &egui::Context) {
    set_fonts(ctx, crate::i18n::lang());

    // --- Görünüm.
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Heading, FontId::new(18.0, bold())),
            (TextStyle::Body, FontId::new(14.0, FontFamily::Proportional)),
            (TextStyle::Button, FontId::new(13.0, bold())),
            (TextStyle::Small, FontId::new(12.0, FontFamily::Proportional)),
            (TextStyle::Monospace, FontId::new(14.0, FontFamily::Proportional)),
        ]
        .into();
        style.spacing.item_spacing = egui::vec2(8.0, 10.0);
        style.spacing.button_padding = egui::vec2(14.0, 7.0);
        style.spacing.interact_size = egui::vec2(36.0, 32.0);
        style.spacing.combo_width = 160.0;
        style.spacing.scroll = egui::style::ScrollStyle::thin();

        let v = &mut style.visuals;
        v.dark_mode = true;
        // Net yazı: glifler piksel ızgarasına oturur (alt piksel kaydırma yazıyı bulanıklaştırır).
        v.text_options.subpixel_binning = false;
        v.text_options.font_hinting = true;
        v.override_text_color = Some(TEXT);
        v.panel_fill = GROUND;
        v.window_fill = PANEL;
        v.extreme_bg_color = PANEL_2;
        v.faint_bg_color = CHIP;
        v.hyperlink_color = ACCENT_TEXT;
        v.selection.bg_fill = ACCENT;
        v.selection.stroke = Stroke::new(1.0, TEXT);
        v.window_corner_radius = CARD_RADIUS;
        v.menu_corner_radius = CornerRadius::same(16);
        v.window_stroke = Stroke::new(1.0, LINE);
        v.window_shadow = egui::Shadow::NONE;
        v.popup_shadow = egui::Shadow { offset: [0, 6], blur: 18, spread: 0, color: Color32::from_black_alpha(110) };
        v.slider_trailing_fill = true;
        v.handle_shape = egui::style::HandleShape::Circle;
        for w in [
            &mut v.widgets.noninteractive,
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.open,
        ] {
            w.corner_radius = PILL;
            w.expansion = 0.0;
        }
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, MUTED);
        v.widgets.inactive.weak_bg_fill = CHIP;
        v.widgets.inactive.bg_fill = CHIP_2;
        v.widgets.inactive.bg_stroke = Stroke::new(1.0, LINE);
        v.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT);
        v.widgets.hovered.weak_bg_fill = CHIP_2;
        v.widgets.hovered.bg_fill = CHIP_2;
        v.widgets.hovered.bg_stroke = Stroke::new(1.0, LINE_2);
        v.widgets.hovered.fg_stroke = Stroke::new(1.0, TEXT);
        v.widgets.active.weak_bg_fill = ACCENT;
        v.widgets.active.bg_fill = ACCENT;
        v.widgets.active.bg_stroke = Stroke::NONE;
        v.widgets.open.weak_bg_fill = CHIP_2;
        v.widgets.open.bg_stroke = Stroke::new(1.5, ACCENT);
    });
}

/// Yazı tipleri: her yerde Montserrat (rakamlar dahil), değişken yazı tipinin ağırlıkları
/// (gövde 500, kalın 650) kullanılır. Japonca, Çince ve Korece harfler için bilgisayardaki
/// Doğu Asya yazı tipleri her zaman yedek olarak eklenir; böylece dil menüsündeki
/// "日本語 / 中文 / 한국어" adları hangi dil seçili olursa olsun okunur. Seçili dilin yazı
/// tipi önce gelir (Japonca kanji Japon biçimiyle, Çince Çin biçimiyle çizilir).
pub fn set_fonts(ctx: &egui::Context, lang: crate::i18n::Lang) {
    use crate::i18n::Lang;
    let weight = |w: f32| egui::epaint::text::FontTweak {
        coords: egui::epaint::text::VariationCoords::new([(b"wght", w)]),
        ..Default::default()
    };
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert("Montserrat".into(), Arc::new(FontData::from_static(FONT_VARIABLE).tweak(weight(500.0))));
    fonts
        .font_data
        .insert("Montserrat Bold".into(), Arc::new(FontData::from_static(FONT_VARIABLE).tweak(weight(650.0))));
    fonts
        .font_data
        .insert("Montserrat Light".into(), Arc::new(FontData::from_static(FONT_VARIABLE).tweak(weight(300.0))));
    fonts
        .font_data
        .insert("Montserrat Black".into(), Arc::new(FontData::from_static(FONT_VARIABLE).tweak(weight(720.0))));

    // Seçili dil önce, sonra öbür Doğu Asya dilleri.
    let mut order = vec![Lang::Ja, Lang::Zh, Lang::Ko];
    if let Some(i) = order.iter().position(|l| *l == lang) {
        let l = order.remove(i);
        order.insert(0, l);
    }
    let mut fallbacks = Vec::new();
    let mut seen = Vec::new();
    for l in order {
        if let Some((path, data)) = cjk_font(l) {
            if seen.contains(&path) {
                continue;
            }
            seen.push(path);
            let name = format!("CJK {}", l.code());
            // Doğu Asya yazı tipleri Montserrat ile karışık satırda yukarıda durur: taban çizgisine indirilir.
            let data = data.tweak(egui::epaint::text::FontTweak { y_offset_factor: 0.18, ..Default::default() });
            fonts.font_data.insert(name.clone(), Arc::new(data));
            fallbacks.push(name);
        }
    }
    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        if let Some(list) = fonts.families.get_mut(&family) {
            list.insert(0, "Montserrat".into());
            for (i, name) in fallbacks.iter().enumerate() {
                list.insert(1 + i, name.clone());
            }
        }
    }
    let mut bold_list = vec!["Montserrat Bold".to_owned()];
    bold_list.extend(fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default().into_iter().skip(1));
    let rest: Vec<String> = bold_list.iter().skip(1).cloned().collect();
    fonts.families.insert(bold(), bold_list);
    for (family, font) in [(light(), "Montserrat Light"), (heavy(), "Montserrat Black")] {
        let mut list = vec![font.to_owned()];
        list.extend(rest.iter().cloned());
        fonts.families.insert(family, list);
    }
    ctx.set_fonts(fonts);
}

/// Bilgisayardaki Doğu Asya yazı tipi (Windows ve yaygın Linux yolları): (yol, veri).
fn cjk_font(lang: crate::i18n::Lang) -> Option<(&'static str, FontData)> {
    use crate::i18n::Lang;
    let candidates: &[&'static str] = match lang {
        Lang::Ja => &[
            r"C:\Windows\Fonts\YuGothM.ttc",
            r"C:\Windows\Fonts\meiryo.ttc",
            r"C:\Windows\Fonts\msgothic.ttc",
            "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/google-noto-cjk/NotoSansCJK-Regular.ttc",
        ],
        Lang::Ko => &[
            r"C:\Windows\Fonts\malgun.ttf",
            "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/google-noto-cjk/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/truetype/nanum/NanumGothic.ttf",
        ],
        _ => &[
            r"C:\Windows\Fonts\msyh.ttc",
            r"C:\Windows\Fonts\simsun.ttc",
            "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/google-noto-cjk/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/truetype/wqy/wqy-microhei.ttc",
        ],
    };
    candidates.iter().find_map(|p| std::fs::read(p).ok().map(|d| (*p, FontData::from_owned(d))))
}
/// Pencere zemini: düz koyu zemin ve sağ üst köşede çok hafif tek bir mor ışık
/// (style.css: `body.d-app` — parlayan hiçbir şey yok).
pub fn paint_ground(painter: &egui::Painter, rect: egui::Rect) {
    painter.rect_filled(rect, 0.0, GROUND);
    let center = rect.right_top();
    let radius = egui::vec2(rect.width() * 0.55, rect.height() * 0.5);
    let mut mesh = egui::Mesh::default();
    let inner = Color32::from_rgba_unmultiplied(0x9A, 0x15, 0xEE, 18);
    mesh.colored_vertex(center, inner);
    const N: u32 = 48;
    for i in 0..=N {
        let a = std::f32::consts::FRAC_PI_2 * (1.0 + i as f32 / N as f32);
        mesh.colored_vertex(center + egui::vec2(a.cos() * radius.x, a.sin() * radius.y), Color32::TRANSPARENT);
        if i > 0 {
            mesh.add_triangle(0, i, i + 1);
        }
    }
    painter.add(egui::Shape::mesh(mesh));
}
