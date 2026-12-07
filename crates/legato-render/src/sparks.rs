//! Vuruş noktalarından yükselen ışık tozu ve ışık izleri.
//!
//! - **Toz**: çok sayıda, bir iki piksellik, titreşen ışık zerresi. Vuruş anında
//!   küçük bir bulut halinde saçılır, nota tutuldukça akmaya devam eder ve
//!   girdaplı bir akış alanında süzülerek kıvrılan toz sütunları oluşturur.
//!   Zerrelerin çoğu toz renginde, bir kısmı ikinci (vurgu) renktedir.
//! - **Işık izleri**: vuruşta ve tutulan notada ara ara fırlayan, ince uzun,
//!   başı parlak kuyrukluyıldızlar.
//! - **Kıvılcım**, **bokeh**, **yıldız**, **kabarcık** ve **yaprak**: diğer efektlerin
//!   kendi parçacıkları (bkz. `Kind`). Seçili efektler `effect_mix` ile harmanlanır.
//!
//! Akış alanı, birkaç oktavlı sinüs potansiyelinin "curl"üdür: sıkıştırılamaz
//! (diverjansı sıfır) ve girdaplıdır. Aynı notadan farklı anlarda çıkan zerreler
//! aynı alanda süzüldüğü için tek tek rastgele noktalar yerine birlikte kıvrılan
//! sütunlar oluşur.
//!
//! Parçacıkların saklı durumu yoktur: her biri nota bilgisi ve "şu an"ın saf
//! bir fonksiyonudur. Sonuçları:
//! - Önizlemede ileri/geri sarmada aynı görüntü; 30 ve 120 FPS videoda aynı an.
//! - Render istenen herhangi bir kareden başlayabilir.
//! - İşlemcide hesaplanır, GPU'da tek çizimle çizilir: hesaplama gölgelendiricisi
//!   olmayan eski OpenGL kartlarında da çalışır.

use std::f32::consts::{PI, TAU};

use bytemuck::{Pod, Zeroable};
use legato_core::Timeline;

use crate::layout::Layout;
#[cfg(test)]
use crate::style::Effects;
use crate::style::{ParticleEffect, Sparks};

/// Aynı anda çizilebilecek en fazla parçacık (bellek baştan ayrılır).
pub const CAPACITY: usize = 49_152;
/// Uzun tutulan notalarda sürekli akışın en uzun süresi (saniye).
const MAX_EMIT: f64 = 2.5;
/// Işık izinin en uzun ömrü (saniye).
const STREAK_LIFE: f32 = 0.85;
/// Zerrelerin vurgu renginde olanlarının oranı.
const ACCENT_SHARE: f32 = 0.3;

/// Gölgelendiricideki parçacık türleri.
const KIND_DUST: f32 = 0.0;
const KIND_STREAK: f32 = 1.0;
const KIND_BOKEH: f32 = 2.0;
const KIND_STAR: f32 = 3.0;
const KIND_RING: f32 = 4.0;
const KIND_BUBBLE: f32 = 5.0;
const KIND_PETAL: f32 = 6.0;
/// Uzun ömürlü parçacıkların (bokeh) en uzun ömrü.
const LONG_LIFE: f32 = 4.2;
/// Kıvılcım ömrü (sn).
const FIRE_LIFE: f32 = 1.5;
/// Yıldız ömrü (sn).
const STAR_LIFE: f32 = 3.0;
/// Kabarcık ömrü (sn).
const BUBBLE_LIFE: f32 = 3.6;
/// Yaprak ömrü (sn).
const PETAL_LIFE: f32 = 3.4;

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct SparkInstance {
    /// Merkez (piksel) ve iz ekseninin yarısı (hız yönünde; nokta için 0).
    pub pos_axis: [f32; 4],
    /// x: yarıçap / yarı kalınlık (piksel), y: tür (`KIND_*`), z: tohum, w: yaş oranı.
    pub shape: [f32; 4],
    /// Işık rengi (şiddet dahil).
    pub color: [f32; 4],
}

