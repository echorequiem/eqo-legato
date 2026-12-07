#!/usr/bin/env bash
# Eqo Legato · Linux AppImage.
#
# Üretir: dist/Eqo-Legato-x86_64.AppImage (adında sürüm yok: releases/latest/download bağlantıları sabit kalsın)
# İçinde: eqo-legato (arayüz), eqo-legato-cli ve statik bir ffmpeg (usr/bin/ffmpeg).
#
# Kullanım (depo kökünde, x86_64 Linux'ta):
#   packaging/linux/paketle.sh [ffmpeg-yolu]
#
# ffmpeg yolu verilmezse johnvansickle.com'daki statik ffmpeg indirilir. appimagetool yoksa
# indirilir. Gerekenler: Rust, curl, tar, xz ve uygulamanın derleme paketleri
# (libasound2-dev, libxkbcommon-dev, libwayland-dev, libxcb-*-dev; bkz. .github/workflows/ci.yml).
set -euo pipefail

root="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$root"
version="$(sed -n 's/^version *= *"\(.*\)"/\1/p' Cargo.toml | head -n1)"
echo "Eqo Legato $version (AppImage)"

cargo build --release --workspace

dist="$root/dist"
work="$dist/appimage"
app="$work/EqoLegato.AppDir"
rm -rf "$work"
mkdir -p "$app/usr/bin" "$app/usr/share/applications" "$app/usr/share/icons/hicolor/256x256/apps" "$app/usr/share/doc/eqo-legato"

install -m 755 target/release/eqo-legato "$app/usr/bin/eqo-legato"
install -m 755 target/release/eqo-legato-cli "$app/usr/bin/eqo-legato-cli"

# FFmpeg: uygulama önce kendi yanındaki ffmpeg'i arar (usr/bin/ffmpeg).
if [[ $# -ge 1 ]]; then
    install -m 755 "$1" "$app/usr/bin/ffmpeg"
else
    curl -fsSL -o "$work/ffmpeg.tar.xz" https://johnvansickle.com/ffmpeg/releases/ffmpeg-release-amd64-static.tar.xz
    tar -xJf "$work/ffmpeg.tar.xz" -C "$work"
    ff="$(find "$work" -maxdepth 2 -type f -name ffmpeg | head -n1)"
    install -m 755 "$ff" "$app/usr/bin/ffmpeg"
    cp "$(dirname "$ff")/GPLv3.txt" "$app/usr/share/doc/eqo-legato/FFMPEG-GPLv3.txt" 2>/dev/null || true
fi

cp LICENSE "$app/usr/share/doc/eqo-legato/LICENSE"
cp assets/icon/eqo-legato-256.png "$app/usr/share/icons/hicolor/256x256/apps/eqo-legato.png"
cp assets/icon/eqo-legato-256.png "$app/eqo-legato.png"
cp packaging/linux/eqo-legato.desktop "$app/eqo-legato.desktop"
cp packaging/linux/eqo-legato.desktop "$app/usr/share/applications/eqo-legato.desktop"
install -m 755 packaging/linux/AppRun "$app/AppRun"

tool="$work/appimagetool"
if command -v appimagetool >/dev/null; then
    tool="$(command -v appimagetool)"
else
    curl -fsSL -o "$tool" https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage
    chmod +x "$tool"
fi

out="$dist/Eqo-Legato-x86_64.AppImage"
# FUSE olmayan makinelerde (ör. CI) appimagetool kendini açarak çalışır.
ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 "$tool" "$app" "$out"
echo "Hazır: $out"
