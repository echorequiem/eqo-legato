//! Arayüz sesleri — Eqo Partitura 1.1.1 `src/ui/sound.js` ile aynı sesler, ses dosyası
//! olmadan sentezlenir:
//!
//! - **tık** (`drop`): küçük ahşap tokmak vuruşu; D majör pentatonikten rastgele bir nota
//!   (art arda tıklamalar birbirine çarpmaz). Sıradan düğmelerde bir oktav pes ve daha kısık.
//! - **geçiş** (`slide`): sayfalar arasında yükselen (geri giderken alçalan) yumuşak bir nefes
//!   ve altında sessiz bir kayma.
//! - **çan** (`chime`): bir video hazır olduğunda beşli aralıklı iki çan notası.
//!
//! Her ses yumuşak başlar, birkaç kısmi ton kendi hızında söner, üstüne alçak geçiren
//! süzgeç ve hafif bir oda yankısı eklenir; müziğin yanında sessizce durur. Sesler açılışta
//! arka planda bir kez hesaplanır ve ses çıkışı da o anda açılır, böylece tıklama anında
//! hiçbir hazırlık yapılmaz. Her ses doğrudan karıştırıcıya verilir: art arda tıklamalar
//! sıraya girmez, üst üste aynı anda çalar. Açık / kapalı tercihi saklanır.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

use rodio::buffer::SamplesBuffer;
use rodio::{DeviceSinkBuilder, MixerDeviceSink};

const RATE: u32 = 44_100;
const LEVEL: f32 = 0.8;
/// D5 çevresinde D majör pentatonik.
const TAP_NOTES: [f32; 5] = [587.33, 659.25, 739.99, 880.0, 987.77];

/// Hesaplanmış sesler (stereo, iç içe örnekler).
struct Bank {
    taps: Vec<Vec<f32>>,
    soft_taps: Vec<Vec<f32>>,
    slide_forward: Vec<f32>,
    slide_back: Vec<f32>,
    chime: Vec<f32>,
}

/// Çalmaya hazır sesler: örnekler paylaşımlı tutulur, her çalışta yalnızca sayaç kopyalanır.
struct Ready {
    taps: Vec<SamplesBuffer>,
    soft_taps: Vec<SamplesBuffer>,
    slide_forward: SamplesBuffer,
    slide_back: SamplesBuffer,
    chime: SamplesBuffer,
}

impl Ready {
    fn new(bank: Bank) -> Self {
        let buf = |samples: Vec<f32>| {
            SamplesBuffer::new(
                std::num::NonZero::new(2).unwrap_or(std::num::NonZero::<u16>::MIN),
                std::num::NonZero::new(RATE).unwrap_or(std::num::NonZero::<u32>::MIN),
                samples,
            )
        };
        Self {
            taps: bank.taps.into_iter().map(buf).collect(),
            soft_taps: bank.soft_taps.into_iter().map(buf).collect(),
            slide_forward: buf(bank.slide_forward),
            slide_back: buf(bank.slide_back),
            chime: buf(bank.chime),
        }
    }
}

struct State {
    enabled: bool,
    sounds: Option<Arc<Ready>>,
    /// Açık ses çıkışı; yoksa (ses aygıtı bulunamadı) uygulama sessiz devam eder.
    output: Option<MixerDeviceSink>,
    seed: u64,
}

fn state() -> &'static Mutex<State> {
    static STATE: OnceLock<Mutex<State>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(State { enabled: load_enabled(), sounds: None, output: None, seed: 0x9E37_79B9 }))
}

/// Tercih dosyası: `%APPDATA%\Eqo Legato\arayuz-sesleri` (Linux'ta `~/.config/eqo-legato/`).
fn pref_path() -> Option<PathBuf> {
    #[cfg(windows)]
    let base = std::env::var_os("APPDATA").map(|p| PathBuf::from(p).join("Eqo Legato"));
    #[cfg(not(windows))]
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .map(|p| p.join("eqo-legato"));
    base.map(|b| b.join("arayuz-sesleri"))
}

fn load_enabled() -> bool {
    pref_path().and_then(|p| std::fs::read_to_string(p).ok()).is_none_or(|s| s.trim() != "kapali")
}

/// Sesleri hesaplar ve ses çıkışını açar; uygulama açılırken bir kez, arka planda.
pub fn init() {
    std::thread::spawn(|| {
        let sounds = Arc::new(Ready::new(build_bank()));
        let output = open_low_latency().ok().map(|mut o| {
            o.log_on_drop(false);
            o
        });
        if let Ok(mut s) = state().lock() {
            s.sounds = Some(sounds);
            s.output = output;
        }
    });
}

pub fn enabled() -> bool {
    state().lock().is_ok_and(|s| s.enabled)
}

