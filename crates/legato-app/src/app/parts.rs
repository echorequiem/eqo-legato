//! Sayfaların ortak küçük yapı taşları: renk seçici, zaman çubuğu, proje satırı,
//! dosya türleri, son açılanlar listesi ve biçimlendirme yardımcıları.

use super::*;

/// "Varsayılan renk" ya da kullanıcının seçtiği renk.
pub(super) fn optional_color(
    ui: &mut egui::Ui,
    label: &str,
    color: &mut Option<[u8; 3]>,
    fallback: [u8; 3],
    default: &str,
) {
    ui.horizontal(|ui| {
        ui.label(t(label));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let mut own = color.is_some();
            if widgets::toggle(ui, &mut own).changed() {
                *color = own.then_some(fallback);
            }
            match color {
                Some(c) => {
                    ui.color_edit_button_srgb(c);
                }
                None => {
                    ui.label(RichText::new(t(default)).size(12.0).color(theme::SOFT));
                }
            }
        });
    });
}

/// Zaman ekseni: mor dolu ray ve beyaz top (Partitura oynatma çubuğu gibi).
pub(super) fn timeline(ui: &mut egui::Ui, time: &mut f64, start: f64, end: f64, width: f32, enabled: bool) {
    let sense = if enabled { egui::Sense::click_and_drag() } else { egui::Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 24.0), sense);
    let rail = egui::Rect::from_center_size(rect.center(), egui::vec2(rect.width() - 16.0, 4.0));
    if let Some(pos) = response.interact_pointer_pos()
        && (response.dragged() || response.clicked())
    {
        let f = f64::from(((pos.x - rail.left()) / rail.width().max(1.0)).clamp(0.0, 1.0));
        *time = start + (end - start) * f;
    }
    let f = (((*time - start) / (end - start).max(1e-9)) as f32).clamp(0.0, 1.0);
    let x = rail.left() + rail.width() * f;
    let p = ui.painter();
    p.rect_filled(rail, theme::PILL, theme::CHIP_2);
    p.rect_filled(egui::Rect::from_min_max(rail.min, egui::pos2(x, rail.max.y)), theme::PILL, theme::ACCENT);
    p.circle_filled(egui::pos2(x, rail.center().y), 9.0, theme::TEXT);
}

pub(super) fn pct(v: f32) -> String {
    format!("%{:.0}", v * 100.0)
}

pub(super) fn effect_note(effects: Effects) -> String {
    let note = |e: ParticleEffect| match e {
        ParticleEffect::Dust => "Kıvrılarak yükselen ince ışık tozu sütunları ve ışık izleri.",
        ParticleEffect::Sparks => "Havai fişek gibi saçılıp kavis çizen kıvılcımlar ve düşen korlar.",
        ParticleEffect::Bokeh => "Yavaşça süzülen, yumuşak kenarlı büyük ışık diskleri.",
        ParticleEffect::Stars => "Titreşerek yükselen dört kollu yıldız parıltıları.",
        ParticleEffect::Bubbles => "Yalpalayarak yükselen, parlak kenarlı saydam kabarcıklar.",
        ParticleEffect::Petals => "Dönerek ve takla atarak süzülen ışık yaprakları.",
    };
    let mut chosen = effects.iter();
    match (chosen.next(), chosen.next()) {
        (Some(e), None) => t(note(e)),
        _ => {
            let names: Vec<String> = effects.iter().map(|e| t(e.label())).collect();
            tf("Birlikte: {}. Birden çok efekt seçilebilir.", &[&names.join(" + ")])
        }
    }
}

pub(super) fn format_note(f: VideoFormat) -> &'static str {
    match f {
        VideoFormat::Mp4H264 => "En uyumlu: her oynatıcı, YouTube ve sosyal medya.",
        VideoFormat::Mp4Hevc => "Aynı kalitede daha küçük dosya; yeni cihazlarda oynar.",
        VideoFormat::MovH264 => "Video düzenleme programları için (Final Cut, Premiere, DaVinci).",
        VideoFormat::MkvH264 => "Matroska: yarıda kesilse bile açılabilir.",
        VideoFormat::WebmVp9 => "Web için açık biçim (VP9 + Opus); kodlaması daha yavaştır.",
    }
}

pub(super) fn key_range_label(k: KeyRange) -> &'static str {
    match k {
        KeyRange::Auto => "Otomatik",
        KeyRange::Full => "Tam klavye",
        KeyRange::Played => "Çalınan tuşlar",
    }
}

