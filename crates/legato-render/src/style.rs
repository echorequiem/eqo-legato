//! Görünüm ayarları: renkler, düşüş hızı, klavye oranları.

/// sRGB renk (0–255).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    /// `#RRGGBB` ya da `RRGGBB` biçimini çözer.
    #[must_use]
    pub fn from_hex(hex: &str) -> Option<Self> {
        let h = hex.trim().trim_start_matches('#');
        if h.len() != 6 || !h.is_ascii() {
            return None;
        }
        let byte = |i: usize| h.get(i..i + 2).and_then(|s| u8::from_str_radix(s, 16).ok());
        Some(Self(byte(0)?, byte(2)?, byte(4)?))
    }

    /// Doğrusal (linear) renk uzayına çevirir; GPU sRGB hedefe yazarken geri çevirir.
    #[must_use]
    pub fn to_linear(self) -> [f32; 4] {
        let f = |c: u8| {
            let c = f32::from(c) / 255.0;
            if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        };
        [f(self.0), f(self.1), f(self.2), 1.0]
    }
}

/// Arka plan görseli.
#[derive(Debug, Clone, PartialEq)]
pub struct BackgroundImage {
    pub path: std::path::PathBuf,
    /// Parlaklık çarpanı (notalar öne çıksın diye genelde 0.3–0.5).
    pub brightness: f32,
    /// Bulanıklık (1080p'ye göre piksel; 0 = yok).
    pub blur: f32,
    /// Video boyunca yavaş yakınlaşma miktarı (0 = sabit, 0.08 = %8).
    pub zoom: f32,
    /// Kenar karartması (0 = yok, 1 = güçlü).
    pub vignette: f32,
}

/// Başlık kartının yatay yerleşimi.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TitleAlign {
    #[default]
    Center,
    Left,
    Right,
}

/// Başlık kartının hazır şablonları. Her şablon yazı tipi ağırlığını, büyük/küçük harfi,
/// harf aralığını, süsleri ve renk dağılımını kendisi belirler; kullanıcı yalnızca metni yazar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TitleTemplate {
    /// İnce başlık, italik bağlaçlar, elmaslı süs çizgileri arasında opus, italik sanatçı.
    #[default]
    Classic,
    /// Aralıklı büyük harfli küçük opus üstte, ince italik başlık, kısa vurgu çizgisi.
    Elegant,
    /// Kalın büyük harfli başlık, kalın kısa vurgu çubuğu, altında sanatçı · opus.
    Modern,
    /// Konser afişi: ince çift çerçeve içinde aralıklı büyük harfli başlık.
    Concert,
    /// Sinema: çok ince, geniş aralıklı başlık; üstte ve altta uçları sönen ince şeritler.
    Cinema,
    /// Yalın: yanında ince vurgu çubuğu, ince başlık, soluk alt satırlar.
    Minimal,
    /// Rozet: kapsül içinde opus, yarı kalın başlık, italik sanatçı.
    Badge,
}

impl TitleTemplate {
    pub const ALL: [Self; 7] =
        [Self::Classic, Self::Elegant, Self::Modern, Self::Concert, Self::Cinema, Self::Minimal, Self::Badge];

    /// Proje dosyasında saklanan kimlik.
    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            Self::Classic => "klasik",
            Self::Elegant => "zarif",
            Self::Modern => "modern",
            Self::Concert => "konser",
            Self::Cinema => "sinema",
            Self::Minimal => "yalin",
            Self::Badge => "rozet",
        }
    }

    /// Türkçe adı (arayüz çevirir).
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Classic => "Klasik",
            Self::Elegant => "Zarif",
            Self::Modern => "Modern",
            Self::Concert => "Konser",
            Self::Cinema => "Sinema",
            Self::Minimal => "Yalın",
            Self::Badge => "Rozet",
        }
    }

    #[must_use]
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.id() == id.trim().to_lowercase())
    }
}

