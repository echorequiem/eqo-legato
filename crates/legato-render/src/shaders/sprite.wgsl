// Doku çizimi (arka plan görseli, başlık kartı). Grup 0 sahneyle ortaktır.

struct Globals {
    screen: vec2f,
    time: f32,
    px_per_sec: f32,
    keyboard_y: f32,
    white_w: f32,
    key_h: f32,
    black_h: f32,
    line_color: vec4f,
    look: vec4f,
};

struct Sprite {
    rect: vec4f,    // sol, üst, genişlik, yükseklik (piksel)
    tint: vec4f,    // rgb: renk çarpanı (ışık dahil), a: saydamlık
    params: vec4f,  // x: kenar karartması (vinyet) şiddeti, y: 1 = klavyeye bağlı (3B eğim)
};

@group(0) @binding(0) var<uniform> g: Globals;
@group(1) @binding(0) var tex: texture_2d<f32>;
@group(1) @binding(1) var samp: sampler;
@group(1) @binding(2) var<uniform> s: Sprite;

struct Out {
    @builtin(position) pos: vec4f,
    @location(0) uv: vec2f,
    // Ekrana göre konum (0–1): vinyet görselin değil ekranın kenarına göre.
    @location(1) screen_uv: vec2f,
};

@vertex
fn vs_sprite(@builtin(vertex_index) vi: u32) -> Out {
    let c = vec2f(f32(vi & 1u), f32(vi >> 1u));
    let p = s.rect.xy + c * s.rect.zw;
    var out: Out;
    out.pos = vec4f(p.x / g.screen.x * 2.0 - 1.0, 1.0 - p.y / g.screen.y * 2.0, 0.0, 1.0);
    // Klavyeye bağlı katman (tuş adları): 3B'de tuşlarla aynı eğimle genişler (scene.wgsl: vs_key).
    let tilt = clamp(g.look.w / 2.0, 0.0, 1.0);
    if s.params.y > 0.5 && tilt > 0.0 && p.y > g.keyboard_y {
        let v = clamp((p.y - g.keyboard_y) / max(g.key_h, 1.0), 0.0, 1.0);
        let w = 1.0 / (1.0 + 0.09 * tilt * v);
        let cx = g.screen.x * 0.5;
        let x = cx + (p.x - cx) / w;
        out.pos = vec4f(x / g.screen.x * 2.0 - 1.0, 1.0 - p.y / g.screen.y * 2.0, 0.0, 1.0) * w;
    }
    out.uv = c;
    out.screen_uv = p / g.screen;
    return out;
}

@fragment
fn fs_sprite(in: Out) -> @location(0) vec4f {
    let c = textureSample(tex, samp, in.uv);
    var rgb = c.rgb * s.tint.rgb;
    if s.params.x > 0.0 {
        let d = length((in.screen_uv - 0.5) * vec2f(2.0, 2.0)) * 0.7071;
        rgb *= 1.0 - s.params.x * smoothstep(0.35, 1.05, d);
    }
    let a = c.a * s.tint.a;
    // Önceden çarpılmış alfa.
    return vec4f(rgb * a, a);
}
