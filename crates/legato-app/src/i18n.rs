//! Arayüz dilleri (31 dil).
//!
//! - İlk açılışta bilgisayarın dili kullanılır (desteklenmiyorsa İngilizce).
//! - Kullanıcı dili değiştirirse seçim saklanır ve uygulama o dille açılır.
//! - Çeviriler `assets/i18n/ceviriler.txt` dosyasındadır: her satır bir metin, sütunlar `|`
//!   ile ayrılır, ilk sütun Türkçe metindir ve anahtar olarak kullanılır. Bir metnin çevirisi
//!   yoksa Türkçe değil İngilizce gösterilir (o da yoksa Türkçe).
//! - Metinlerdeki `{}` yerine sırayla değerler konur ([`tf`]).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{OnceLock, RwLock};

const TABLE: &str = include_str!("../../../assets/i18n/ceviriler.txt");

/// Desteklenen diller (tablodaki sütun sırasıyla).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    Tr,
    En,
    De,
    Fr,
    Es,
    It,
    Pt,
    Nl,
    Pl,
    Cs,
    Ro,
    Hu,
    Sv,
    El,
    Ru,
    Uk,
    Id,
    Ja,
    Zh,
    Ko,
    Da,
    Nb,
    Fi,
    Sk,
    Hr,
    Sl,
    Bg,
    Lt,
    Lv,
    Vi,
    Ms,
}

impl Lang {
    pub const ALL: [Self; 31] = [
        Self::Tr,
        Self::En,
        Self::De,
        Self::Fr,
        Self::Es,
        Self::It,
        Self::Pt,
        Self::Nl,
        Self::Pl,
        Self::Cs,
        Self::Ro,
        Self::Hu,
        Self::Sv,
        Self::El,
        Self::Ru,
        Self::Uk,
        Self::Id,
        Self::Ja,
        Self::Zh,
        Self::Ko,
        Self::Da,
        Self::Nb,
        Self::Fi,
        Self::Sk,
        Self::Hr,
        Self::Sl,
        Self::Bg,
        Self::Lt,
        Self::Lv,
        Self::Vi,
        Self::Ms,
    ];

    /// ISO 639-1 kodu.
    pub fn code(self) -> &'static str {
        match self {
            Self::Tr => "tr",
            Self::En => "en",
            Self::De => "de",
            Self::Fr => "fr",
            Self::Es => "es",
            Self::It => "it",
            Self::Pt => "pt",
            Self::Nl => "nl",
            Self::Pl => "pl",
            Self::Cs => "cs",
            Self::Ro => "ro",
            Self::Hu => "hu",
            Self::Sv => "sv",
            Self::El => "el",
            Self::Ru => "ru",
            Self::Uk => "uk",
            Self::Id => "id",
            Self::Ja => "ja",
            Self::Zh => "zh",
            Self::Ko => "ko",
            Self::Da => "da",
            Self::Nb => "nb",
            Self::Fi => "fi",
            Self::Sk => "sk",
            Self::Hr => "hr",
            Self::Sl => "sl",
            Self::Bg => "bg",
            Self::Lt => "lt",
            Self::Lv => "lv",
            Self::Vi => "vi",
            Self::Ms => "ms",
        }
    }

    /// Dilin kendi dilindeki adı.
    pub fn native(self) -> &'static str {
        match self {
            Self::Tr => "Türkçe",
            Self::En => "English",
            Self::De => "Deutsch",
            Self::Fr => "Français",
            Self::Es => "Español",
            Self::It => "Italiano",
            Self::Pt => "Português",
            Self::Nl => "Nederlands",
            Self::Pl => "Polski",
            Self::Cs => "Čeština",
            Self::Ro => "Română",
            Self::Hu => "Magyar",
            Self::Sv => "Svenska",
            Self::El => "Ελληνικά",
            Self::Ru => "Русский",
            Self::Uk => "Українська",
            Self::Id => "Bahasa Indonesia",
            Self::Ja => "日本語",
            Self::Zh => "中文",
            Self::Ko => "한국어",
            Self::Da => "Dansk",
            Self::Nb => "Norsk bokmål",
            Self::Fi => "Suomi",
            Self::Sk => "Slovenčina",
            Self::Hr => "Hrvatski",
            Self::Sl => "Slovenščina",
            Self::Bg => "Български",
            Self::Lt => "Lietuvių",
            Self::Lv => "Latviešu",
            Self::Vi => "Tiếng Việt",
            Self::Ms => "Bahasa Melayu",
        }
    }

    fn index(self) -> usize {
        Self::ALL.iter().position(|l| *l == self).unwrap_or(0)
    }

    /// "tr-TR", "pt_BR", "zh-Hans-CN" gibi bir yerel ayardan dil.
    pub fn from_locale(locale: &str) -> Option<Self> {
        let code = locale.split(['-', '_', '.']).next()?.to_ascii_lowercase();
        // Norveççenin bütün yazımları (nn, no) bokmål çevirisini kullanır; Malayca yerel ayarı "zsm" de olabilir.
        let code = match code.as_str() {
            "nn" | "no" => "nb".to_owned(),
            "zsm" => "ms".to_owned(),
            _ => code,
        };
        Self::ALL.into_iter().find(|l| l.code() == code)
    }
}