/// Tohumlu karma (splitmix64): aynı girdi her zaman aynı sayıyı verir.
fn hash(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

/// [0, 1) aralığında belirlenimci rastgele sayı.
fn rand(note: usize, k: u64, salt: u64) -> f32 {
    let h = hash((note as u64).wrapping_mul(0x1000_0001) ^ k.wrapping_mul(0x9E37) ^ salt.wrapping_mul(0x5851_F42D));
    (h >> 40) as f32 / (1u64 << 24) as f32
}

/// İki rastgele sayıdan yaklaşık normal dağılımlı (−1…1, ortası yoğun) sayı.
fn spread(a: f32, b: f32) -> f32 {
    a + b - 1.0
}

/// Girdap alanının oktavları: (dalga sayısı, genlik, açısal hız, yön açısı, faz) —
/// ekran yüksekliğine göre.
const OCTAVES: [(f32, f32, f32, f32, f32); 6] = [
    (4.5, 1.0, 0.40, 0.55, 0.0),
    (5.2, 1.0, -0.33, 2.20, 1.7),
    (10.0, 0.55, 0.75, 1.30, 3.1),
    (11.5, 0.55, -0.65, 3.70, 0.4),
    (21.0, 0.28, 1.20, 0.20, 2.2),
    (24.0, 0.28, -1.00, 2.90, 5.3),
];

/// Bir oktavın önceden hesaplanmış dalga vektörü.
#[derive(Debug, Clone, Copy)]
struct Wave {
    kx: f32,
    ky: f32,
    amp: f32,
    omega: f32,
    phase: f32,
}

/// Parçacığın türü ve doğuş anı.
#[derive(Debug, Clone, Copy)]
enum Kind {
    /// Vuruş anında saçılan toz bulutu.
    Puff,
    /// Nota tutuldukça akan toz.
    Dust,
    /// Işık izi.
    Streak,
    /// Havai fişek kıvılcımı: dört yana saçılır, yerçekimiyle kavis çizer.
    Firework,
    /// Kısa yükselip düşen sıcak kor.
    Ember,
    /// Yavaş süzülen büyük yumuşak ışık diski.
    Bokeh,
    /// Dört kollu yıldız parıltısı.
    Star,
    /// Vuruş halkası.
    Ring,
    /// Yalpalayarak yükselen saydam kabarcık.
    Bubble,
    /// Dönerek süzülen ışık yaprağı.
    Petal,
}

/// Parçacık hesaplayıcısı; çıktı tamponu her karede yeniden kullanılır.
#[derive(Debug)]
pub struct SparkField {
    cfg: Sparks,
    /// Vurgu rengi (doğrusal, en parlak kanal 1).
    accent: [f32; 4],
    waves: [Wave; 6],
    out: Vec<SparkInstance>,
    /// Her notada yeniden kullanılan doğuş listesi: (kimlik, doğuş anı, tür).
    spawns: Vec<(u64, f64, Kind)>,
}

/// Bir parçacığın hareket koşulları.
#[derive(Debug, Clone, Copy)]
struct Motion {
    p0: (f32, f32),
    v0: (f32, f32),
    /// İlk itkinin sönme hızı (1/sn).
    drag: f32,
    /// Sabit yükselme hızı (piksel/sn; yukarı negatif).
    lift: f32,
    /// Girdabın bu parçacığa etkisi.
    swirl: f32,
    spawn: f64,
    age: f32,
}

impl SparkField {
    /// `accent`: vurgu renginin doğrusal değeri (ayarda renk verilmemişse kullanılır).
    #[must_use]
    pub fn new(cfg: Sparks, accent: [f32; 4]) -> Self {
        let waves = OCTAVES.map(|(k, amp, omega, theta, phase)| Wave {
            kx: k * theta.cos(),
            ky: k * theta.sin(),
            amp,
            omega,
            phase,
        });
        let accent = cfg.accent.map_or(accent, |c| crate::style::normalize_light(c.to_linear()));
        Self { cfg, accent, waves, out: Vec::with_capacity(CAPACITY), spawns: Vec::with_capacity(1024) }
    }

    /// Akış hızı (normalize birimde): potansiyelin curl'ü → diverjansı sıfır, girdaplı.
    fn flow(&self, x: f32, y: f32, t: f32) -> (f32, f32) {
        let (mut vx, mut vy) = (0.0, 0.0);
        for w in &self.waves {
            let c = (w.kx * x + w.ky * y + w.omega * t + w.phase).cos() * w.amp;
            // ψ = Σ a·sin(k·p + ωt + φ)  →  v = (∂ψ/∂y, −∂ψ/∂x)
            vx += c * w.ky;
            vy -= c * w.kx;
        }
        (vx, vy)
    }

    /// Toz zerresinin en uzun ömrü.
    fn dust_life(&self) -> f32 {
        self.cfg.life.max(0.05) * 1.25
    }

    /// Doğuştan şu ana kadar akış alanında ilerletir; (konum, hız) döndürür.
    fn simulate(&self, m: Motion, h: f32) -> ((f32, f32), (f32, f32)) {
        let speed = self.cfg.turbulence * h * 0.011 * m.swirl;
        // Yaşlı parçacıklar daha uzun yol aldığı için daha çok adımla ilerletilir.
        let steps = (3.0 + m.age * 2.5).min(9.0) as u32;
        let dt = m.age / steps as f32;
        let (mut x, mut y) = m.p0;
        let mut vel = m.v0;
        for i in 0..steps {
            let tau = (i as f32 + 0.5) * dt;
            let t = (m.spawn + f64::from(tau)) as f32;
            let impulse = (-m.drag * tau).exp();
            // Girdap doğuştan kısa süre sonra devreye girer (klavyeden düzgün çıkış).
            let (fx, fy) = self.flow(x / h, y / h, t);
            let swirl = speed * (tau * 3.0).min(1.0);
            vel = (m.v0.0 * impulse + fx * swirl, m.v0.1 * impulse + m.lift + fy * swirl);
            x += vel.0 * dt;
            y += vel.1 * dt;
        }
        ((x, y), vel)
    }

    /// `t` anındaki parçacıklar. `colors`: notaların doğrusal renkleri.
    pub fn fill(&mut self, t: f64, timeline: &Timeline, colors: &[[f32; 4]], layout: &Layout) -> &[SparkInstance] {
        self.out.clear();
        let c = self.cfg;
        let dust_life = self.dust_life();
        let max_life = f64::from(dust_life.max(STREAK_LIFE).max(LONG_LIFE).max(BUBBLE_LIFE).max(PETAL_LIFE));
        let notes = timeline.notes();
        let range = timeline.visible_range(t - max_life, t + 1e-6);
        let (ww, h, s) = (layout.white_w, layout.height, layout.scale);
        let tint = c.color.map(|rgb| crate::style::normalize_light(rgb.to_linear()));
        let accent = self.accent;
        let mix = effect_mix(c);

        for i in range {
            let (Some(n), Some(col)) = (notes.get(i), colors.get(i)) else { continue };
            if n.start > t || n.start + MAX_EMIT.min(n.end - n.start) + max_life < t {
                continue;
            }
            let main = tint.unwrap_or(*col);
            let (x, w) = layout.note_column(n.pitch);
            let cx = x + w * 0.5;
            let emit_end = n.end.min(n.start + MAX_EMIT).min(t);

            let mut spawns = std::mem::take(&mut self.spawns);
            spawns.clear();
            // Sabit hızlı akış: yalnızca şu an hâlâ yaşıyor olabilecek doğuşlar.
            let stream = |rate: f64, life: f32, salt: u64, kind: Kind, spawns: &mut Vec<(u64, f64, Kind)>| {
                if rate <= 0.0 {
                    return;
                }
                let first = ((t - f64::from(life) - n.start) * rate).floor().max(0.0) as u64;
                let last = ((emit_end - n.start) * rate).floor();
                if last < 0.0 {
                    return;
                }
                for k in first..=last as u64 {
                    let jitter = f64::from(rand(i, k, salt));
                    spawns.push((salt * 1_000_000 + k, n.start + (k as f64 + jitter) / rate, kind));
                }
            };
            let burst = |share: f32,
                         count: f32,
                         life: f32,
                         base: u64,
                         gap: f64,
                         kind: Kind,
                         spawns: &mut Vec<(u64, f64, Kind)>| {
                if share > 0.0 && t - n.start < f64::from(life) {
                    for k in 0..(count * share).round() as u64 {
                        spawns.push((base + k, n.start + k as f64 * gap, kind));
                    }
                }
            };
            let amount = c.rate.max(0.0) / Sparks::default().rate;
            burst(mix.dust, c.burst as f32, dust_life, 0, 0.0015, Kind::Puff, &mut spawns);
            burst(mix.streak, c.streaks as f32, STREAK_LIFE, 500_000, 0.015, Kind::Streak, &mut spawns);
            // Ölçülü sayılar: hızlı pasajlarda bile sahne görünür kalır.
            burst(mix.fire, 26.0 * amount, FIRE_LIFE, 600_000, 0.002, Kind::Firework, &mut spawns);
            burst(mix.bokeh, 2.0 * amount, LONG_LIFE, 700_000, 0.05, Kind::Bokeh, &mut spawns);
            burst(mix.star, 4.0 * amount, STAR_LIFE, 800_000, 0.04, Kind::Star, &mut spawns);
            burst(mix.bubble, 3.0 * amount, BUBBLE_LIFE, 1_000_000, 0.06, Kind::Bubble, &mut spawns);
            burst(mix.petal, 4.0 * amount, PETAL_LIFE, 1_100_000, 0.03, Kind::Petal, &mut spawns);
            if c.ring && t - n.start < 0.6 {
                spawns.push((900_000, n.start, Kind::Ring));
            }
            let rate = f64::from(c.rate.max(0.0));
            stream(rate * f64::from(mix.dust), dust_life, 1, Kind::Dust, &mut spawns);
            stream(f64::from(c.streak_rate.max(0.0) * mix.streak), STREAK_LIFE, 2, Kind::Streak, &mut spawns);
            stream(rate * 0.035 * f64::from(mix.ember), 1.6, 3, Kind::Ember, &mut spawns);
            stream(rate * 0.006 * f64::from(mix.bokeh), LONG_LIFE, 4, Kind::Bokeh, &mut spawns);
            stream(rate * 0.014 * f64::from(mix.star), STAR_LIFE, 5, Kind::Star, &mut spawns);
            // Tutulan notada ara ara küçük kıvılcım fışkırması.
            stream(rate * 0.03 * f64::from(mix.fire), FIRE_LIFE, 6, Kind::Firework, &mut spawns);
            stream(rate * 0.009 * f64::from(mix.bubble), BUBBLE_LIFE, 7, Kind::Bubble, &mut spawns);
            stream(rate * 0.012 * f64::from(mix.petal), PETAL_LIFE, 8, Kind::Petal, &mut spawns);

            for &(k, spawn, kind) in &spawns {
                if self.out.len() >= CAPACITY {
                    break;
                }
                let age = (t - spawn) as f32;
                let r = |salt: u64| rand(i, k, salt + 11);
                let p0 = (cx + (r(5) - 0.5) * w * 0.85, layout.keyboard_y - r(6) * 2.0 * s);
                match kind {
                    Kind::Puff | Kind::Dust => {
                        let life = c.life * (0.55 + 0.7 * r(1));
                        if !(0.0..life).contains(&age) {
                            continue;
                        }
                        let up = c.rise * h * (0.8 + 0.4 * r(2));
                        let (v0, drag) = if matches!(kind, Kind::Puff) {
                            // Yukarı yarım daireye saçılır, hızla yavaşlar: vuruştaki küçük toz patlaması.
                            let a = PI * (0.08 + 0.84 * r(3));
                            let v = h * 0.24 * (0.2 + 0.8 * r(4) * r(4));
                            ((v * a.cos() * 0.8, -v * a.sin()), 4.5)
                        } else {
                            ((ww * 0.5 * (r(3) - 0.5), -up * 0.9), 2.2)
                        };
                        let m = Motion { p0, v0, drag, lift: -up, swirl: 1.0, spawn, age };
                        let (mut pos, _) = self.simulate(m, h);
                        // Yayılma: sütun yükseldikçe kalınlaşır, zerreler birbirinden ayrılır.
                        let diffuse = ww * (0.05 + 0.22 * age);
                        pos.0 += spread(r(7), r(8)) * diffuse;
                        pos.1 += spread(r(9), r(10)) * diffuse * 0.6;
                        if pos.1 < -ww * 2.0 || pos.1 > layout.keyboard_y + 2.0 {
                            continue;
                        }
                        let f = age / life;
                        let fade = (age / 0.06).min(1.0) * (1.0 - f).powf(1.3);
                        // Titreşim: her zerre kendi hızında parlayıp söner; bazıları parıltı.
                        let wave = 0.5 + 0.5 * (age * (5.0 + 13.0 * r(11)) + r(12) * TAU).sin();
                        let twinkle = 0.35 + 0.65 * wave * wave;
                        let glint = if r(13) > 0.94 { 1.9 } else { 1.0 };
                        let base = if r(14) < ACCENT_SHARE { accent } else { main };
                        let radius = c.size.max(0.1) * s * (0.7 + 0.8 * r(15));
                        // Pikselden küçük zerre: boyut en az 0,75 px, ışık alanla orantılı azalır.
                        let (radius, energy) =
                            if radius < 0.75 { (0.75, (radius / 0.75).powi(2)) } else { (radius, 1.0) };
                        let k = 3.4 * fade * twinkle * glint * energy;
                        self.out.push(SparkInstance {
                            pos_axis: [pos.0, pos.1, 0.0, 0.0],
                            shape: [radius, KIND_DUST, r(16), f],
                            color: [base[0] * k, base[1] * k, base[2] * k, 1.0],
                        });
                    }
                    Kind::Streak => {
                        let life = STREAK_LIFE * (0.45 + 0.55 * r(1));
                        if !(0.0..life).contains(&age) {
                            continue;
                        }
                        let v0 = ((r(3) - 0.5) * h * 0.3, -h * (0.45 + 0.6 * r(2)));
                        let m = Motion { p0, v0, drag: 1.7, lift: -h * 0.06, swirl: 0.5, spawn, age };
                        let (pos, vel) = self.simulate(m, h);
                        if pos.1 < -h * 0.1 {
                            continue;
                        }
                        let f = age / life;
                        let fade = (age / 0.02).min(1.0) * (1.0 - f).powf(1.2);
                        let speed = (vel.0 * vel.0 + vel.1 * vel.1).sqrt();
                        let half_len = (speed * 0.03 * c.trail).min(h * 0.045);
                        let (ux, uy) = if speed > 1e-3 { (vel.0 / speed, vel.1 / speed) } else { (0.0, -1.0) };
                        // Beyaza yakın, vurgu renginde ışık.
                        let k = 4.5 * fade;
                        let hot = |ch: f32| (ch * 0.65 + 0.35) * k;
                        self.out.push(SparkInstance {
                            pos_axis: [pos.0, pos.1, ux * half_len, uy * half_len],
                            shape: [(1.05 * s).max(0.8), KIND_STREAK, r(16), f],
                            color: [hot(accent[0]), hot(accent[1]), hot(accent[2]), 1.0],
                        });
                    }
                    Kind::Firework => {
                        let life = FIRE_LIFE * (0.5 + 0.5 * r(1));
                        if !(0.0..life).contains(&age) {
                            continue;
                        }
                        // Yukarı yarım daireye saçılır, alçak kalır; yerçekimi kısa bir kavis çizdirir
                        // (ekranın alt üçte birinden yukarı pek çıkmaz).
                        let a = PI * (0.12 + 0.76 * r(3));
                        let v = h * (0.32 + 0.5 * r(2) * (0.5 + 0.5 * r(4)));
                        let m = Motion {
                            p0: (cx, layout.keyboard_y - 2.0 * s),
                            v0: (v * a.cos(), -v * a.sin()),
                            drag: 1.5,
                            lift: h * 0.26,
                            swirl: 0.1,
                            spawn,
                            age,
                        };
                        let (pos, vel) = self.simulate(m, h);
                        let f = age / life;
                        let fade = (age / 0.015).min(1.0) * (1.0 - f).powf(1.3);
                        // Sönerken kısa çıtırtı: kıvılcım titreyerek biter.
                        let crackle =
                            if f > 0.55 { 0.55 + 0.45 * (age * (38.0 + 20.0 * r(11))).sin().abs() } else { 1.0 };
                        let speed = (vel.0 * vel.0 + vel.1 * vel.1).sqrt();
                        let half_len = (speed * 0.035 * c.trail).clamp(1.5 * s, h * 0.05);
                        let (ux, uy) = if speed > 1e-3 { (vel.0 / speed, vel.1 / speed) } else { (0.0, -1.0) };
                        let base = if r(14) < ACCENT_SHARE { accent } else { main };
                        let k = 6.0 * fade * crackle;
                        // Sıcak çekirdek: rengin üstüne beyaz karışır.
                        let hot = |ch: f32| (ch * 0.55 + 0.45) * k;
                        self.out.push(SparkInstance {
                            pos_axis: [pos.0, pos.1, ux * half_len, uy * half_len],
                            shape: [(1.15 * s).max(0.9), KIND_STREAK, r(16), f],
                            color: [hot(base[0]), hot(base[1]), hot(base[2]), 1.0],
                        });
                    }
                    Kind::Ember => {
                        let life = 1.6 * (0.5 + 0.5 * r(1));
                        if !(0.0..life).contains(&age) {
                            continue;
                        }
                        let v0 = ((r(3) - 0.5) * h * 0.12, -h * (0.18 + 0.25 * r(2)));
                        let m = Motion { p0, v0, drag: 0.8, lift: h * 0.16, swirl: 0.4, spawn, age };
                        let (pos, _) = self.simulate(m, h);
                        let f = age / life;
                        let flicker = 0.6 + 0.4 * (age * (11.0 + 9.0 * r(11)) + r(12) * TAU).sin();
                        let k = 2.4 * (age / 0.05).min(1.0) * (1.0 - f).powf(1.2) * flicker;
                        let hot = |ch: f32| (ch * 0.7 + 0.3) * k;
                        self.out.push(SparkInstance {
                            pos_axis: [pos.0, pos.1, 0.0, 0.0],
                            shape: [(c.size * 1.6 * s * (0.7 + 0.6 * r(15))).max(0.8), KIND_DUST, r(16), f],
                            color: [hot(main[0]), hot(main[1]), hot(main[2]), 1.0],
                        });
                    }
                    Kind::Bokeh => {
                        let life = LONG_LIFE * (0.6 + 0.4 * r(1));
                        if !(0.0..life).contains(&age) {
                            continue;
                        }
                        let up = c.rise * h * (0.35 + 0.3 * r(2));
                        let v0 = ((r(3) - 0.5) * ww * 2.5, -up);
                        let m = Motion { p0, v0, drag: 0.9, lift: -up * 0.8, swirl: 0.6, spawn, age };
                        let (pos, _) = self.simulate(m, h);
                        let f = age / life;
                        let fade = (age / 0.45).min(1.0) * (1.0 - f).powf(1.4);
                        let base = if r(14) < 0.4 { accent } else { main };
                        let radius = s * (5.0 + 12.0 * r(15) * r(15)) * c.size.max(0.1) / 0.65;
                        let k = 0.26 * fade;
                        self.out.push(SparkInstance {
                            pos_axis: [pos.0, pos.1, 0.0, 0.0],
                            shape: [radius, KIND_BOKEH, r(16), f],
                            color: [base[0] * k, base[1] * k, base[2] * k, 1.0],
                        });
                    }
                    Kind::Star => {
                        let life = STAR_LIFE * (0.55 + 0.45 * r(1));
                        if !(0.0..life).contains(&age) {
                            continue;
                        }
                        // Yavaşça süzülüp yükselir, geniş bir alana dağılır.
                        let up = c.rise * h * (0.45 + 0.5 * r(2));
                        let v0 = ((r(3) - 0.5) * ww * 5.0, -up * 1.8);
                        let m = Motion { p0, v0, drag: 1.6, lift: -up * 0.45, swirl: 0.5, spawn, age };
                        let (pos, _) = self.simulate(m, h);
                        let f = age / life;
                        // Belirgin parıldama: yıldız kısa anlarda parlayıp söner.
                        let wave = 0.5 + 0.5 * (age * (3.0 + 4.0 * r(11)) + r(12) * TAU).sin();
                        let pulse = 0.25 + 0.75 * wave * wave;
                        let fade = (age / 0.12).min(1.0) * (1.0 - f).powf(1.2);
                        let base = if r(14) < ACCENT_SHARE { accent } else { main };
                        let arm = s * (9.0 + 14.0 * r(15) * r(15)) * (0.6 + 0.4 * pulse) * c.size.max(0.1) / 0.65;
                        let k = 3.0 * fade * pulse;
                        let hot = |ch: f32| (ch * 0.75 + 0.25) * k;
                        self.out.push(SparkInstance {
                            pos_axis: [pos.0, pos.1, 0.0, 0.0],
                            shape: [arm, KIND_STAR, r(16), f],
                            color: [hot(base[0]), hot(base[1]), hot(base[2]), 1.0],
                        });
                    }
                    Kind::Ring => {
                        let life = 0.6;
                        if !(0.0..life).contains(&age) {
                            continue;
                        }
                        let f = age / life;
                        let radius = ww * (0.4 + 3.6 * f.powf(0.6));
                        let k = 1.8 * (1.0 - f).powi(2);
                        self.out.push(SparkInstance {
                            // Eksen alanı halkada: x = kalınlık, y = basıklık (dikey / yatay).
                            pos_axis: [cx, layout.keyboard_y, (1.3 * s).max(0.9), 0.32],
                            shape: [radius, KIND_RING, 0.0, f],
                            color: [main[0] * k, main[1] * k, main[2] * k, 1.0],
                        });
                    }
                    Kind::Bubble => {
                        let life = BUBBLE_LIFE * (0.6 + 0.4 * r(1));
                        if !(0.0..life).contains(&age) {
                            continue;
                        }
                        // Kaldırma kuvvetiyle giderek hızlanarak yükselir; girdap az etkiler.
                        let up = c.rise * h * (0.5 + 0.4 * r(2));
                        let v0 = ((r(3) - 0.5) * ww * 1.5, -up * 0.6);
                        let m = Motion { p0, v0, drag: 1.2, lift: -up * (0.7 + 0.25 * age), swirl: 0.3, spawn, age };
                        let (mut pos, _) = self.simulate(m, h);
                        // Yalpalama: kabarcık sağa sola salınarak çıkar.
                        let radius = s * (5.0 + 9.0 * r(15) * r(15)) * c.size.max(0.1) / 0.65;
                        pos.0 += (age * (2.2 + 1.6 * r(11)) + r(12) * TAU).sin() * radius * 0.9;
                        if pos.1 < -radius * 2.0 {
                            continue;
                        }
                        let f = age / life;
                        // Doğarken büyür, sonunda kısa bir parlamayla patlar.
                        let grow = (age / 0.25).min(1.0);
                        let pop = if f > 0.9 { 1.0 + 3.0 * ((f - 0.9) / 0.1) } else { 1.0 };
                        let fade = grow * if f > 0.9 { 1.0 - (f - 0.9) / 0.1 } else { 1.0 };
                        let base = if r(14) < ACCENT_SHARE { accent } else { main };
                        let k = 1.1 * fade * pop.min(2.0);
                        self.out.push(SparkInstance {
                            pos_axis: [pos.0, pos.1, 0.0, 0.0],
                            shape: [radius * (0.6 + 0.4 * grow) * (1.0 + 0.15 * (pop - 1.0)), KIND_BUBBLE, r(16), f],
                            color: [base[0] * k, base[1] * k, base[2] * k, 1.0],
                        });
                    }
                    Kind::Petal => {
                        let life = PETAL_LIFE * (0.6 + 0.4 * r(1));
                        if !(0.0..life).contains(&age) {
                            continue;
                        }
                        // Vuruşta yukarı savrulur, sonra girdapta süzülerek yavaşça alçalır.
                        let a = PI * (0.2 + 0.6 * r(3));
                        let v = h * (0.25 + 0.3 * r(2));
                        let m = Motion {
                            p0,
                            v0: (v * a.cos() * 0.7, -v * a.sin()),
                            drag: 1.4,
                            lift: h * 0.035,
                            swirl: 1.2,
                            spawn,
                            age,
                        };
                        let (pos, _) = self.simulate(m, h);
                        if pos.1 > layout.keyboard_y + 4.0 * s {
                            continue;
                        }
                        let f = age / life;
                        let fade = (age / 0.15).min(1.0) * (1.0 - f).powf(1.1);
                        // Dönüş (düzlemde) ve takla (yaprağın ekseni etrafında): takla genişliği daraltır.
                        let spin = r(4) * TAU + age * (1.5 + 2.5 * r(5)) * if r(6) < 0.5 { -1.0 } else { 1.0 };
                        let flip = 0.2 + 0.8 * (age * (2.0 + 3.0 * r(7)) + r(8) * TAU).cos().abs();
                        let length = s * (10.0 + 8.0 * r(15)) * c.size.max(0.1) / 0.65;
                        let base = if r(14) < 0.45 { accent } else { main };
                        // Yüzü ışığa döndükçe parlar.
                        let k = 1.8 * fade * (0.55 + 0.45 * flip);
                        self.out.push(SparkInstance {
                            // Eksen: yaprağın yönü, uzunluğu takla oranı (0,2–1).
                            pos_axis: [pos.0, pos.1, spin.cos() * flip, spin.sin() * flip],
                            shape: [length, KIND_PETAL, r(16), f],
                            color: [base[0] * k, base[1] * k, base[2] * k, 1.0],
                        });
                    }
                }
            }
            self.spawns = spawns;
            if self.out.len() >= CAPACITY {
                break;
            }
        }
        &self.out
    }
}

/// Parçacık türlerinin oranları (0 = yok). Bir efekt birden çok türü kullanabilir
/// (ör. kıvılcım = havai fişek + kor).
#[derive(Debug, Clone, Copy, Default)]
struct Mix {
    dust: f32,
    streak: f32,
    fire: f32,
    ember: f32,
    bokeh: f32,
    star: f32,
    bubble: f32,
    petal: f32,
}

/// Seçili efektlerin karışımı. Her efektin kendi karakteri vardır; birden çok efekt
/// seçildiğinde toplam yoğunluk efekt sayısının kareköküne bölünür: sahne kalabalıklaşmaz,
/// her biri görünür kalır.
fn effect_mix(c: Sparks) -> Mix {
    let k = 1.0 / (c.effects.count().max(1) as f32).sqrt();
    let mut m = Mix::default();
    for e in c.effects.iter() {
        match e {
            ParticleEffect::Dust => {
                m.dust += k;
                m.streak += 0.6 * k;
            }
            ParticleEffect::Sparks => {
                m.fire += k;
                m.ember += k;
            }
            ParticleEffect::Bokeh => {
                m.dust += 0.2 * k;
                m.bokeh += k;
            }
            ParticleEffect::Stars => m.star += k,
            ParticleEffect::Bubbles => m.bubble += k,
            ParticleEffect::Petals => m.petal += k,
        }
    }
    m
}

#[cfg(test)]
#[allow(clippy::indexing_slicing)]
mod tests {
    use legato_core::Note;

    use super::*;
    use crate::Style;

    const ACCENT: [f32; 4] = [0.5, 0.4, 1.0, 1.0];

    fn setup() -> (Timeline, Vec<[f32; 4]>, Layout) {
        let tl = Timeline::new(
            [
                Note { start: 1.0, end: 3.0, pitch: 60, velocity: 100, track: 0, channel: 0 },
                Note { start: 1.5, end: 1.6, pitch: 72, velocity: 100, track: 0, channel: 0 },
            ],
            [],
        );
        (tl, vec![[1.0, 0.2, 0.1, 1.0]; 2], Layout::new(1920, 1080, &Style::default()))
    }

    #[test]
    fn same_time_gives_same_sparks() {
        let (tl, colors, layout) = setup();
        let mut a = SparkField::new(Sparks::default(), ACCENT);
        let mut b = SparkField::new(Sparks::default(), ACCENT);
        // b önce başka anlara "sarılır": sonuç yine aynı olmalı (saklı durum yok).
        b.fill(2.7, &tl, &colors, &layout);
        b.fill(0.3, &tl, &colors, &layout);
        let x: Vec<[f32; 4]> = a.fill(1.8, &tl, &colors, &layout).iter().map(|s| s.pos_axis).collect();
        let y: Vec<[f32; 4]> = b.fill(1.8, &tl, &colors, &layout).iter().map(|s| s.pos_axis).collect();
        assert!(!x.is_empty());
        assert_eq!(x, y);
    }

    #[test]
    fn no_sparks_before_first_note_and_long_after() {
        let (tl, colors, layout) = setup();
        let mut f = SparkField::new(Sparks::default(), ACCENT);
        assert!(f.fill(0.9, &tl, &colors, &layout).is_empty());
        assert!(f.fill(10.0, &tl, &colors, &layout).is_empty());
    }

    #[test]
    fn dust_is_fine_and_both_colors_appear() {
        let (tl, colors, layout) = setup();
        let mut f = SparkField::new(Sparks::default(), ACCENT);
        let sparks = f.fill(2.0, &tl, &colors, &layout);
        let dust: Vec<&SparkInstance> = sparks.iter().filter(|s| s.shape[1] < 0.5).collect();
        assert!(dust.len() > 200, "toz sütunu yoğun olmalı: {}", dust.len());
        // Zerreler ince: 1080p'de birkaç pikselden büyük değil.
        assert!(dust.iter().all(|s| s.shape[0] <= 3.0));
        // Hem toz rengi (kırmızı ağırlıklı) hem vurgu rengi (mavi ağırlıklı) zerreler var.
        assert!(dust.iter().any(|s| s.color[0] > s.color[2]));
        assert!(dust.iter().any(|s| s.color[2] > s.color[0]));
    }

    #[test]
    fn every_effect_produces_its_own_particles() {
        let (tl, colors, layout) = setup();
        let kinds = |effect, ring| {
            let mut f = SparkField::new(Sparks { effects: Effects::only(effect), ring, ..Sparks::default() }, ACCENT);
            let mut k: Vec<u32> = f.fill(1.55, &tl, &colors, &layout).iter().map(|s| s.shape[1] as u32).collect();
            k.sort_unstable();
            k.dedup();
            k
        };
        assert!(kinds(ParticleEffect::Bokeh, false).contains(&2), "bokeh diskleri");
        assert!(kinds(ParticleEffect::Stars, false).contains(&3), "yıldızlar");
        assert!(kinds(ParticleEffect::Sparks, false).contains(&1), "kıvılcım izleri");
        assert!(kinds(ParticleEffect::Bubbles, false).contains(&5), "kabarcıklar");
        assert!(kinds(ParticleEffect::Petals, false).contains(&6), "yapraklar");
        assert!(kinds(ParticleEffect::Dust, true).contains(&4), "vuruş halkası");
        assert!(!kinds(ParticleEffect::Dust, false).contains(&4));
        for e in ParticleEffect::ALL {
            assert_eq!(ParticleEffect::from_id(e.id()), Some(e));
        }
        // Birlikte seçilen efektlerin parçacıkları birlikte çıkar.
        let mut both = Effects::only(ParticleEffect::Bokeh);
        assert!(both.toggle(ParticleEffect::Stars));
        let mut f = SparkField::new(Sparks { effects: both, ..Sparks::default() }, ACCENT);
        let k: Vec<u32> = f.fill(1.55, &tl, &colors, &layout).iter().map(|s| s.shape[1] as u32).collect();
        assert!(k.contains(&2) && k.contains(&3));
    }

    #[test]
    fn effect_sets_round_trip() {
        let mut e = Effects::default();
        assert!(!e.toggle(ParticleEffect::Dust), "son efekt çıkarılamaz");
        assert!(e.toggle(ParticleEffect::Sparks));
        assert_eq!(e.ids(), "toz,kivilcim");
        assert_eq!(Effects::parse(&e.ids()), Some(e));
        assert_eq!(Effects::parse("karisik"), Some(Effects::ALL));
        assert_eq!(Effects::parse("Yıldız"), Some(Effects::only(ParticleEffect::Stars)));
        assert_eq!(Effects::parse("Kabarcık+yaprak").map(Effects::count), Some(2));
        assert_eq!(Effects::parse("yok"), None);
    }

    #[test]
    fn particles_rise_and_capacity_is_respected() {
        let (tl, colors, layout) = setup();
        let mut f = SparkField::new(Sparks { rate: 1.0e5, burst: 50_000, ..Sparks::default() }, ACCENT);
        let sparks = f.fill(2.0, &tl, &colors, &layout);
        assert_eq!(sparks.len(), CAPACITY);
        // Parçacıkların büyük çoğunluğu klavye çizgisinin üstünde (yükselmiş) olmalı.
        let above = sparks.iter().filter(|s| s.pos_axis[1] < layout.keyboard_y).count();
        assert!(above * 10 >= sparks.len() * 9, "{above}/{}", sparks.len());
    }

    #[test]
    fn flow_field_is_divergence_free() {
        // Sıkıştırılamaz akış: sayısal diverjans ~0 (girdaplar kaynak/kuyu oluşturmaz).
        let f = SparkField::new(Sparks::default(), ACCENT);
        let e = 1e-3;
        for &(x, y, t) in &[(0.3_f32, 0.7_f32, 1.0_f32), (1.2, 0.1, 5.5), (0.0, 0.5, 0.0)] {
            let dvx = (f.flow(x + e, y, t).0 - f.flow(x - e, y, t).0) / (2.0 * e);
            let dvy = (f.flow(x, y + e, t).1 - f.flow(x, y - e, t).1) / (2.0 * e);
            assert!((dvx + dvy).abs() < 0.05, "diverjans {}", dvx + dvy);
        }
    }
}
