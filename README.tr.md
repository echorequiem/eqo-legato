# Eqo Legato

[English](README.md) · **Türkçe**

MIDI ve MusicXML dosyalarını, piyano üzerinde düşen ve parlayan notalarla 4K / 120 FPS'e kadar
videoya dönüştüren ücretsiz, açık kaynaklı masaüstü uygulaması. Windows ve Linux.

- MIDI (`.mid`), MusicXML (`.musicxml`, `.xml`) ve sıkıştırılmış MusicXML (`.mxl`)
- 720p'den 4K'ya, 24–120 FPS; MP4 (H.264 / H.265), MOV, MKV, WebM
- 10 video biçimi: 16:9, 9:16, 1:1, 4:3, 4:5 ve her birinin yarım boyu (32:9, 9:8, 2:1, 8:3, 8:5)
- Işıma, 2B / 3B görünüm, 5 hazır tema, 6 parçacık efekti, 7 başlık kartı şablonu
- Arka plan görseli, müzik dosyası, `.legato` proje dosyaları
- 31 dilde arayüz
- Zayıf bilgisayarlarda da çalışır: video kare kare üretilir, yalnızca daha uzun sürer

## İndirme

[Son sürüm](https://github.com/echorequiem/eqo-legato/releases/latest) sayfasından:

| Dosya | Ne için |
|---|---|
| `Eqo-Legato-Setup.exe` | Windows kurulum programı (Başlat menüsü, `.legato` dosya ilişkilendirmesi) |
| `Eqo-Legato-Windows-Portable.zip` | Windows, kurulumsuz: klasöre çıkarıp `eqo-legato.exe`'yi çalıştırın |
| `Eqo-Legato-x86_64.AppImage` | Linux: `chmod +x` ile çalıştırılabilir yapıp açın |

Paketlerin hepsinde FFmpeg hazır gelir; ayrıca bir şey kurmanız gerekmez.
(1.0.0 sürümünün dosya adlarında sürüm numarası da geçer, ör. `Eqo-Legato-1.0.0-Setup.exe`.)

## Kullanım

Uygulama beş sayfadır (<kbd>Ctrl</kbd>+<kbd>1</kbd> … <kbd>5</kbd>). Bir eser açılana kadar 02–05 kilitlidir.

1. **İçerik:** eser, kayıtlı projeler, müzik, video biçimi (FPS, en-boy oranı, yarım boy, çözünürlük) ve
   başlık kartı (eser adı, opus, alt satır, hizalama, 7 şablon).
2. **Arka plan:** arka plan görseli, zemin rengi; müzik dosyasının ses düzeyi ve kaydırması.
3. **Ayarlar:** sekmeler hâlinde:
   - **Görünüm:** 2B / 3B, tema, klavye (Otomatik / Tam klavye / Çalınan tuşlar), tuş adları.
   - **Notalar**, **Işık**
   - **Parçacıklar:** Toz, Kıvılcım, Bokeh, Yıldız, Kabarcık, Yaprak. Birden fazlası birlikte seçilebilir.
4. **Önizleme:** videonun son hâli. <kbd>F</kbd> tam ekran; kamera düğmesi o anki kareyi tam
   çözünürlükte PNG olarak kaydeder.
5. **Render:** dosya biçimi ve çıktı dosyası; başlat, duraklat, iptal.

**Yarım boy:** genişlik aynı kalır, yükseklik yarıya iner. İki yarım boy video alt alta konunca tam boy
olur (ör. iki 2:1 video = bir 1:1 video).

**Klavye:** "Çalınan tuşlar" eserin hiç kullanmadığı pes ve tiz tuşları gizler; kalan tuşlar ve notalar
genişler. "Otomatik" bunu yalnızca dar videolarda yapar.

Kısayollar: <kbd>Boşluk</kbd> oynat / durdur, <kbd>←</kbd> / <kbd>→</kbd> ±5 sn (<kbd>Shift</kbd> ile ±1 sn),
<kbd>Home</kbd> başa, <kbd>Ctrl</kbd>+<kbd>S</kbd> projeyi kaydet, <kbd>F11</kbd> pencereyi tam ekran.
Dosyaları pencereye sürükleyebilirsiniz: eser, görsel (arka plan) ya da ses dosyası (müzik).

## Komut satırı

```sh
eqo-legato-cli render eser.musicxml                        # eser.mp4 (1080p, 60 FPS)
eqo-legato-cli render eser.mid --res 4k --fps 120 -o video.mp4
eqo-legato-cli render eser.mxl --aspect 9:16 --keys calinan  # dikey, yalnızca çalınan tuşlar
eqo-legato-cli render eser.musicxml --aspect 2:1           # 1:1'in yarım boyu (1080×540)
eqo-legato-cli render eser.musicxml --effect toz,yaprak    # toz, kivilcim, bokeh, yildiz, kabarcik, yaprak
eqo-legato-cli render eser.musicxml --theme altin-isik --template sinema --opus "Op. 2"
eqo-legato-cli render eser.musicxml --background kapak.jpg --bg-blur 6
eqo-legato-cli render eser.musicxml --audio kayit.mp3 --audio-offset -1.2
eqo-legato-cli render proje.legato                         # uygulamada kaydedilen projeyi aynen üret
eqo-legato-cli render eser.musicxml --seconds 5            # yalnızca ilk 5 saniye (hızlı deneme)
eqo-legato-cli info eser.musicxml                          # dosya özeti
eqo-legato-cli doctor                                      # FFmpeg ve kodlayıcı denetimi
```

Bütün seçenekler: `eqo-legato-cli --help`. Linux AppImage'da komut satırı: `./Eqo-Legato-x86_64.AppImage cli render …`

## Kaynaktan derleme

Gereksinimler: [Rust](https://rustup.rs) (stable) ve FFmpeg (PATH'te ya da `EQO_LEGATO_FFMPEG` ile).
Linux'ta ayrıca: `pkg-config libasound2-dev libxkbcommon-dev libwayland-dev`.

```sh
cargo run --release -p legato-app                # masaüstü uygulaması
cargo run --release -p legato-cli -- doctor      # komut satırı
cargo test --workspace                           # hızlı testler
cargo test --workspace -- --ignored              # uzun testler (tests/fixtures içindeki büyük eserler)
cargo clippy --workspace --all-targets
```

Sürüm paketleri: `packaging/windows/paketle.ps1` (Setup + zip) ve `packaging/linux/paketle.sh`
(AppImage). Kodun yapısı ve kuralları: [docs/MIMARI.md](docs/MIMARI.md).

Ortam değişkenleri: `EQO_LEGATO_BACKEND=dx12|vulkan|gl` (ekran kartı arka ucu), `EQO_LEGATO_DIL=en`
(arayüz dili), `EQO_LEGATO_EKRAN=<klasör>` (her sayfanın ekran görüntüsünü alıp kapanır; arayüz denetimi için).

## Lisans

Kod: MIT © 2026 Echo Masterworks ([LICENSE](LICENSE)).
Montserrat yazı tipi: SIL Open Font License 1.1 (`assets/fonts/LISANS-OFL.txt`).
Paketlerle gelen FFmpeg ayrı bir programdır ve kendi lisansıyla (GPL) dağıtılır.