pub(super) fn key_range_note(k: KeyRange) -> &'static str {
    match k {
        KeyRange::Auto => "Geniş videolarda tam klavye, dar videolarda yalnızca eserde çalınan tuş aralığı.",
        KeyRange::Full => "Piyanonun 88 tuşu her zaman görünür.",
        KeyRange::Played => "Eserin hiç kullanmadığı pes ve tiz tuşlar gizlenir; kalan tuşlar ve notalar genişler.",
    }
}

/// Başlık katmanını (yazılar, arka plan görseli, zamanlama) etkileyen bir değişiklik mi?
/// Bunlar önizlemede biraz daha ağır işlendiği için durulma beklenir.
pub(super) fn overlay_changed(a: &Settings, b: &Settings) -> bool {
    a.show_title != b.show_title
        || a.title != b.title
        || a.opus != b.opus
        || a.subtitle != b.subtitle
        || a.title_align != b.title_align
        || a.title_left != b.title_left
        || a.background != b.background
        || a.bg_brightness != b.bg_brightness
        || a.bg_blur != b.bg_blur
        || a.bg_zoom != b.bg_zoom
        || a.bg_vignette != b.bg_vignette
        || a.speed != b.speed
        || a.title_template != b.title_template
        || a.key_labels != b.key_labels
        || (a.show_title && a.right_hand != b.right_hand)
}

/// Öğeleri `cols` sütunlu satırlara dizer (`cols` = 1: alt alta).
pub(super) fn grid(ui: &mut egui::Ui, cols: usize, n: usize, mut item: impl FnMut(&mut egui::Ui, usize)) {
    if cols <= 1 {
        for i in 0..n {
            item(ui, i);
        }
        return;
    }
    for row in (0..n).step_by(cols) {
        ui.columns(cols, |c| {
            for (k, col) in c.iter_mut().enumerate() {
                if row + k < n {
                    col.spacing_mut().item_spacing.y = 6.0;
                    item(col, row + k);
                }
            }
        });
        ui.add_space(4.0);
    }
}

/// Proje satırında yapılan seçim.
pub(super) enum RowAction {
    Open,
    Forget,
}

/// Kayıtlı proje satırı (Partitura .project-pill-item: panel-2, 16 px köşe; üstüne gelince
/// ince mor çizgi; sağda × listeden çıkarır, üstüne gelince kırmızı).
pub(super) fn project_row(ui: &mut egui::Ui, path: &Path, current: bool) -> Option<RowAction> {
    let w = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(egui::vec2(w, 44.0), egui::Sense::click());
    let close = egui::Rect::from_center_size(egui::pos2(rect.right() - 20.0, rect.center().y), egui::vec2(26.0, 26.0));
    let close_response = ui.interact(close, response.id.with("sil"), egui::Sense::click());
    let hover =
        ui.ctx().animate_bool_with_time(response.id.with("ust"), response.hovered() || close_response.hovered(), 0.2);
    let p = ui.painter();
    p.rect_filled(rect, 16.0, theme::PANEL_2);
    let ring =
        if current { Stroke::new(1.0, theme::ACCENT) } else { Stroke::new(1.0, theme::ACCENT.gamma_multiply(hover)) };
    p.rect_stroke(rect, 16.0, ring, egui::StrokeKind::Inside);
    let name = path.file_stem().map_or_else(|| file_name(path), |n| n.to_string_lossy().into_owned());
    let folder = path.parent().map(|d| d.display().to_string()).unwrap_or_default();
    let text_w = rect.width() - 14.0 - 40.0;
    let clip = p.with_clip_rect(egui::Rect::from_min_size(rect.min, egui::vec2(14.0 + text_w, rect.height())));
    clip.text(
        rect.left_top() + egui::vec2(14.0, 9.0),
        egui::Align2::LEFT_TOP,
        name,
        egui::FontId::new(13.0, theme::bold()),
        theme::TEXT,
    );
    clip.text(
        rect.left_top() + egui::vec2(14.0, 26.0),
        egui::Align2::LEFT_TOP,
        folder,
        egui::FontId::new(10.5, egui::FontFamily::Proportional),
        theme::SOFT,
    );
    let x_color = if close_response.hovered() { theme::DANGER } else { widgets::mix(theme::SOFT, theme::MUTED, hover) };
    if close_response.hovered() {
        p.circle_filled(close.center(), 12.0, theme::DANGER.gamma_multiply(0.13));
    }
    widgets::draw_icon(p, close.shrink(7.0), widgets::Icon::Close, x_color);
    crate::sound::press(&close_response, true);
    crate::sound::press(&response, true);
    if close_response.on_hover_text(t("Listeden çıkar")).clicked() {
        return Some(RowAction::Forget);
    }
    if response.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(path.display().to_string()).clicked() {
        return Some(RowAction::Open);
    }
    None
}