pub fn set_enabled(on: bool) {
    if let Ok(mut s) = state().lock() {
        s.enabled = on;
    }
    if let Some(path) = pref_path() {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(path, if on { "acik" } else { "kapali" });
    }
    if on {
        chime();
    }
}

/// Kısa ses bloğuyla (yaklaşık 10 ms) açar; arayüz sesi tıklamanın hemen ardından duyulur.
/// Aygıt bunu kabul etmezse varsayılan ayarlarla (yaklaşık 45 ms) açar.
fn open_low_latency() -> Result<MixerDeviceSink, rodio::DeviceSinkError> {
    DeviceSinkBuilder::from_default_device()
        .and_then(|b| b.with_buffer_size(rodio::cpal::BufferSize::Fixed(512)).open_stream())
        .or_else(|_| DeviceSinkBuilder::open_default_sink())
}

/// Düğme tıklaması (`soft`: sıradan düğme; ana eylemler için `false`).
pub fn drop(soft: bool) {
    play(|sounds, seed| {
        let list = if soft { &sounds.soft_taps } else { &sounds.taps };
        list.get((seed % list.len().max(1) as u64) as usize).cloned()
    });
}

/// Tıklama sesi, fare tuşunun basıldığı karede (bırakılmasını beklemeden) çalar.
/// Düğmeler bunu tepkilerini çizerken çağırır; tıklama işi yine bırakınca yapılır.
pub fn press(response: &eframe::egui::Response, soft: bool) {
    if response.is_pointer_button_down_on() && response.ctx.input(|i| i.pointer.any_pressed()) {
        drop(soft);
    }
}

/// Sayfa geçişi (`back`: geri giderken).
pub fn slide(back: bool) {
    play(|sounds, _| Some(if back { sounds.slide_back.clone() } else { sounds.slide_forward.clone() }));
}

/// İş başarıyla bitti (video hazır).
pub fn chime() {
    play(|sounds, _| Some(sounds.chime.clone()));
}

fn play(pick: impl FnOnce(&Ready, u64) -> Option<SamplesBuffer>) {
    let Ok(mut s) = state().lock() else { return };
    if !s.enabled {
        return;
    }
    let (Some(sounds), Some(output)) = (s.sounds.clone(), s.output.as_ref()) else { return };
    let mixer = output.mixer().clone();
    s.seed = s.seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
    if let Some(sound) = pick(&sounds, s.seed >> 33) {
        // Karıştırıcı sesi bir sonraki ses bloğunda (birkaç ms içinde) çalmaya başlar;
        // önceki sesler sürerken bile beklemeden üstlerine eklenir.
        mixer.add(sound);
    }
}

// ---------------------------------------------------------------------------
// Sentez (Web Audio çizgesinin karşılığı)
// ---------------------------------------------------------------------------

/// Tekrarlanabilir gürültü.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 40) as f32 / (1u64 << 24) as f32) * 2.0 - 1.0
    }
}

/// Bir sesin tek kanallı taslağı (saniye cinsinden uzunluk).
struct Voice {
    buf: Vec<f32>,
}

impl Voice {
    fn new(seconds: f32) -> Self {
        Self { buf: vec![0.0; (seconds * RATE as f32) as usize] }
    }

    /// Kısmi ton: tıkırtısız başlayan, üstel sönen sinüs (`glide`: başta frekans çarpanı, 30 ms'de oturur).
    fn partial(&mut self, f: f32, gain: f32, decay: f32, delay: f32, attack: f32, glide: f32) {
        let start = (delay * RATE as f32) as usize;
        let len = ((attack + decay * 1.6) * RATE as f32) as usize;
        let mut phase = 0.0_f32;
        for i in 0..len {
            let t = i as f32 / RATE as f32;
            let freq = if glide != 1.0 && t < 0.03 { f * glide.powf(1.0 - t / 0.03) } else { f };
            phase += std::f32::consts::TAU * freq / RATE as f32;
            let env = if t < attack { gain * t / attack } else { gain * (-(t - attack) / (decay / 4.0)).exp() };
            if let Some(s) = self.buf.get_mut(start + i) {
                *s += phase.sin() * env;
            }
        }
    }

    /// Tokmağın yumuşak teması: çok kısa, süzülmüş bir gürültü nefesi.
    fn touch(&mut self, freq: f32, gain: f32, dur: f32, delay: f32, rng: &mut Rng) {
        let start = (delay * RATE as f32) as usize;
        let len = (dur * 3.0 * RATE as f32) as usize;
        let mut band = BandPass::new(freq.min(9000.0), 0.9);
        for i in 0..len {
            let t = i as f32 / RATE as f32;
            let env = if t < 0.002 { gain * t / 0.002 } else { gain * (-(t - 0.002) / (dur / 3.0)).exp() };
            if let Some(s) = self.buf.get_mut(start + i) {
                *s += band.run(rng.next() * 0.6) * env;
            }
        }
    }

