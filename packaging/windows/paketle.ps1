# Eqo Legato · Windows sürüm paketleri.
#
# Üretir (dist\ klasörüne):
#   Eqo-Legato-<sürüm>-Setup.exe          kurulum programı (Inno Setup 6 gerekir: iscc)
#   Eqo-Legato-<sürüm>-Windows-Portable.zip  kurulumsuz sürüm: eqo-legato.exe + ffmpeg\
#
# Kullanım (depo kökünde):
#   powershell -ExecutionPolicy Bypass -File packaging\windows\paketle.ps1 -Ffmpeg C:\yol\ffmpeg.exe
#
# -Ffmpeg verilmezse PATH'teki ffmpeg.exe kullanılır. FFmpeg ayrı bir program olarak pakete
# girer (lisansı ffmpeg\ klasörüne kopyalanır); Eqo Legato'nun MIT lisansını etkilemez.
# -SkipBuild: önceden derlenmiş target\release\*.exe dosyalarını kullanır.

param(
    [string]$Ffmpeg = "",
    [string]$TargetDir = "target",
    [switch]$SkipBuild
)

$ErrorActionPreference = "Stop"
$root = Resolve-Path (Join-Path $PSScriptRoot "..\..")
Set-Location $root

# Sürüm Cargo.toml'dan okunur: tek doğru kaynak orası.
$version = (Select-String -Path "Cargo.toml" -Pattern '^version\s*=\s*"([^"]+)"').Matches[0].Groups[1].Value
Write-Host "Eqo Legato $version paketleniyor"

if (-not $SkipBuild) {
    cargo build --release --workspace --target-dir $TargetDir
    if ($LASTEXITCODE -ne 0) { throw "derleme başarısız" }
}
$bin = Join-Path $TargetDir "release"

if ($Ffmpeg -eq "") {
    $found = Get-Command ffmpeg.exe -ErrorAction SilentlyContinue
    if ($null -eq $found) { throw "ffmpeg.exe bulunamadı: -Ffmpeg ile yolunu verin" }
    $Ffmpeg = $found.Source
}
$ffmpegDir = Split-Path $Ffmpeg -Parent

$dist = Join-Path $root "dist"
$stage = Join-Path $dist "hazirlik"
if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
New-Item -ItemType Directory -Force (Join-Path $stage "ffmpeg") | Out-Null

Copy-Item (Join-Path $bin "eqo-legato.exe") $stage
Copy-Item (Join-Path $bin "eqo-legato-cli.exe") $stage
Copy-Item $Ffmpeg (Join-Path $stage "ffmpeg\ffmpeg.exe")
# FFmpeg lisansı: derleme klasöründe (ör. gyan.dev derlemeleri) bulunursa yanına konur.
foreach ($name in @("LICENSE", "LICENSE.txt", "COPYING.GPLv3", "README.txt")) {
    foreach ($dir in @($ffmpegDir, (Split-Path $ffmpegDir -Parent))) {
        $candidate = Join-Path $dir $name
        if (Test-Path $candidate) { Copy-Item $candidate (Join-Path $stage "ffmpeg\$name") -Force }
    }
}
Copy-Item "LICENSE" (Join-Path $stage "LICENSE.txt")
Copy-Item "README.md" $stage

# Kurulumsuz sürüm.
$zip = Join-Path $dist "Eqo-Legato-$version-Windows-Portable.zip"
if (Test-Path $zip) { Remove-Item $zip }
Compress-Archive -Path (Join-Path $stage "*") -DestinationPath $zip
Write-Host "Hazır: $zip"

# Kurulum programı.
$iscc = Get-Command iscc.exe -ErrorAction SilentlyContinue
if ($null -eq $iscc) {
    foreach ($p in @("${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe", "$env:ProgramFiles\Inno Setup 6\ISCC.exe",
                     "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe")) {
        if (Test-Path $p) { $iscc = Get-Item $p; break }
    }
}
if ($null -eq $iscc) {
    Write-Warning "Inno Setup 6 bulunamadı; Setup.exe üretilmedi (https://jrsoftware.org/isinfo.php)"
} else {
    $path = if ($iscc -is [System.Management.Automation.CommandInfo]) { $iscc.Source } else { $iscc.FullName }
    & $path "/DAppVersion=$version" "/DSourceDir=$stage" "/DOutputDir=$dist" (Join-Path $PSScriptRoot "eqo-legato.iss")
    if ($LASTEXITCODE -ne 0) { throw "kurulum programı derlenemedi" }
    Write-Host "Hazır: $(Join-Path $dist "Eqo-Legato-$version-Setup.exe")"
}
