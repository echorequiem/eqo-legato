//! Kullanıcı ayarları ve bunlardan üretilen görünüm (`Style`).
//! Önizleme ve video çıktısı aynı `Style`'ı kullanır: ne görülüyorsa o üretilir.

use std::path::PathBuf;

use legato_export::{AudioTrack, VideoFormat, VideoSettings};
use legato_import::Song;
use legato_render::Style;
use legato_render::style::{
    BackgroundImage, Effects, KeyRange, ParticleEffect, Rgb, Sparks, TitleAlign, TitleCard, TitleTemplate,
};
use serde::{Deserialize, Serialize};

/// Çözünürlük ön ayarları (kısa kenar).
pub const RESOLUTIONS: &[(&str, u32)] = &[("720p", 720), ("1080p", 1080), ("1440p", 1440), ("4K", 2160)];
pub const FRAME_RATES: &[u32] = &[24, 25, 30, 50, 60, 120];

/// Videonun en/boy oranı. Her tam boy oranın bir de "yarım boy" eşi vardır: genişlik
/// aynı, yükseklik yarısı; iki yarım boy video alt alta konunca tam boy oranı verir.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Aspect {
    /// 16:9
    Landscape,
    /// 9:16
    Portrait,
    /// 1:1
    Square,
    /// 4:3
    Classic,
    /// 4:5
    Social,
    /// 32:9 (16:9'un yarısı)
    LandscapeHalf,
    /// 9:8 (9:16'nın yarısı)
    PortraitHalf,
    /// 2:1 (karenin yarısı)
    Wide,
    /// 8:3 (4:3'ün yarısı)
    ClassicHalf,
    /// 8:5 (4:5'in yarısı)
    SocialHalf,
}

impl Aspect {
    /// Tam boy oranlar.
    pub const FULL: [Self; 5] = [Self::Landscape, Self::Portrait, Self::Square, Self::Classic, Self::Social];
    /// Yarım boy oranlar (`FULL` ile aynı sırada).
    pub const HALF: [Self; 5] =
        [Self::LandscapeHalf, Self::PortraitHalf, Self::Wide, Self::ClassicHalf, Self::SocialHalf];
    pub const ALL: [Self; 10] = [
        Self::Landscape,
        Self::Portrait,
        Self::Square,
        Self::Classic,
        Self::Social,
        Self::LandscapeHalf,
        Self::PortraitHalf,
        Self::Wide,
        Self::ClassicHalf,
        Self::SocialHalf,
    ];

    /// Kısa gösterim ("16:9").
    pub fn ratio(self) -> &'static str {
        match self {
            Self::Landscape => "16:9",
            Self::Portrait => "9:16",
            Self::Square => "1:1",
            Self::Classic => "4:3",
            Self::Social => "4:5",
            Self::LandscapeHalf => "32:9",
            Self::PortraitHalf => "9:8",
            Self::Wide => "2:1",
            Self::ClassicHalf => "8:3",
            Self::SocialHalf => "8:5",
        }
    }

    /// Yarım boy mu?
    pub fn is_half(self) -> bool {
        Self::HALF.contains(&self)
    }

    /// Tam boy eşinin oranı (genişlik, yükseklik).
    fn full_ratio(self) -> (u32, u32) {
        match self {
            Self::Landscape | Self::LandscapeHalf => (16, 9),
            Self::Portrait | Self::PortraitHalf => (9, 16),
            Self::Square | Self::Wide => (1, 1),
            Self::Classic | Self::ClassicHalf => (4, 3),
            Self::Social | Self::SocialHalf => (4, 5),
        }
    }

    /// Piksel boyutu; `short`: tam boy eşinin kısa kenarı (720, 1080, …). Kenarlar çifttir
    /// (video kodlayıcıları tek sayıyı kabul etmez).
    pub fn size(self, short: u32) -> (u32, u32) {
        let even = |x: u32| x.div_ceil(2) * 2;
        let (a, b) = self.full_ratio();
        let (w, h) = if a >= b { (even(short * a / b), short) } else { (short, even(short * b / a)) };
        if self.is_half() { (w, even(h / 2)) } else { (w, h) }
    }

    /// "16:9", "4:5", "32:9" … ya da "yatay", "dikey", "kare", "yarim".
    pub fn from_id(id: &str) -> Option<Self> {
        let id = id.trim().to_lowercase();
        if let Some(a) = Self::ALL.into_iter().find(|a| a.ratio() == id) {
            return Some(a);
        }
        match id.as_str() {
            "yatay" | "landscape" => Some(Self::Landscape),
            "dikey" | "portrait" => Some(Self::Portrait),
            "kare" | "square" => Some(Self::Square),
            "10:5" | "yarim" | "yarım" | "wide" => Some(Self::Wide),
            _ => None,
        }
    }
}