/// Seçili dile göre büyük harf: Türkçede "i" → "İ" (Rust'ın `to_uppercase`'i "I" verir).
pub fn upper(text: &str) -> String {
    if lang() == Lang::Tr { upper_tr(text) } else { text.to_uppercase() }
}

fn upper_tr(text: &str) -> String {
    text.chars().map(|c| if c == 'i' { "İ".to_owned() } else { c.to_uppercase().collect() }).collect()
}

struct Store {
    lang: Lang,
    /// Türkçe metin → her dildeki çeviri (boşsa çeviri yok).
    table: HashMap<&'static str, Vec<&'static str>>,
}

fn store() -> &'static RwLock<Store> {
    static STORE: OnceLock<RwLock<Store>> = OnceLock::new();
    STORE.get_or_init(|| RwLock::new(Store { lang: initial_lang(), table: parse(TABLE) }))
}

fn parse(text: &'static str) -> HashMap<&'static str, Vec<&'static str>> {
    text.lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .filter_map(|line| {
            let cells: Vec<&'static str> = line.split('|').map(str::trim).collect();
            let key = *cells.first()?;
            Some((key, cells))
        })
        .collect()
}

/// Tercihlerin klasörü: `%APPDATA%\Eqo Legato` (Linux'ta `~/.config/eqo-legato`).
pub fn config_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    let base = std::env::var_os("APPDATA").map(|p| PathBuf::from(p).join("Eqo Legato"));
    #[cfg(not(windows))]
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .map(|p| p.join("eqo-legato"));
    base
}

/// Tercih dosyası: `config_dir()/dil`.
fn pref_path() -> Option<PathBuf> {
    config_dir().map(|b| b.join("dil"))
}

/// Saklanan seçim; yoksa bilgisayarın dili; o da desteklenmiyorsa İngilizce.
fn initial_lang() -> Lang {
    // Geliştirme: EQO_LEGATO_DIL=ja gibi bir değer saklanan seçimi ve sistem dilini geçersiz kılar.
    if let Some(l) = std::env::var("EQO_LEGATO_DIL").ok().and_then(|v| Lang::from_locale(&v)) {
        return l;
    }
    let saved = pref_path().and_then(|p| std::fs::read_to_string(p).ok()).and_then(|s| Lang::from_locale(s.trim()));
    saved.or_else(|| sys_locale::get_locale().and_then(|l| Lang::from_locale(&l))).unwrap_or(Lang::En)
}

pub fn lang() -> Lang {
    store().read().map_or(Lang::En, |s| s.lang)
}

/// Dili değiştirir ve seçimi saklar.
pub fn set_lang(lang: Lang) {
    if let Ok(mut s) = store().write() {
        s.lang = lang;
    }
    if let Some(path) = pref_path() {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(path, lang.code());
    }
}

/// Türkçe metnin seçili dildeki karşılığı.
pub fn t(tr: &str) -> String {
    let Ok(s) = store().read() else { return tr.to_owned() };
    let Some(row) = s.table.get(tr) else { return tr.to_owned() };
    let pick = |l: Lang| row.get(l.index()).copied().filter(|c| !c.is_empty());
    pick(s.lang).or_else(|| pick(Lang::En)).unwrap_or(tr).to_owned()
}

/// Çeviri ve `{}` yerlerine sırayla değerler.
pub fn tf(tr: &str, args: &[&str]) -> String {
    let mut out = t(tr);
    for a in args {
        if let Some(i) = out.find("{}") {
            out.replace_range(i..i + 2, a);
        }
    }
    out
}

/// Tabloda olup bir dilde eksik kalan çeviriler (test için).
#[cfg(test)]
fn missing() -> Vec<(String, &'static str)> {
    let table = parse(TABLE);
    let mut out = Vec::new();
    for (key, row) in &table {
        for l in Lang::ALL {
            if row.get(l.index()).is_none_or(|c| c.is_empty()) {
                out.push(((*key).to_owned(), l.code()));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locales_map_to_languages() {
        assert_eq!(Lang::from_locale("tr-TR"), Some(Lang::Tr));
        assert_eq!(upper_tr("Hizalama ışık"), "HİZALAMA IŞIK");
        assert_eq!(Lang::from_locale("pt_BR"), Some(Lang::Pt));
        assert_eq!(Lang::from_locale("zh-Hans-CN"), Some(Lang::Zh));
        assert_eq!(Lang::from_locale("xx"), None);
        assert_eq!(Lang::ALL.len(), 31);
        assert_eq!(Lang::from_locale("nn-NO"), Some(Lang::Nb));
        assert_eq!(Lang::from_locale("vi_VN"), Some(Lang::Vi));
    }

    #[test]
    fn every_text_is_translated_into_every_language() {
        let missing = missing();
        assert!(missing.is_empty(), "eksik çeviriler: {:?}", missing.iter().take(12).collect::<Vec<_>>());
    }

    #[test]
    fn placeholders_survive_translation() {
        for (key, row) in parse(TABLE) {
            let n = key.matches("{}").count();
            for (i, cell) in row.iter().enumerate() {
                assert_eq!(cell.matches("{}").count(), n, "{key} (sütun {i})");
            }
        }
    }
}
