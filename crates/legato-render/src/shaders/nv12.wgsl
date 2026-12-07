// Sahne → NV12 (BT.709, sınırlı aralık) dönüşümü. Video kodlayıcılarının doğrudan
// kullandığı biçim; işlemcide renk dönüşümü gerekmez ve okunan veri 2,7 kat küçülür.
//
// Y düzlemi: tam çözünürlük, tek kanal. UV düzlemi: yarım çözünürlük, iki kanal
// (2×2 blok ortalaması).

@group(0) @binding(0) var scene: texture_2d<f32>;

// Sahne dokusu sRGB biçiminde; okununca doğrusal değer gelir. Video R'G'B'
// (gama kodlu) değerle çalıştığı için sRGB'ye geri kodlanır.
fn encode_srgb(c: vec3f) -> vec3f {
    let lo = c * 12.92;
    let hi = 1.055 * pow(max(c, vec3f(0.0)), vec3f(1.0 / 2.4)) - 0.055;
    return select(hi, lo, c <= vec3f(0.0031308));
}

fn rgb_at(p: vec2i) -> vec3f {
    let size = vec2i(textureDimensions(scene));
    return encode_srgb(textureLoad(scene, clamp(p, vec2i(0), size - 1), 0).rgb);
}

fn luma(c: vec3f) -> f32 {
    return dot(c, vec3f(0.2126, 0.7152, 0.0722));
}

// Ekranı kaplayan tek üçgen.
@vertex
fn vs_full(@builtin(vertex_index) vi: u32) -> @builtin(position) vec4f {
    let uv = vec2f(f32((vi << 1u) & 2u), f32(vi & 2u));
    return vec4f(uv * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fs_y(@builtin(position) pos: vec4f) -> @location(0) f32 {
    let c = rgb_at(vec2i(pos.xy));
    return (16.0 + 219.0 * luma(c)) / 255.0;
}

@fragment
fn fs_uv(@builtin(position) pos: vec4f) -> @location(0) vec2f {
    let p = vec2i(pos.xy) * 2;
    let c = (rgb_at(p) + rgb_at(p + vec2i(1, 0)) + rgb_at(p + vec2i(0, 1)) + rgb_at(p + vec2i(1, 1))) * 0.25;
    let y = luma(c);
    let cb = (c.b - y) / 1.8556;
    let cr = (c.r - y) / 1.5748;
    return vec2f((128.0 + 224.0 * cb) / 255.0, (128.0 + 224.0 * cr) / 255.0);
}