/// Başlık kartının yatay hizası.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TextAlign {
    Left,
    #[default]
    Center,
    Right,
}

/// Bütün ayarlar. Proje dosyasına olduğu gibi yazılır; eksik alanlar
/// varsayılan değeri alır (eski proje dosyaları yeni sürümde de açılır).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Son uygulanan hazır tema (yalnızca bilgi; ayarlar sonradan değiştirilebilir).
    pub theme: String,
    // Görünüm
    pub speed: f32,
    pub right_hand: [u8; 3],
    pub left_hand: [u8; 3],
    pub bloom: f32,
    /// Notanın içinin beyazlığı (0–1).
    pub note_core: f32,
    /// Notanın çevresindeki dar ışık halesi (0 = yok).
    pub note_glow: f32,
    /// Nota genişliği (beyaz tuşa oran).
    pub note_width: f32,
    /// Nota köşe yuvarlaklığı (0–0.5).
    pub note_roundness: f32,
    /// Klavye çizgisi ve buğu rengi.
    pub line_color: [u8; 3],
    pub haze: f32,
    // Kıvılcımlar
    pub sparks: bool,
    /// `None`: nota renginde.
    pub spark_color: Option<[u8; 3]>,
    /// Miktar çarpanı (1 = varsayılan).
    pub spark_amount: f32,
    /// Boyut çarpanı (1 = varsayılan).
    pub spark_size: f32,
    /// Girdap (akış) şiddeti (1 = varsayılan, 0 = düz yükselme).
    pub spark_turbulence: f32,
    /// Tozun arasına serpiştirilen ikinci renk; `None`: klavye çizgisinin rengi.
    pub spark_accent: Option<[u8; 3]>,
    /// Işık izleri (kuyrukluyıldızlar) çarpanı (0 = yok).
    pub spark_streaks: f32,
    /// Parçacık efekti (bkz. `ParticleEffect::id`).
    pub spark_effect: String,
    /// Vuruşta çizgi üzerinde genişleyen ışık halkası.
    pub spark_ring: bool,
    /// Görsel yokken (ya da görselin altında) zemin rengi.
    pub background_color: [u8; 3],
    /// Beyaz tuşlarda oktav adları (C1–C8).
    pub key_labels: bool,
    /// Klavyede gösterilen tuşlar: "otomatik", "tam" ya da "calinan" (bkz. `KeyRange::id`).
    pub key_range: String,
    /// 3B görünüm: nota yolu perspektifle uzağa doğru eğilir.
    pub view_3d: bool,
    /// 3B görünümün derinliği (0,4–3).
    pub depth_3d: f32,
    // Başlık
    pub show_title: bool,
    pub title: String,
    pub opus: String,
    pub subtitle: String,
    /// Başlık kartının hizası.
    pub title_align: TextAlign,
    /// Başlık kartı şablonu (bkz. `TitleTemplate::id`).
    pub title_template: String,
    /// Eski proje dosyaları için ("sola hizala" kutusu); yalnızca okunur.
    #[serde(skip_serializing)]
    pub title_left: bool,
    // Arka plan
    pub background: Option<PathBuf>,
    pub bg_brightness: f32,
    pub bg_blur: f32,
    pub bg_zoom: f32,
    pub bg_vignette: f32,
    // Video
    pub resolution: usize,
    pub aspect: Aspect,
    pub fps: u32,
    /// Video dosyası biçimi (bkz. `VideoFormat::id`).
    pub format: String,
    // Ses
    pub audio: Option<PathBuf>,
    /// Sesin başlangıcının eser zamanındaki yeri (saniye); bkz. `AudioTrack::offset`.
    pub audio_offset: f64,
    pub audio_volume: f32,
    /// Ses son notadan uzunsa videoyu ses bitene kadar uzat.
    pub extend_to_audio: bool,
}

