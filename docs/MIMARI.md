# Eqo Legato · Mimari

Bu belge kodu okumaya başlayacak biri (insan ya da yapay zekâ) için yazıldı: hangi parça ne yapar,
veri nereden nereye akar ve hangi kurallara uyulur.

## Temel fikir: önizleme ve video çıktısı ayrı yollardır

```
                    ┌──────────────── ÖNİZLEME (gerçek zamanlı) ─────────────────┐
MIDI / MusicXML ──▶ │ ekran hızında çizer, gerekirse çözünürlüğü kendisi düşürür │
   içe aktarma      └─────────────────────────────────────────────────────────────┘
        │
        ▼           ┌──────────────── VİDEO ÇIKTISI (kare kare) ─────────────────┐
  Zaman çizelgesi ─▶│ her kare tam olarak t = kare / FPS anında çizilir           │──▶ FFmpeg ──▶ MP4
  (değişmez veri)   │ gerçek zamana bağlı değil: çıktıda kare atlaması olmaz      │
                    └─────────────────────────────────────────────────────────────┘
```

- **Video kare kare üretilir.** Zayıf bir bilgisayar da 4K / 120 FPS videoyu kusursuz üretir, yalnızca
  daha uzun sürer.
- **Önizleme uyarlanır.** Kare süresi bütçeyi aşarsa önizleme çözünürlüğü düşer; çıktıya dokunulmaz.
- **Ağır işler arayüz iş parçacığında yapılmaz.** Dosya okuma, ayrıştırma ve video kodlama ayrı iş
  parçacıklarında çalışır; render her an duraklatılabilir ya da iptal edilebilir.
- **Görüntü zamanın saf fonksiyonudur.** Notalar, tuşlar ve parçacıklar yalnızca `t` zamanından
  hesaplanır (parçacıklar sabit tohumlu sözde rastgele). Aynı kare her seferinde aynı çıkar; önizleme
  ile video birebir aynıdır.

## Crate'ler (Cargo workspace)

| Crate | Görev | Önemli dosyalar |
|---|---|---|
| `legato-core` | GPU'suz, saf veri modeli: nota, pedal, zaman çizelgesi, 88 tuşluk klavye düzeni | `timeline.rs`, `keyboard.rs` |
| `legato-import` | MIDI, MusicXML ve MXL dosyalarını aynı zaman çizelgesine çevirir (tempo, fermata, bağ, tril, pedal) | `midi.rs`, `musicxml.rs`, `tempo.rs` |
| `legato-render` | wgpu render motoru: klavye, notalar, ışıma (bloom), parçacıklar, arka plan, başlık kartı | `renderer.rs`, `layout.rs`, `sparks.rs`, `style.rs`, `shaders/*.wgsl` |
| `legato-export` | Kare kare render, GPU'dan okuma halkası ve FFmpeg boru hattı | `video.rs`, `ffmpeg.rs` |
| `legato-project` | Uygulama ile komut satırının ortak ayarları ve `.legato` proje dosyası | `settings.rs` |
| `legato-cli` | `eqo-legato-cli` komut satırı | `main.rs`, `render.rs` |
| `legato-app` | `eqo-legato` masaüstü uygulaması (egui) | `app/`, `widgets.rs`, `i18n.rs`, `sound.rs` |

`legato-app/src/app/` beş sayfalık arayüzü parçalara böler: `mod.rs` (durum ve sayfa akışı),
`sidebar.rs`, `content.rs` (01 İçerik), `stage.rs` (02 Arka plan, 03 Ayarlar, 04 Önizleme),
`render_page.rs` (05 Render), `parts.rs` (ortak yardımcılar ve metinler) ve `tour.rs`
(otomatik ekran görüntüsü turu, yalnızca `EQO_LEGATO_EKRAN` ile çalışır).

## Render motoru

- **Notalar bir kez GPU'ya yüklenir.** Her karede yalnızca küçük bir "şu anki zaman" değeri gönderilir;
  notanın ekrandaki yeri gölgelendiricide hesaplanır (instanced rendering).
- **Görünür aralık seçimi:** notalar başlangıç zamanına göre sıralıdır; ikili aramayla yalnızca ekrandaki
  aralık çizilir.
- **Klavye düzeni** (`layout.rs`): beyaz tuşlar video genişliğini eşit paylaşır. "Çalınan tuşlar"
  seçiliyse eserin hiç kullanmadığı pes ve tiz tuşlar düzenden çıkar, kalanlar genişler.
- **Işıma:** yarım çözünürlükte aşağı / yukarı örnekleme zinciri (dual filter). Zayıf GPU'da ucuzdur.
- **Parçacıklar** (`sparks.rs`): sabit boyutlu tamponda, her karede zamandan yeniden hesaplanır. Toz,
  kıvılcım, bokeh, yıldız, kabarcık ve yaprak birlikte seçilebilir.
- **Çıktıda okuma halkası:** GPU N. kareyi çizerken N-1 okunur, N-2 FFmpeg'e yazılır; GPU ve kodlayıcı
  birbirini beklemez.
- **Render döngüsünde bellek ayırma yapılmaz.** Tamponlar başta ayrılır.
- **Ekran kartı arka ucu:** Windows'ta DX12 → Vulkan → OpenGL sırasıyla, her biri bir deneme karesiyle
  sınanarak seçilir. `EQO_LEGATO_BACKEND=gl` gibi zorlanabilir.

## Kod kuralları

- `unwrap()` / `expect()` / indeksle erişim Clippy ile yasaktır (testler hariç). Her hata kullanıcıya
  anlaşılır bir mesaj olarak döner; uygulama çökmez.
- Kod ve yorumlar Türkçedir; tanımlayıcılar İngilizcedir.
- Arayüz metinleri kaynakta Türkçe yazılır ve `t("…")` ile çevrilir. Çeviriler
  `assets/i18n/ceviriler.txt` içindedir: her satır bir metin, sütunlar 31 dil (sıra dosyanın başında).
- Marka kuralları: tek yazı tipi Montserrat; arayüzde neon, ışıma ya da renkli gölge yoktur (videodaki
  efektler hariç). Renkler: Ana `#9A15EE`, Işık `#E9CCFB`, Işıma `#7810BA`, Derin `#14071E`.

## Testler

- `cargo test --workspace`: hızlı testler (~15 sn). Kısa test eseri `tests/fixtures/kisa.*`
  MuseScore'un MIDI çıktısıyla ±3 ms içinde karşılaştırılır.
- `cargo test --workspace -- --ignored`: uzun testler. `tests/fixtures/` içindeki her büyük eser
  (`<ad>.musicxml` + `<ad>.musescore.mid` + `<ad>.mxl`) aynı biçimde karşılaştırılır.
- GPU testleri (`legato-render/tests/frame.rs`) gerçek bir kare çizip pikselleri denetler.

## Sürüm paketleri

`packaging/` klasörü ve `.github/workflows/release.yml`: `v*` etiketi gönderilince Windows kurulum
programı (Inno Setup), Windows kurulumsuz zip ve Linux AppImage derlenip taslak bir GitHub sürümüne
eklenir. FFmpeg ayrı bir program olarak pakete girer ve kendi lisansıyla birlikte dağıtılır.