    /// Kesim frekansı zamanla değişen, alçak geçiren süzgeçten geçmiş gürültü nefesi (geçiş sesi).
    fn breath(&mut self, from: f32, to: f32, rng: &mut Rng) {
        let len = (0.7 * RATE as f32) as usize;
        let mut lp = LowPass::new(from, 2.5);
        let mut brown = 0.0_f32;
        for i in 0..len {
            let t = i as f32 / RATE as f32;
            let cut = from * (to / from).powf((t / 0.38).min(1.0));
            lp.set(cut, 2.5);
            brown = (brown + 0.02 * rng.next()) / 1.02;
            let env = if t < 0.12 {
                0.035 * t / 0.12
            } else if t < 0.16 {
                0.035
            } else {
                0.035 * (-(t - 0.16) / 0.09).exp()
            };
            if let Some(s) = self.buf.get_mut(i) {
                *s += lp.run(brown * 3.5) * env;
            }
        }
    }

    /// Kanal yerleşimi, oda yankısı, ton süzgeci ve sıkıştırma; stereo örnekler.
    fn finish(self, pan: f32, room: f32) -> Vec<f32> {
        let tail = (1.0 * RATE as f32) as usize;
        let mut dry = self.buf;
        dry.resize(dry.len() + tail, 0.0);
        let wet = Room::new().process(&dry);
        let (gl, gr) = (((1.0 - pan) * 0.5).sqrt(), ((1.0 + pan) * 0.5).sqrt());
        let mut tone_l = LowPass::new(7500.0, 0.5);
        let mut tone_r = LowPass::new(7500.0, 0.5);
        let mut out = Vec::with_capacity(dry.len() * 2);
        for (i, d) in dry.iter().enumerate() {
            let (wl, wr) = wet.get(i).copied().unwrap_or((0.0, 0.0));
            let l = tone_l.run(d * gl + wl * 0.22 * room) * LEVEL;
            let r = tone_r.run(d * gr + wr * 0.22 * room) * LEVEL;
            out.push(soft_clip(l));
            out.push(soft_clip(r));
        }
        // Sondaki sessizliği kırp.
        while out.len() > 2 && out.last().is_some_and(|s| s.abs() < 1e-4) {
            out.pop();
        }
        if out.len() % 2 == 1 {
            out.push(0.0);
        }
        out
    }
}

/// Asla sert, asla yüksek değil (sıkıştırıcının yerine yumuşak tavan).
fn soft_clip(x: f32) -> f32 {
    (x * 1.4).tanh() / 1.4
}

/// RBJ biquad süzgeçleri.
struct Biquad {
    b: [f32; 3],
    a: [f32; 2],
    z: [f32; 2],
}