/// Videonun başındaki başlık kartı.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TitleCard {
    /// Eser adı (büyük). "of", "ve", "de" gibi bağlaçlar otomatik italik ve küçük yazılır.
    pub title: String,
    /// Opus / numara satırı ("Op. 2"); iki yanında süs çizgileri. Boşsa çizilmez.
    pub opus: String,
    /// En alt satır: besteci / sanatçı (italik).
    pub subtitle: String,
    pub align: TitleAlign,
    pub template: TitleTemplate,
}

impl TitleCard {
    /// Gösterilecek bir yazı var mı?
    #[must_use]
    pub fn is_visible(&self) -> bool {
        [&self.title, &self.opus, &self.subtitle].iter().any(|s| !s.trim().is_empty())
    }
}

/// Başlık girişinin zamanlaması (saniye). Başlık tek başına görünür, yukarı
/// kalkarak söner ve notalar ancak ondan sonra ekrana girer: ikisi asla üst üste gelmez.
pub const TITLE_FADE_IN: f64 = 0.8;
pub const TITLE_HOLD: f64 = 2.6;
pub const TITLE_FADE_OUT: f64 = 1.0;
/// Başlık tamamen söndükten sonra ilk notanın ekrana girmesine kadar bırakılan boşluk.
pub const TITLE_GAP: f64 = 0.5;

// Başlık en az 2,5 sn tek başına tam görünür (derleme zamanında denetlenir).
const _: () = assert!(TITLE_HOLD >= 2.5);

/// Doğrusal rengin tonunu koruyup en parlak kanalını 1'e getirir. Işıma, renk
/// ışık çarpanıyla eşiği aştığında oluştuğu için böylece koyu bir renk de
/// parlak bir renk kadar ışır. Siyaha yakın renkler beyaz ışığa döner (tonsuz).
#[must_use]
pub fn normalize_light(c: [f32; 4]) -> [f32; 4] {
    let m = c[0].max(c[1]).max(c[2]);
    if m < 0.002 {
        return [1.0, 1.0, 1.0, c[3]];
    }
    [c[0] / m, c[1] / m, c[2] / m, c[3]]
}

/// Başlık girişinin toplam süresi (başlık yoksa 0).
#[must_use]
pub fn title_intro(style: &Style) -> f64 {
    if style.title.as_ref().is_some_and(TitleCard::is_visible) {
        TITLE_FADE_IN + TITLE_HOLD + TITLE_FADE_OUT
    } else {
        0.0
    }
}

/// Vuruş noktalarından yükselen ışık tozu: binlerce ince zerre girdaplı bir akış
/// alanında süzülerek kıvrılan toz sütunları oluşturur; aralarından hızlı ışık
/// izleri (kuyrukluyıldızlar) fırlar.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sparks {
    /// Toz rengi; `None`: nota renginde.
    pub color: Option<Rgb>,
    /// Zerrelerin arasına serpiştirilen ikinci renk ve ışık izlerinin rengi;
    /// `None`: klavye çizgisinin rengi.
    pub accent: Option<Rgb>,
    /// Basılı nota başına saniyedeki toz zerresi.
    pub rate: f32,
    /// Vuruş anında bir kerede saçılan toz zerresi.
    pub burst: u32,
    /// Toz zerresinin ortalama ömrü (saniye).
    pub life: f32,
    /// Zerre yarıçapı (1080p'de piksel; çözünürlükle ölçeklenir).
    pub size: f32,
    /// Yükselme hızı (ekran yüksekliği / saniye).
    pub rise: f32,
    /// Girdap (akış alanı) şiddeti: 0 = düz yükselme.
    pub turbulence: f32,
    /// Vuruş anında fırlayan ışık izi sayısı.
    pub streaks: u32,
    /// Nota tutulurken saniyedeki ışık izi.
    pub streak_rate: f32,
    /// Işık izinin uzunluğu çarpanı.
    pub trail: f32,
    /// Seçili parçacık efektleri (birden çok efekt birlikte seçilebilir).
    pub effects: Effects,
    /// Vuruş anında çizgi üzerinde genişleyip sönen ince ışık halkası.
    pub ring: bool,
}