impl Default for Settings {
    fn default() -> Self {
        let style = Style::default();
        let mut s = Self {
            theme: String::new(),
            speed: style.lookahead,
            right_hand: [255; 3],
            left_hand: [255; 3],
            bloom: style.bloom,
            note_core: style.note_core,
            note_glow: style.note_glow,
            note_width: style.note_width,
            note_roundness: style.note_roundness,
            line_color: [255; 3],
            haze: style.haze,
            sparks: true,
            spark_color: None,
            spark_amount: 1.0,
            spark_size: 1.0,
            spark_turbulence: 1.0,
            spark_accent: None,
            spark_streaks: 1.0,
            spark_effect: Effects::default().ids(),
            spark_ring: false,
            background_color: {
                let b = style.background;
                [b.0, b.1, b.2]
            },
            key_labels: true,
            key_range: KeyRange::Auto.id().to_owned(),
            view_3d: false,
            depth_3d: 1.6,
            show_title: true,
            title: String::new(),
            opus: String::new(),
            subtitle: String::new(),
            title_align: TextAlign::Center,
            title_template: TitleTemplate::default().id().to_owned(),
            title_left: false,
            background: None,
            bg_brightness: 0.45,
            bg_blur: 4.0,
            bg_zoom: 0.06,
            bg_vignette: 0.35,
            resolution: 1,
            aspect: Aspect::Landscape,
            fps: 60,
            format: VideoFormat::default().id().to_owned(),
            audio: None,
            audio_offset: 0.0,
            audio_volume: 1.0,
            extend_to_audio: true,
        };
        s.apply_theme(Theme::EqoNeon);
        s
    }
}

/// Hazır görünüm temaları. Yalnızca renk ve ışık ayarlarını değiştirir; başlık
/// yazısı, arka plan görseli, ses ve video ayarlarına dokunmaz.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Theme {
    EqoNeon,
    KizilSahne,
    AltinIsik,
    BuzMavisi,
    PembeRuya,
}

impl Theme {
    pub const ALL: [Self; 5] = [Self::EqoNeon, Self::KizilSahne, Self::AltinIsik, Self::BuzMavisi, Self::PembeRuya];

    pub fn label(self) -> &'static str {
        match self {
            Self::EqoNeon => "Eqo Neon",
            Self::KizilSahne => "Kızıl Sahne",
            Self::AltinIsik => "Altın Işık",
            Self::BuzMavisi => "Buz Mavisi",
            Self::PembeRuya => "Pembe Rüya",
        }
    }

    /// Adı (Türkçe ya da ASCII yazımıyla, büyük/küçük harf duyarsız) temaya çevirir.
    pub fn from_name(name: &str) -> Option<Self> {
        let fold = |s: &str| {
            s.to_lowercase()
                .replace(['ı', 'i'], "i")
                .replace('ş', "s")
                .replace('ğ', "g")
                .replace('ü', "u")
                .replace('ö', "o")
                .replace('ç', "c")
                .replace([' ', '-', '_'], "")
        };
        let wanted = fold(name);
        Self::ALL.into_iter().find(|t| fold(t.label()) == wanted)
    }
}

/// Bir temanın belirlediği görünüm değerleri.
struct ThemeLook {
    right_hand: [u8; 3],
    left_hand: [u8; 3],
    line: [u8; 3],
    /// Parçacık efektleri: her tema kendi karakterine uygun efektle gelir.
    effects: Effects,
}

/// Bütün temaların ortak görünüm değerleri: ince, yumuşak notalar ve ölçülü ışık.
/// Temalar yalnızca renklerde ve parçacık efektinde ayrılır.
mod look {
    /// Notanın ekranın tepesinden klavyeye inme süresi (sn).
    pub const SPEED: f32 = 2.7;
    pub const CORE: f32 = 0.05;
    pub const GLOW: f32 = 0.05;
    pub const WIDTH: f32 = 0.8;
    /// %70 (kaydırıcıda ayarın iki katı gösterilir).
    pub const ROUNDNESS: f32 = 0.35;
    pub const HAZE: f32 = 0.1;
    pub const BLOOM: f32 = 0.2;
    /// Parçacık yoğunluğu: yarı.
    pub const AMOUNT: f32 = 0.5;
    pub const SPARK_SIZE: f32 = 1.5;
    pub const TURBULENCE: f32 = 1.0;
    pub const STREAKS: f32 = 1.0;
}