/// Önizlemenin yanındaki yuvarlak ok düğmesi.
pub(super) fn round_arrow(ui: &mut egui::Ui, rect: egui::Rect, icon: widgets::Icon, tip: &str) -> egui::Response {
    let enabled = ui.is_enabled();
    let response =
        ui.interact(rect, ui.scope_id().with(tip), if enabled { egui::Sense::click() } else { egui::Sense::hover() });
    let hover = ui.ctx().animate_bool_with_time(response.id.with("ust"), enabled && response.hovered(), 0.2);
    crate::sound::press(&response, true);
    let press = if response.is_pointer_button_down_on() { 0.94 } else { 1.0 };
    let mut p = ui.painter().clone();
    if !enabled {
        p.multiply_opacity(0.45);
    }
    let r = rect.width() * 0.5 * press;
    let fill = widgets::mix(theme::PANEL_2, theme::ACCENT.gamma_multiply(0.85), hover);
    p.circle_filled(rect.center(), r, fill);
    p.circle_stroke(rect.center(), r, Stroke::new(1.0, widgets::mix(theme::LINE, theme::ACCENT, hover)));
    let icon_rect = egui::Rect::from_center_size(rect.center(), egui::vec2(14.0, 14.0));
    widgets::draw_icon(&p, icon_rect, icon, widgets::mix(theme::MUTED, egui::Color32::WHITE, hover));
    response.on_hover_text(t(tip)).on_hover_cursor(if enabled {
        egui::CursorIcon::PointingHand
    } else {
        egui::CursorIcon::Default
    })
}

/// Kayıtlı projeler dosyası: `config_dir()/son-projeler` (her satırda bir yol).
pub(super) fn recent_file() -> Option<PathBuf> {
    crate::i18n::config_dir().map(|d| d.join("son-projeler"))
}

pub(super) fn load_recent() -> Vec<PathBuf> {
    recent_file()
        .and_then(|f| std::fs::read_to_string(f).ok())
        .map(|text| text.lines().filter(|l| !l.trim().is_empty()).map(PathBuf::from).take(RECENT_MAX).collect())
        .unwrap_or_default()
}

pub(super) fn save_recent(list: &[PathBuf]) {
    let Some(file) = recent_file() else { return };
    if let Some(dir) = file.parent() {
        drop(std::fs::create_dir_all(dir));
    }
    let text: Vec<String> = list.iter().map(|p| p.display().to_string()).collect();
    drop(std::fs::write(file, text.join("\n")));
}

/// Yolu listenin başına alır (aynısı varsa yerinden çıkar), en fazla [`RECENT_MAX`] proje.
pub(super) fn push_recent(list: &mut Vec<PathBuf>, path: &Path) {
    list.retain(|p| p != path);
    list.insert(0, path.to_path_buf());
    list.truncate(RECENT_MAX);
}

/// Dosyayı sistemin dosya yöneticisinde gösterir.
pub(super) fn reveal(path: &Path) {
    #[cfg(windows)]
    let result = std::process::Command::new("explorer").arg(format!("/select,{}", path.display())).spawn();
    #[cfg(not(windows))]
    let result = std::process::Command::new("xdg-open").arg(path.parent().unwrap_or(Path::new("."))).spawn();
    drop(result);
}

pub(super) fn song_summary(song: &Song) -> String {
    format!("{} · {}", tf("{} nota", &[&song.timeline.notes().len().to_string()]), fmt_time(song.timeline.duration()))
}

pub(super) const AUDIO_EXTENSIONS: &[&str] = &["mp3", "wav", "ogg", "flac", "m4a", "aac"];
pub(super) const IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "webp"];

#[derive(Debug, PartialEq, Eq)]
pub(super) enum FileKind {
    Project,
    Image,
    Audio,
    /// MIDI / MusicXML (ya da tanınmayan: içe aktarıcı içeriğe bakarak karar verir).
    Score,
}

pub(super) fn kind_of(path: &Path) -> FileKind {
    let ext = path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).unwrap_or_default();
    if ext == legato_project::EXTENSION {
        FileKind::Project
    } else if IMAGE_EXTENSIONS.contains(&ext.as_str()) {
        FileKind::Image
    } else if AUDIO_EXTENSIONS.contains(&ext.as_str()) {
        FileKind::Audio
    } else {
        FileKind::Score
    }
}

pub(super) fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned())
}

pub(super) fn fmt_time(seconds: f64) -> String {
    let s = seconds.max(0.0);
    format!("{}:{:04.1}", (s / 60.0).floor(), s % 60.0)
}

pub(super) fn fmt_dur(d: Duration) -> String {
    let s = d.as_secs();
    format!("{:02}:{:02}", s / 60, s % 60)
}