impl Biquad {
    fn run(&mut self, x: f32) -> f32 {
        let y = self.b[0] * x + self.z[0];
        self.z[0] = self.b[1] * x - self.a[0] * y + self.z[1];
        self.z[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}

struct LowPass(Biquad);

impl LowPass {
    fn coeffs(f: f32, q: f32) -> ([f32; 3], [f32; 2]) {
        let w = std::f32::consts::TAU * f.min(RATE as f32 * 0.45) / RATE as f32;
        let alpha = w.sin() / (2.0 * q);
        let c = w.cos();
        let a0 = 1.0 + alpha;
        ([(1.0 - c) / 2.0 / a0, (1.0 - c) / a0, (1.0 - c) / 2.0 / a0], [-2.0 * c / a0, (1.0 - alpha) / a0])
    }
    fn new(f: f32, q: f32) -> Self {
        let (b, a) = Self::coeffs(f, q);
        Self(Biquad { b, a, z: [0.0; 2] })
    }
    fn set(&mut self, f: f32, q: f32) {
        let (b, a) = Self::coeffs(f, q);
        self.0.b = b;
        self.0.a = a;
    }
    fn run(&mut self, x: f32) -> f32 {
        self.0.run(x)
    }
}

struct BandPass(Biquad);

impl BandPass {
    fn new(f: f32, q: f32) -> Self {
        let w = std::f32::consts::TAU * f / RATE as f32;
        let alpha = w.sin() / (2.0 * q);
        let a0 = 1.0 + alpha;
        Self(Biquad { b: [alpha / a0, 0.0, -alpha / a0], a: [-2.0 * w.cos() / a0, (1.0 - alpha) / a0], z: [0.0; 2] })
    }
    fn run(&mut self, x: f32) -> f32 {
        self.0.run(x)
    }
}

/// Küçük, karanlık bir oda: paralel tarak süzgeçleri + seri tüm geçirenler (Schroeder),
/// sönümü giderek koyulaşan, iki kanalda farklı gecikmeli.
struct Room {
    combs: [Vec<usize>; 2],
}

impl Room {
    fn new() -> Self {
        Self { combs: [vec![1116, 1188, 1277, 1356], vec![1139, 1211, 1300, 1379]] }
    }

    fn process(&self, input: &[f32]) -> Vec<(f32, f32)> {
        let channel = |delays: &[usize]| -> Vec<f32> {
            let mut out = vec![0.0_f32; input.len()];
            for &d in delays {
                let mut line = vec![0.0_f32; d];
                let mut damp = 0.0_f32;
                let mut idx = 0;
                for (o, &x) in out.iter_mut().zip(input) {
                    let y = line.get(idx).copied().unwrap_or(0.0);
                    damp = y * 0.55 + damp * 0.45;
                    if let Some(slot) = line.get_mut(idx) {
                        *slot = x + damp * 0.78;
                    }
                    idx = (idx + 1) % d;
                    *o += y * 0.25;
                }
            }
            for &(d, g) in &[(556usize, 0.5_f32), (441, 0.5)] {
                let mut line = vec![0.0_f32; d];
                let mut idx = 0;
                for o in &mut out {
                    let delayed = line.get(idx).copied().unwrap_or(0.0);
                    let y = -*o * g + delayed;
                    if let Some(slot) = line.get_mut(idx) {
                        *slot = *o + delayed * g;
                    }
                    idx = (idx + 1) % d;
                    *o = y;
                }
            }
            out
        };
        let l = channel(&self.combs[0]);
        let r = channel(&self.combs[1]);
        l.into_iter().zip(r).collect()
    }
}

fn tap(f: f32, soft: bool, pan: f32, rng: &mut Rng) -> Vec<f32> {
    let k = if soft { 0.55 } else { 1.0 };
    let f = f * if soft { 0.5 } else { 1.0 };
    let mut v = Voice::new(0.5);
    v.partial(f, 0.11 * k, if soft { 0.16 } else { 0.24 }, 0.0, 0.004, 1.012);
    v.partial(f * 2.0, 0.02 * k, if soft { 0.08 } else { 0.12 }, 0.0, 0.004, 1.0);
    v.partial(f * 3.93, 0.018 * k, 0.05, 0.0, 0.004, 1.0); // ahşabın parlak üst tonu, hemen söner
    v.touch(f * 4.0, 0.02 * k, 0.025, 0.0, rng);
    v.finish(pan, if soft { 0.6 } else { 0.9 })
}

fn build_bank() -> Bank {
    let mut rng = Rng(0x2545_F491_4F6C_DD1D);
    let mut taps = Vec::new();
    let mut soft_taps = Vec::new();
    for (i, &f) in TAP_NOTES.iter().enumerate() {
        let pan = (i as f32 - 2.0) * 0.04;
        taps.push(tap(f, false, pan, &mut rng));
        soft_taps.push(tap(f, true, pan, &mut rng));
    }
    let slide = |back: bool, rng: &mut Rng| {
        let mut v = Voice::new(0.9);
        let (a, b) = if back { (2600.0, 500.0) } else { (500.0, 2600.0) };
        v.breath(a, b, rng);
        let (f, glide) = if back { (587.33, 1.06) } else { (739.99, 0.94) };
        v.partial(f, 0.018, 0.35, 0.1, 0.03, glide);
        v.finish(if back { -0.15 } else { 0.15 }, 0.8)
    };
    let slide_forward = slide(false, &mut rng);
    let slide_back = slide(true, &mut rng);
    let mut chime = Voice::new(2.6);
    for (f, delay, gain) in [(659.25, 0.0, 0.05), (987.77, 0.11, 0.04)] {
        chime.partial(f, gain, 1.6, delay, 0.006, 1.0);
        chime.partial(f * 2.0, gain * 0.35, 0.9, delay, 0.006, 1.0);
        chime.partial(f * 2.76, gain * 0.16, 0.45, delay, 0.004, 1.0);
        chime.partial(f * 5.4, gain * 0.05, 0.16, delay, 0.002, 1.0);
        chime.touch(f * 3.0, gain * 0.25, 0.025, delay, &mut rng);
    }
    Bank { taps, soft_taps, slide_forward, slide_back, chime: chime.finish(0.0, 1.4) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sounds_are_quiet_stereo_and_short() {
        let bank = build_bank();
        let all = bank.taps.iter().chain(&bank.soft_taps).chain([&bank.slide_forward, &bank.slide_back, &bank.chime]);
        for s in all {
            assert!(s.len() % 2 == 0 && !s.is_empty());
            assert!(s.len() < RATE as usize * 2 * 4, "ses 4 sn'den kısa");
            let peak = s.iter().fold(0.0_f32, |m, x| m.max(x.abs()));
            assert!(peak > 0.005 && peak < 0.6, "tepe {peak}");
            assert!(s.iter().all(|x| x.is_finite()));
        }
    }
}