impl Theme {
    /// Temalar ölçülü tutulur: ışık (bloom) notaları yıkamaz, parçacıklar sahneyi örtmez.
    /// İki elin rengi birbirinden ayırt edilir ama aynı renk ailesindedir.
    fn look(self) -> ThemeLook {
        match self {
            // Marka: camgöbeği ve Studio moru, lavanta çizgi, ince ışık tozu.
            Self::EqoNeon => ThemeLook {
                right_hand: [0x52, 0xE6, 0xEA],
                left_hand: [0xA0, 0x4D, 0xF5],
                line: [0xB4, 0x9C, 0xFF],
                effects: Effects::only(ParticleEffect::Dust),
            },
            // Sahne ışığı: koyu kırmızı ve kehribar, sıcak beyaz çizgi, seyrek kıvılcımlar.
            Self::KizilSahne => ThemeLook {
                right_hand: [0xF0, 0x3E, 0x3E],
                left_hand: [0xFF, 0x8A, 0x3D],
                line: [0xFF, 0xDD, 0xC2],
                effects: Effects::only(ParticleEffect::Sparks),
            },
            // Altın: bal ve amber notalar, açık altın çizgi, yumuşak bokeh.
            Self::AltinIsik => ThemeLook {
                right_hand: [0xF6, 0xC4, 0x5A],
                left_hand: [0xE0, 0x93, 0x3A],
                line: [0xFF, 0xE6, 0xB0],
                effects: Effects::only(ParticleEffect::Bokeh),
            },
            // Buz: açık gök mavisi ve kobalt, beyaza yakın çizgi, küçük yıldızlar.
            Self::BuzMavisi => ThemeLook {
                right_hand: [0x8C, 0xE0, 0xFF],
                left_hand: [0x4F, 0x7E, 0xFF],
                line: [0xDC, 0xF4, 0xFF],
                effects: Effects::only(ParticleEffect::Stars),
            },
            // Pastel: pembe ve lavanta, pembe-beyaz çizgi, karışık ince efektler.
            Self::PembeRuya => ThemeLook {
                right_hand: [0xFF, 0x92, 0xD6],
                left_hand: [0xB7, 0x8D, 0xFF],
                line: [0xFF, 0xE2, 0xF4],
                effects: Effects::ALL,
            },
        }
    }
}

impl Settings {
    /// Temanın belirlediği görünüm değerleri iki ayarda da aynı mı? (Biri elle
    /// değiştirildiyse tema adı "Özel" olur.)
    pub fn same_theme_look(&self, o: &Self) -> bool {
        self.right_hand == o.right_hand
            && self.left_hand == o.left_hand
            && self.line_color == o.line_color
            && self.spark_color == o.spark_color
            && self.spark_accent == o.spark_accent
            && self.speed == o.speed
            && self.note_core == o.note_core
            && self.note_glow == o.note_glow
            && self.note_width == o.note_width
            && self.note_roundness == o.note_roundness
            && self.haze == o.haze
            && self.bloom == o.bloom
            && self.spark_effect == o.spark_effect
            && self.spark_amount == o.spark_amount
            && self.spark_size == o.spark_size
            && self.spark_turbulence == o.spark_turbulence
            && self.spark_streaks == o.spark_streaks
            && self.spark_ring == o.spark_ring
    }