/// Vuruş efektinin karakteri.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ParticleEffect {
    /// Kıvrılarak yükselen ince ışık tozu sütunları ve ışık izleri.
    #[default]
    Dust,
    /// Havai fişek gibi dört yana saçılıp yerçekimiyle kavis çizen kıvılcımlar ve düşen korlar.
    Sparks,
    /// Yavaşça süzülen, yumuşak kenarlı büyük ışık diskleri (bokeh).
    Bokeh,
    /// Titreşerek yükselen dört kollu yıldız parıltıları.
    Stars,
    /// Yalpalayarak yükselen, parlak kenarlı saydam kabarcıklar.
    Bubbles,
    /// Dönerek ve takla atarak süzülen ışık yaprakları.
    Petals,
}

impl ParticleEffect {
    pub const ALL: [Self; 6] = [Self::Dust, Self::Sparks, Self::Bokeh, Self::Stars, Self::Bubbles, Self::Petals];

    fn bit(self) -> u8 {
        match self {
            Self::Dust => 1,
            Self::Sparks => 2,
            Self::Bokeh => 4,
            Self::Stars => 8,
            Self::Bubbles => 16,
            Self::Petals => 32,
        }
    }

    /// Kalıcı kimlik (proje dosyası, komut satırı).
    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            Self::Dust => "toz",
            Self::Sparks => "kivilcim",
            Self::Bokeh => "bokeh",
            Self::Stars => "yildiz",
            Self::Bubbles => "kabarcik",
            Self::Petals => "yaprak",
        }
    }

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Dust => "Toz",
            Self::Sparks => "Kıvılcım",
            Self::Bokeh => "Bokeh",
            Self::Stars => "Yıldız",
            Self::Bubbles => "Kabarcık",
            Self::Petals => "Yaprak",
        }
    }

    #[must_use]
    pub fn from_id(id: &str) -> Option<Self> {
        let id = id.trim().to_lowercase().replace(['ı', 'İ'], "i").replace('ş', "s");
        Self::ALL.into_iter().find(|e| e.id() == id)
    }
}

/// Seçili parçacık efektlerinin kümesi: efektler birlikte seçilip harmanlanabilir
/// (ör. toz + kıvılcım). Boş küme yoktur; en az bir efekt seçili kalır.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Effects(u8);

impl Default for Effects {
    fn default() -> Self {
        Self::only(ParticleEffect::Dust)
    }
}

impl Effects {
    /// Bütün efektler.
    pub const ALL: Self = Self(63);

    #[must_use]
    pub fn only(e: ParticleEffect) -> Self {
        Self(e.bit())
    }

    #[must_use]
    pub fn contains(self, e: ParticleEffect) -> bool {
        self.0 & e.bit() != 0
    }

    /// Efekti ekler ya da çıkarır; son seçili efekt çıkarılamaz. Değiştiyse `true`.
    pub fn toggle(&mut self, e: ParticleEffect) -> bool {
        let next = self.0 ^ e.bit();
        if next == 0 {
            return false;
        }
        self.0 = next;
        true
    }

    /// Seçili efektler (sabit sırada).
    pub fn iter(self) -> impl Iterator<Item = ParticleEffect> {
        ParticleEffect::ALL.into_iter().filter(move |e| self.contains(*e))
    }

    #[must_use]
    pub fn count(self) -> u32 {
        self.0.count_ones()
    }

    /// Kalıcı kimlik: "toz", "toz,kivilcim" … (proje dosyası, komut satırı).
    #[must_use]
    pub fn ids(self) -> String {
        self.iter().map(ParticleEffect::id).collect::<Vec<_>>().join(",")
    }

    /// "toz,kivilcim" ya da "toz+yildiz"; "karisik" / "hepsi": hepsi birden.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let mut bits = 0;
        for part in text.split([',', '+', ' ']).filter(|p| !p.trim().is_empty()) {
            let key = part.trim().to_lowercase().replace(['ı', 'İ'], "i").replace('ş', "s");
            if key == "karisik" || key == "hepsi" || key == "all" {
                bits |= Self::ALL.0;
            } else {
                bits |= ParticleEffect::from_id(&key)?.bit();
            }
        }
        (bits != 0).then_some(Self(bits))
    }
}

