# Sürüm notları

Her sürümün GitHub'daki açıklaması buradaki `v<sürüm>.md` dosyasından alınır
(`.github/workflows/release.yml`). Dosya adı etiketle aynı olmalıdır: `v1.1.0` etiketi için
`v1.1.0.md`.

Yeni sürüm çıkarırken:

1. `Cargo.toml`'daki `version` değerini yükseltin.
2. Bu klasöre `v<sürüm>.md` dosyasını yazın (İngilizce; önceki dosyalar örnek olabilir).
3. Değişiklikleri commit'leyip etiketi gönderin: `git tag v<sürüm>` ve `git push origin main v<sürüm>`.

Notlar dosyası yoksa iş akışı derlemeye başlamadan durur. Oluşan sürüm taslak olarak açılır;
kontrol edip GitHub'da yayımlayın.

Paket dosyalarının adında sürüm numarası geçmez (`Eqo-Legato-Setup.exe`,
`Eqo-Legato-Windows-Portable.zip`, `Eqo-Legato-x86_64.AppImage`). Böylece
`https://github.com/echorequiem/eqo-legato/releases/latest/download/<dosya>` bağlantıları her zaman
en yeni sürümü indirir.