    /// Hazır temayı uygular.
    pub fn apply_theme(&mut self, theme: Theme) {
        let l = theme.look();
        self.theme = theme.label().to_owned();
        self.right_hand = l.right_hand;
        self.left_hand = l.left_hand;
        self.line_color = l.line;
        self.spark_color = None;
        self.spark_accent = None;
        self.speed = look::SPEED;
        self.note_core = look::CORE;
        self.note_glow = look::GLOW;
        self.note_width = look::WIDTH;
        self.note_roundness = look::ROUNDNESS;
        self.haze = look::HAZE;
        self.bloom = look::BLOOM;
        self.spark_effect = l.effects.ids();
        self.spark_amount = look::AMOUNT;
        self.spark_size = look::SPARK_SIZE;
        self.spark_turbulence = look::TURBULENCE;
        self.spark_streaks = look::STREAKS;
        self.spark_ring = false;
        self.sparks = true;
    }
}

impl Settings {
    /// Videonun ses parçası (ses seçilmemişse `None`).
    pub fn audio_track(&self) -> Option<AudioTrack> {
        self.audio.clone().map(|path| AudioTrack {
            path,
            offset: self.audio_offset,
            volume: self.audio_volume.max(0.0),
            extend_video: self.extend_to_audio,
        })
    }

    /// Bu ayarlarla `output` dosyasına video üretmek için ayarlar.
    /// Seçili video dosyası biçimi.
    pub fn video_format(&self) -> VideoFormat {
        VideoFormat::from_id(&self.format).unwrap_or_default()
    }

    pub fn video_settings(&self, output: PathBuf, tail: f64) -> VideoSettings {
        let (width, height) = self.video_size();
        VideoSettings {
            width,
            height,
            fps: self.fps,
            output,
            format: self.video_format(),
            encoder: None,
            tail,
            max_seconds: None,
            encode: true,
            audio: self.audio_track(),
        }
    }

    /// Yeni bir eser açıldığında başlık alanlarını dosyadan doldurur.
    pub fn adopt_song(&mut self, song: &Song) {
        self.title = song.title.clone().unwrap_or_default();
        self.subtitle = song.composer.clone().unwrap_or_default();
    }

    /// Video çözünürlüğü (çift sayılar).
    pub fn video_size(&self) -> (u32, u32) {
        let short = RESOLUTIONS.get(self.resolution).map_or(1080, |r| r.1);
        self.aspect.size(short)
    }

    /// Klavye aralığı ayarı (tanınmayan değer: otomatik).
    pub fn key_range(&self) -> KeyRange {
        KeyRange::from_id(&self.key_range).unwrap_or(KeyRange::Auto)
    }