impl Default for Sparks {
    fn default() -> Self {
        Self {
            color: None,
            accent: None,
            rate: 320.0,
            burst: 110,
            life: 2.3,
            size: 0.65,
            rise: 0.16,
            turbulence: 1.0,
            streaks: 2,
            streak_rate: 0.9,
            trail: 1.0,
            effects: Effects::default(),
            ring: false,
        }
    }
}

/// Videonun başında, eser zamanı 0'dan önceki süre (saniye): başlık girişi +
/// boşluk + ilk notanın ekranın tepesinden klavyeye inme süresi. Eser zamanı 0'daki
/// nota ekrana ancak başlık tamamen söndükten [`TITLE_GAP`] saniye sonra girer.
#[must_use]
pub fn lead_in(style: &Style) -> f64 {
    f64::from(style.lookahead) + TITLE_GAP + title_intro(style)
}

/// Bir videonun görünümü.
#[derive(Debug, Clone, PartialEq)]
pub struct Style {
    /// Arka plan rengi.
    pub background: Rgb,
    /// Porte / el renkleri: MusicXML'de porte 1 (sağ el) = 0, porte 2 (sol el) = 1;
    /// MIDI'de iz numarasına göre sırayla kullanılır.
    pub hand_colors: Vec<Rgb>,
    /// Bir notanın ekranın üstünden klavyeye inme süresi (saniye). Büyüdükçe notalar yavaşlar.
    pub lookahead: f32,
    /// Klavye yüksekliği / beyaz tuş genişliği.
    pub key_aspect: f32,
    /// Klavyenin ekran yüksekliğine oranı için üst sınır.
    pub max_keyboard_fraction: f32,
    /// Işıma (bloom) şiddeti; 0 kapatır.
    pub bloom: f32,
    /// Notaların ışık yayma çarpanı (1'in üstü ışıma üretir).
    pub note_emission: f32,
    /// Basılı tuşların ışık yayma çarpanı.
    pub key_emission: f32,
    /// Klavyenin üst kenarındaki parlak çizginin rengi; `None` ise çizilmez.
    pub line_color: Option<Rgb>,
    /// Notanın içinin beyaza yakınlığı (0 = düz renk, 1 = beyaz-sıcak iç, renk yalnızca kenarda).
    pub note_core: f32,
    /// Notanın çevresindeki dar ışık halesi (0 = yok).
    pub note_glow: f32,
    /// Nota köşe yuvarlaklığı (genişliğe oran; 0.5 = tam yuvarlak uçlar).
    pub note_roundness: f32,
    /// Nota genişliği (beyaz tuş genişliğine oran).
    pub note_width: f32,
    /// Klavye üstündeki ışık buğusu (0 = yok).
    pub haze: f32,
    /// Beyaz tuşlarda oktav adları (C1–C8).
    pub key_labels: bool,
    /// Klavyede gösterilen tuşlar (tam piyano ya da yalnızca çalınanlar).
    pub key_range: KeyRange,
    /// 3B görünümün derinliği: 0 = düz (2B); büyüdükçe nota yolu uzağa doğru daha çok eğilir.
    pub perspective: f32,
    /// Kıvılcımlar; `None` ise kapalı.
    pub sparks: Option<Sparks>,
    /// Arka plan görseli; `None` ise düz `background` rengi.
    pub background_image: Option<BackgroundImage>,
    /// Başlık kartı; `None` ise gösterilmez.
    pub title: Option<TitleCard>,
}

/// Klavyede hangi tuşların gösterileceği.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum KeyRange {
    /// 88 tuşun hepsi.
    #[default]
    Full,
    /// Yalnızca eserde çalınan tuşlar (iki yanda birer tuş payla): kullanılmayan tuşlar
    /// yer kaplamaz, kalan tuşlar ve notalar genişler.
    Played,
    /// Geniş videolarda tam klavye, dar videolarda (genişlik < 1,5 × yükseklik) çalınan tuşlar.
    Auto,
}

impl KeyRange {
    pub const ALL: [Self; 3] = [Self::Auto, Self::Full, Self::Played];

