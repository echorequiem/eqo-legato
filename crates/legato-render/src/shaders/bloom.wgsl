// Işıma (bloom): dual-filter (Kawase) küçültme / büyütme zinciri ve son birleştirme.
// Zayıf GPU'larda ucuzdur: her seviye yarım çözünürlükte, 4–8 örnekle çalışır.

struct Params {
    // Kaynak dokunun bir pikselinin uv boyutu.
    texel: vec2f,
    // İlk küçültmede eşik (bu parlaklığın altı ışımaz) ve yumuşak geçiş genişliği.
    threshold: f32,
    knee: f32,
    // Birleştirmede ışıma şiddeti.
    intensity: f32,
    _pad0: f32,
    _pad1: f32,
    _pad2: f32,
};

@group(0) @binding(0) var src: texture_2d<f32>;
@group(0) @binding(1) var samp: sampler;
@group(0) @binding(2) var<uniform> p: Params;
// Yalnızca birleştirmede: ışıma dokusu.
@group(0) @binding(3) var glow: texture_2d<f32>;

struct FullOut {
    @builtin(position) pos: vec4f,
    @location(0) uv: vec2f,
};

@vertex
fn vs_full(@builtin(vertex_index) vi: u32) -> FullOut {
    let uv = vec2f(f32((vi << 1u) & 2u), f32(vi & 2u));
    var out: FullOut;
    out.pos = vec4f(uv * 2.0 - 1.0, 0.0, 1.0);
    out.uv = vec2f(uv.x, 1.0 - uv.y);
    return out;
}

fn tap(uv: vec2f) -> vec3f {
    return textureSampleLevel(src, samp, uv, 0.0).rgb;
}

// Yumuşak eşik: parlaklık eşiğin altındaysa yavaşça söner.
fn prefilter(c: vec3f) -> vec3f {
    let brightness = max(c.r, max(c.g, c.b));
    var soft = clamp(brightness - p.threshold + p.knee, 0.0, 2.0 * p.knee);
    soft = soft * soft / (4.0 * p.knee + 1e-4);
    let contribution = max(soft, brightness - p.threshold) / max(brightness, 1e-4);
    return c * max(contribution, 0.0);
}

fn downsample(uv: vec2f) -> vec3f {
    let h = p.texel * 0.5;
    var c = tap(uv) * 4.0;
    c += tap(uv + vec2f(-h.x, -h.y));
    c += tap(uv + vec2f(h.x, -h.y));
    c += tap(uv + vec2f(-h.x, h.y));
    c += tap(uv + vec2f(h.x, h.y));
    return c / 8.0;
}

@fragment
fn fs_prefilter(in: FullOut) -> @location(0) vec4f {
    return vec4f(prefilter(downsample(in.uv)), 1.0);
}

@fragment
fn fs_down(in: FullOut) -> @location(0) vec4f {
    return vec4f(downsample(in.uv), 1.0);
}

@fragment
fn fs_up(in: FullOut) -> @location(0) vec4f {
    let h = p.texel * 0.5;
    var c = tap(in.uv + vec2f(-h.x * 2.0, 0.0));
    c += tap(in.uv + vec2f(-h.x, h.y)) * 2.0;
    c += tap(in.uv + vec2f(0.0, h.y * 2.0));
    c += tap(in.uv + vec2f(h.x, h.y)) * 2.0;
    c += tap(in.uv + vec2f(h.x * 2.0, 0.0));
    c += tap(in.uv + vec2f(h.x, -h.y)) * 2.0;
    c += tap(in.uv + vec2f(0.0, -h.y * 2.0));
    c += tap(in.uv + vec2f(-h.x, -h.y)) * 2.0;
    // Toplamsal karışımla üst seviyeye eklenir.
    return vec4f(c / 12.0, 1.0);
}

// Yumuşak omuz: 0.8'e kadar doğrusal, sonra 1'e asimptotik yaklaşır.
fn shoulder(m: f32) -> f32 {
    let k = 0.8;
    return select(m, k + (1.0 - k) * (1.0 - exp(-(m - k) / (1.0 - k))), m > k);
}

// Renk tonunu koruyan ton eşleme: kanallar ayrı ayrı kırpılmaz (mor pembeye
// kaymaz), en parlak kanala göre birlikte ölçeklenir. Taşma miktarı kadar hafif
// beyaz çekirdek eklenir: neon tüp görünümü.
fn tonemap(x: vec3f) -> vec3f {
    let m = max(x.r, max(x.g, x.b));
    if m <= 0.8 {
        return x;
    }
    let s = shoulder(m);
    // Yalnızca çok parlak noktalar beyaza döner; normal nota rengi doygun kalır (doğrusal
    // ışıkta küçük bir beyaz karışımı bile rengi pastele çeviriyordu).
    let core = clamp((m - 1.8) * 0.12, 0.0, 0.22);
    return mix(x * (s / m), vec3f(s), core);
}

@fragment
fn fs_composite(in: FullOut) -> @location(0) vec4f {
    let scene = textureSampleLevel(src, samp, in.uv, 0.0).rgb;
    let bloom = textureSampleLevel(glow, samp, in.uv, 0.0).rgb;
    return vec4f(tonemap(scene + bloom * p.intensity), 1.0);
}