    pub fn style(&self) -> Style {
        let rgb = |c: [u8; 3]| Rgb(c[0], c[1], c[2]);
        let defaults = Sparks::default();
        let amount = self.spark_amount.clamp(0.0, 4.0);
        Style {
            lookahead: self.speed,
            background: rgb(self.background_color),
            perspective: if self.view_3d { self.depth_3d.clamp(0.2, 4.0) } else { 0.0 },
            hand_colors: vec![rgb(self.right_hand), rgb(self.left_hand)],
            bloom: self.bloom,
            note_core: self.note_core,
            note_glow: self.note_glow,
            note_width: self.note_width,
            note_roundness: self.note_roundness,
            line_color: Some(rgb(self.line_color)),
            haze: self.haze,
            key_labels: self.key_labels,
            key_range: self.key_range(),
            sparks: (self.sparks && amount > 0.0).then(|| Sparks {
                color: self.spark_color.map(rgb),
                rate: defaults.rate * amount,
                burst: (defaults.burst as f32 * amount).round() as u32,
                size: defaults.size * self.spark_size.clamp(0.1, 4.0),
                turbulence: self.spark_turbulence.clamp(0.0, 4.0),
                accent: self.spark_accent.map(rgb),
                streaks: (defaults.streaks as f32 * self.spark_streaks.clamp(0.0, 4.0)).round() as u32,
                streak_rate: defaults.streak_rate * self.spark_streaks.clamp(0.0, 4.0),
                effects: Effects::parse(&self.spark_effect).unwrap_or_default(),
                ring: self.spark_ring,
                ..defaults
            }),
            background_image: self.background.clone().map(|path| BackgroundImage {
                path,
                brightness: self.bg_brightness,
                blur: self.bg_blur,
                zoom: self.bg_zoom,
                vignette: self.bg_vignette,
            }),
            title: self.show_title.then(|| TitleCard {
                title: self.title.clone(),
                opus: self.opus.clone(),
                subtitle: self.subtitle.clone(),
                align: match (self.title_align, self.title_left) {
                    (TextAlign::Left, _) | (TextAlign::Center, true) => TitleAlign::Left,
                    (TextAlign::Right, _) => TitleAlign::Right,
                    (TextAlign::Center, false) => TitleAlign::Center,
                },
                template: TitleTemplate::from_id(&self.title_template).unwrap_or_default(),
            }),
            ..Style::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_are_even_and_oriented() {
        let mut s = Settings::default();
        assert_eq!(s.video_size(), (1920, 1080));
        s.aspect = Aspect::Portrait;
        s.resolution = 3;
        assert_eq!(s.video_size(), (2160, 3840));
        s.aspect = Aspect::Square;
        s.resolution = 0;
        assert_eq!(s.video_size(), (720, 720));
        s.aspect = Aspect::Wide;
        s.resolution = 1;
        assert_eq!(s.video_size(), (1080, 540));
        // Yarım boylar: genişlik aynı, yükseklik yarısı.
        for (full, half) in Aspect::FULL.into_iter().zip(Aspect::HALF) {
            for r in 0..RESOLUTIONS.len() {
                s.resolution = r;
                s.aspect = full;
                let (fw, fh) = s.video_size();
                s.aspect = half;
                let (hw, hh) = s.video_size();
                assert!(fw % 2 == 0 && fh % 2 == 0 && hw % 2 == 0 && hh % 2 == 0);
                assert_eq!(fw, hw);
                assert!((i64::from(hh) * 2 - i64::from(fh)).abs() <= 2, "{full:?} {fh} / {half:?} {hh}");
            }
        }
        s.resolution = 1;
        s.aspect = Aspect::Social;
        assert_eq!(s.video_size(), (1080, 1350));
        s.aspect = Aspect::ClassicHalf;
        assert_eq!(s.video_size(), (1440, 540));
        for a in Aspect::ALL {
            assert_eq!(Aspect::from_id(a.ratio()), Some(a));
        }
        for r in 0..RESOLUTIONS.len() {
            s.resolution = r;
            s.aspect = Aspect::Landscape;
            let (w, h) = s.video_size();
            assert!(w % 2 == 0 && h % 2 == 0);
        }
    }

    #[test]
    fn style_reflects_settings() {
        let s = Settings { show_title: false, bloom: 0.0, ..Settings::default() };
        let style = s.style();
        assert!(style.title.is_none());
        assert!(style.bloom.abs() < f32::EPSILON);
        assert_eq!(style.hand_colors.len(), 2);
    }

    #[test]
    fn themes_change_look_but_not_content() {
        let mut s = Settings {
            title: "Waltz".into(),
            background: Some(PathBuf::from("kapak.jpg")),
            fps: 120,
            ..Settings::default()
        };
        s.apply_theme(Theme::AltinIsik);
        assert_eq!(s.theme, "Altın Işık");
        assert_eq!(s.spark_color, None);
        assert_eq!(s.spark_effect, "bokeh");
        assert_eq!((s.spark_amount, s.spark_size, s.speed), (0.5, 1.5, 2.7));
        s.apply_theme(Theme::PembeRuya);
        assert_eq!(s.spark_effect, "toz,kivilcim,bokeh,yildiz,kabarcik,yaprak");
        assert_eq!((s.title.as_str(), s.fps), ("Waltz", 120));
        assert!(s.background.is_some());
    }

    #[test]
    fn theme_names_are_forgiving() {
        assert_eq!(Theme::from_name("kizil-sahne"), Some(Theme::KizilSahne));
        assert_eq!(Theme::from_name("ALTIN IŞIK"), Some(Theme::AltinIsik));
        assert_eq!(Theme::from_name("altin_isik"), Some(Theme::AltinIsik));
        assert_eq!(Theme::from_name("yok"), None);
        for t in Theme::ALL {
            assert_eq!(Theme::from_name(t.label()), Some(t));
        }
    }

    #[test]
    fn zero_spark_amount_disables_sparks() {
        let s = Settings { spark_amount: 0.0, ..Settings::default() };
        assert!(s.style().sparks.is_none());
        assert!(Settings::default().style().sparks.is_some());
    }
}