    /// Proje dosyasında ve komut satırında kullanılan ad.
    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            Self::Full => "tam",
            Self::Played => "calinan",
            Self::Auto => "otomatik",
        }
    }

    #[must_use]
    pub fn from_id(id: &str) -> Option<Self> {
        match id.trim().to_lowercase().as_str() {
            "tam" | "full" | "88" => Some(Self::Full),
            "calinan" | "çalınan" | "played" | "used" => Some(Self::Played),
            "otomatik" | "auto" => Some(Self::Auto),
            _ => None,
        }
    }

    /// Bu boyuttaki videoda yalnızca çalınan tuşlar mı gösterilir?
    #[must_use]
    pub fn fits_played(self, width: u32, height: u32) -> bool {
        match self {
            Self::Full => false,
            Self::Played => true,
            Self::Auto => u64::from(width) * 2 < u64::from(height) * 3,
        }
    }
}

impl Default for Style {
    fn default() -> Self {
        Self {
            background: Rgb(0x0B, 0x0C, 0x0F),
            // Turkuaz (sağ el) ve mor (sol el).
            hand_colors: vec![Rgb(0x52, 0xE6, 0xEA), Rgb(0xA0, 0x4D, 0xF5)],
            lookahead: 3.0,
            key_aspect: 6.2,
            max_keyboard_fraction: 0.22,
            bloom: 0.32,
            note_emission: 1.6,
            key_emission: 1.4,
            // Mavi-mor: çekirdeği beyaz yanar, halesi bu renktedir.
            line_color: Some(Rgb(0xB4, 0x9C, 0xFF)),
            note_core: 0.55,
            note_glow: 0.9,
            note_roundness: 0.3,
            note_width: 0.8,
            haze: 0.3,
            key_labels: true,
            key_range: KeyRange::Full,
            perspective: 0.0,
            sparks: Some(Sparks::default()),
            background_image: None,
            title: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_parsing() {
        assert_eq!(Rgb::from_hex("#48FCFC"), Some(Rgb(0x48, 0xFC, 0xFC)));
        assert_eq!(Rgb::from_hex("9a15ee"), Some(Rgb(0x9A, 0x15, 0xEE)));
        assert_eq!(Rgb::from_hex("#12345"), None);
        assert_eq!(Rgb::from_hex("#ğğğğğğ"), None);
    }

    #[test]
    fn title_never_overlaps_notes() {
        for lookahead in [1.0_f32, 3.0, 8.0] {
            let style = Style {
                lookahead,
                title: Some(TitleCard { title: "Out of Time".into(), ..TitleCard::default() }),
                ..Style::default()
            };
            let start = -lead_in(&style);
            let title_gone = start + TITLE_FADE_IN + TITLE_HOLD + TITLE_FADE_OUT;
            // Eser zamanı 0'daki (en erken) nota ekranın tepesine t = -lookahead anında girer.
            let first_note_visible = -f64::from(lookahead);
            assert!(title_gone + TITLE_GAP <= first_note_visible + 1e-9, "lookahead {lookahead}");
        }
        // Başlık yoksa giriş süresi eklenmez.
        assert!((lead_in(&Style::default()) - (3.0 + TITLE_GAP)).abs() < 1e-9);
    }

    #[test]
    fn dark_colors_still_glow() {
        // Koyu mor ile parlak mor aynı ışık seviyesine gelir; ton korunur.
        let dark = normalize_light(Rgb(0x30, 0x05, 0x50).to_linear());
        let bright = normalize_light(Rgb(0x9A, 0x15, 0xEE).to_linear());
        assert!((dark[2] - 1.0).abs() < 1e-6 && (bright[2] - 1.0).abs() < 1e-6);
        assert!(dark[0] < dark[2] && dark[1] < dark[0]);
        // Siyah: tonsuz beyaz ışık (bölme hatası yok).
        assert_eq!(normalize_light([0.0, 0.0, 0.0, 1.0]), [1.0, 1.0, 1.0, 1.0]);
    }

    #[test]
    fn linear_conversion_endpoints() {
        let w = Rgb(255, 255, 255).to_linear();
        let b = Rgb(0, 0, 0).to_linear();
        assert!((w[0] - 1.0).abs() < 1e-6 && b[0].abs() < 1e-6);
    }
}
