# Eqo Legato

**English** · [Türkçe](README.tr.md)

A free, open-source desktop app that turns MIDI and MusicXML files into videos of glowing notes
falling onto a piano, up to 4K / 120 FPS. Windows and Linux.

- MIDI (`.mid`), MusicXML (`.musicxml`, `.xml`) and compressed MusicXML (`.mxl`)
- 720p to 4K, 24–120 FPS; MP4 (H.264 / H.265), MOV, MKV, WebM
- 10 video formats: 16:9, 9:16, 1:1, 4:3, 4:5 and a half-height version of each (32:9, 9:8, 2:1, 8:3, 8:5)
- Bloom, 2D / 3D view, 5 themes, 6 particle effects, 7 title card templates
- Background image, music track, `.legato` project files
- Interface in 31 languages
- Runs on modest computers: videos are rendered frame by frame, so a slower machine only takes longer

## Download

From the [latest release](https://github.com/echorequiem/eqo-legato/releases/latest):

| File | For |
|---|---|
| `Eqo-Legato-Setup.exe` | Windows installer (Start menu entry, `.legato` file association) |
| `Eqo-Legato-Windows-Portable.zip` | Windows, no install: extract the folder and run `eqo-legato.exe` |
| `Eqo-Legato-x86_64.AppImage` | Linux: make it executable (`chmod +x`) and run it |

Every package ships with FFmpeg; nothing else needs to be installed.
(In release 1.0.0 the file names also include the version, e.g. `Eqo-Legato-1.0.0-Setup.exe`.)

## Using the app

The app has five pages (<kbd>Ctrl</kbd>+<kbd>1</kbd> … <kbd>5</kbd>). Pages 02–05 unlock once a piece is open.

1. **Content:** the piece, saved projects, music, video format (FPS, aspect ratio, half height,
   resolution) and the title card (title, opus, subtitle, alignment, 7 templates).
2. **Background:** background image and base colour; volume and offset of the music track.
3. **Settings**, in tabs:
   - **View:** 2D / 3D, theme, keyboard (Automatic / Full keyboard / Played keys), key labels.
   - **Notes**, **Light**
   - **Particles:** Dust, Sparks, Bokeh, Stars, Bubbles, Petals. Several can be combined.
4. **Preview:** the finished video. <kbd>F</kbd> plays it full screen; the camera button saves the
   current frame as a full-resolution PNG.
5. **Render:** file format and output file; start, pause, cancel.

**Half height:** the width stays the same and the height is halved. Two half-height videos stacked
make one full-size video (two 2:1 videos = one 1:1 video).

**Keyboard:** "Played keys" hides the low and high keys the piece never uses, so the remaining keys and
notes get wider. "Automatic" does this only for narrow videos.

Shortcuts: <kbd>Space</kbd> play / pause, <kbd>←</kbd> / <kbd>→</kbd> ±5 s (±1 s with <kbd>Shift</kbd>),
<kbd>Home</kbd> back to start, <kbd>Ctrl</kbd>+<kbd>S</kbd> save project, <kbd>F11</kbd> full-screen window.
You can drop files onto the window: a score, an image (background) or an audio file (music).

## Command line

```sh
eqo-legato-cli render piece.musicxml                       # piece.mp4 (1080p, 60 FPS)
eqo-legato-cli render piece.mid --res 4k --fps 120 -o video.mp4
eqo-legato-cli render piece.mxl --aspect 9:16 --keys calinan  # portrait, played keys only
eqo-legato-cli render piece.musicxml --aspect 2:1          # half of 1:1 (1080×540)
eqo-legato-cli render piece.musicxml --effect toz,yaprak   # toz, kivilcim, bokeh, yildiz, kabarcik, yaprak
eqo-legato-cli render piece.musicxml --theme altin-isik --template sinema --opus "Op. 2"
eqo-legato-cli render piece.musicxml --background cover.jpg --bg-blur 6
eqo-legato-cli render piece.musicxml --audio recording.mp3 --audio-offset -1.2
eqo-legato-cli render project.legato                       # render a project saved in the app
eqo-legato-cli render piece.musicxml --seconds 5           # first 5 seconds only (quick test)
eqo-legato-cli info piece.musicxml                         # file summary
eqo-legato-cli doctor                                      # check FFmpeg and encoders
```

Option values are the app's internal Turkish IDs (for example `calinan` = played keys,
`toz` = dust, `yaprak` = petals). All options: `eqo-legato-cli --help`.
In the Linux AppImage the command line is `./Eqo-Legato-x86_64.AppImage cli render …`

## Building from source

Requirements: [Rust](https://rustup.rs) (stable) and FFmpeg (on PATH or via `EQO_LEGATO_FFMPEG`).
On Linux also: `pkg-config libasound2-dev libxkbcommon-dev libwayland-dev`.

```sh
cargo run --release -p legato-app                # desktop app
cargo run --release -p legato-cli -- doctor      # command line
cargo test --workspace                           # fast tests
cargo test --workspace -- --ignored              # long tests (large pieces in tests/fixtures)
cargo clippy --workspace --all-targets
```

Release packages: `packaging/windows/paketle.ps1` (installer + zip) and `packaging/linux/paketle.sh`
(AppImage). Code structure and conventions: [docs/MIMARI.md](docs/MIMARI.md) (Turkish).
The source code and its comments are in Turkish; identifiers are in English.

Environment variables: `EQO_LEGATO_BACKEND=dx12|vulkan|gl` (graphics backend), `EQO_LEGATO_DIL=en`
(interface language), `EQO_LEGATO_EKRAN=<folder>` (saves a screenshot of every page and exits; for UI checks).

## License

Code: MIT © 2026 Echo Masterworks ([LICENSE](LICENSE)).
Montserrat font: SIL Open Font License 1.1 (`assets/fonts/LISANS-OFL.txt`).
The FFmpeg bundled in the packages is a separate program, distributed under its own license (GPL).
