// Eqo Legato · sahne gölgelendiricileri: düşen notalar, klavye, ışıklar ve parçacıklar.
// Tüm koordinatlar piksel cinsindendir (sol üst = 0,0). Renkler doğrusal (linear) ve
// HDR'dır (1'in üstü ışıma üretir); çıktı önceden çarpılmış alfadır. Alfa = 0 olan
// çıktı toplamsal (ışık) karışım gibi davranır.

struct Globals {
    screen: vec2f,
    time: f32,
    px_per_sec: f32,
    keyboard_y: f32,
    white_w: f32,
    key_h: f32,
    black_h: f32,
    // Klavye çizgisi rengi (ışık çarpanı dahil); a = 0 ise çizilmez.
    line_color: vec4f,
    // x: nota içinin beyazlığı (0–1), y: köşe yuvarlaklığı (genişliğe oranı, 0–0.5),
    // z: klavye üstü buğu şiddeti, w: ayrılmış
    look: vec4f,
    // x: tuş arası boşluk (piksel), y: 1080p'ye göre ölçek, z: tuş ışık çarpanı, w: nota halesi
    misc: vec4f,
    // x: görünen ilk beyaz tuşun A0'dan uzaklığı (beyaz tuş biriminde)
    keys: vec4f,
};

struct KeyStates {
    // xyz: basılı tuşun (nota) rengi, w: 1 + vuruş parlaması (0 = basılı değil)
    color: array<vec4f, 128>,
};

@group(0) @binding(0) var<uniform> g: Globals;
@group(0) @binding(1) var<uniform> keys: KeyStates;

fn to_clip(p: vec2f) -> vec4f {
    return vec4f(p.x / g.screen.x * 2.0 - 1.0, 1.0 - p.y / g.screen.y * 2.0, 0.0, 1.0);
}

// 3B görünüm (g.look.w > 0): klavyenin üstündeki nota yolu uzağa doğru eğik bir düzlemdir.
// u = 0 klavyede, 1 ekranın tepesinde; düzlemin uzaklığı z = 1 + a·u. Ekranda yükseklik
// f(u) = u(1+a)/(1+a·u), yatay ölçek 1/z: notalar yaklaştıkça büyür ve hızlanır.
fn project(p: vec2f) -> vec2f {
    let a = g.look.w;
    if a <= 0.0 || p.y >= g.keyboard_y {
        return p;
    }
    let ky = max(g.keyboard_y, 1.0);
    let u = (ky - p.y) / ky;
    let z = 1.0 + a * u;
    let f = u * (1.0 + a) / z;
    let cx = g.screen.x * 0.5;
    return vec2f(cx + (p.x - cx) / z, ky - ky * f);
}

// project'in tersi: ekrandaki noktanın yol düzlemindeki (2B yerleşimdeki) yeri.
fn unproject(q: vec2f) -> vec2f {
    let a = g.look.w;
    let ky = max(g.keyboard_y, 1.0);
    let f = clamp((ky - q.y) / ky, 0.0, 1.0);
    let u = f / (1.0 + a - a * f);
    let z = 1.0 + a * u;
    let cx = g.screen.x * 0.5;
    return vec2f(cx + (q.x - cx) * z, ky - ky * u);
}

// Üçgen şeridi (4 köşe): 0=(0,0) 1=(1,0) 2=(0,1) 3=(1,1)
fn corner(vi: u32) -> vec2f {
    return vec2f(f32(vi & 1u), f32(vi >> 1u));
}

// Yuvarlatılmış dikdörtgenin işaretli uzaklık fonksiyonu (içi negatif).
fn rounded_box(p: vec2f, half: vec2f, r: f32) -> f32 {
    let q = abs(p) - (half - r);
    return length(max(q, vec2f(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

// Tamsayı karması (PCG) → [0, 1].
fn hash_u(x: u32) -> f32 {
    var h = x * 747796405u + 2891336453u;
    h = ((h >> ((h >> 28u) + 4u)) ^ h) * 277803737u;
    h = (h >> 22u) ^ h;
    return f32(h) / 4294967295.0;
}

// Yumuşak değer gürültüsü ve fraktal toplamı (duman dokusu için).
fn hash2(p: vec2f) -> f32 {
    let q = vec2u(vec2i(floor(p)) + vec2i(4096));
    return hash_u((q.x * 1597334677u) ^ (q.y * 3812015801u));
}

fn vnoise(p: vec2f) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = hash2(i);
    let b = hash2(i + vec2f(1.0, 0.0));
    let c = hash2(i + vec2f(0.0, 1.0));
    let d = hash2(i + vec2f(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

fn fbm(p0: vec2f) -> f32 {
    var p = p0;
    var sum = 0.0;
    var amp = 0.5;
    for (var k = 0; k < 4; k++) {
        sum += amp * vnoise(p);
        p = vec2f(1.6 * p.x - 1.2 * p.y, 1.2 * p.x + 1.6 * p.y) + vec2f(3.1, 1.7);
        amp *= 0.5;
    }
    return sum / 0.9375;
}

// ---------------------------------------------------------------------------
// Düşen notalar: beyaza yakın yanan iç, nota renginde kenar ve dar ışık halesi.
// Klavyeye değen nota çizgide yuvarlak uçlu kalır ve çalındıkça kısalarak çizgiye gömülür.
// ---------------------------------------------------------------------------

struct NoteOut {
    @builtin(position) pos: vec4f,
    @location(0) local: vec2f,  // nota merkezine göre piksel konumu
    @location(1) half: vec2f,   // yarı boyut
    @location(2) color: vec4f,
    @location(3) pad: f32,      // hale için taşma (piksel)
};

@vertex
fn vs_note(
    @builtin(vertex_index) vi: u32,
    @location(0) times: vec2f,  // başlangıç, bitiş (saniye)
    @location(1) xw: vec2f,     // sol kenar, genişlik (piksel)
    @location(2) color: vec4f,
) -> NoteOut {
    let s = g.misc.y;
    let y_start = g.keyboard_y - (times.x - g.time) * g.px_per_sec;
    var y_top = g.keyboard_y - (times.y - g.time) * g.px_per_sec;
    // Arka arkaya çalınan aynı notalar birbirinden ayrılsın diye üstte küçük boşluk.
    y_top += min(max(2.0 * s, xw.y * 0.12), (y_start - y_top) * 0.3);
    // Çalan notanın alt ucu klavye çizgisinde durur.
    let y_bottom = min(y_start, g.keyboard_y);

    var out: NoteOut;
    if y_bottom - y_top < 0.5 {
        // Tamamen çalınmış: üçgenler sıfır alanlı (çizilmez).
        out.pos = vec4f(-2.0, -2.0, 0.0, 1.0);
        out.local = vec2f(0.0);
        out.half = vec2f(0.0);
        out.color = vec4f(0.0);
        out.pad = 0.0;
        return out;
    }
    let size = vec2f(xw.y, y_bottom - y_top);
    let origin = vec2f(xw.x, y_top);
    let pad = 2.0 + xw.y * 1.5 * min(g.misc.w, 1.5);
    let p = origin - pad + corner(vi) * (size + 2.0 * pad);

    out.pos = to_clip(project(p));
    out.local = p - (origin + size * 0.5);
    out.half = size * 0.5;
    out.color = color;
    out.pad = pad;
    return out;
}

@fragment
fn fs_note(in: NoteOut) -> @location(0) vec4f {
    // Nota klavyeye değdiği yerde biter: çizginin altında hiçbir piksel çizilmez.
    if in.pos.y > g.keyboard_y {
        discard;
    }
    let w = in.half.x * 2.0;
    let r = min(min(in.half.x, in.half.y), w * g.look.y);
    let d = rounded_box(in.local, in.half, r);
    let c = in.color.rgb;
    let level = max(c.r, max(c.g, c.b));

    // Hale, gerçek bir merceğin ışık saçılması gibi iki katmanlıdır: kenara yapışık ince,
    // parlak bir ışık ve ondan pürüzsüzce (köşesiz, Lorentz biçiminde) sönen geniş yumuşak
    // ışık. İkisinin de türevi kenarda süreklidir (üstel sönmenin kenardaki sivri tepesi
    // yok); dörtgenin kenarına varmadan tam sıfıra iner. Geniş katman rengini korur,
    // ince katman hafifçe beyaza çalar.
    let out_d = max(d, 0.0);
    let s = g.misc.y;
    let glow = g.misc.w;
    let r0 = max(1.4 * s, w * 0.07);
    let r1 = max(3.0 * s, w * 0.42 * min(glow, 1.5));
    let q = out_d / r1;
    let wide = 1.0 / ((1.0 + q * q) * (1.0 + q * q));
    let tight = exp(-(out_d * out_d) / (r0 * r0));
    let window = 1.0 - smoothstep(in.pad * 0.45, in.pad - 1.0, out_d);
    let edge_c = mix(c, vec3f(level), 0.25);
    let light = (edge_c * tight * 0.5 + c * wide * 0.24) * glow * window;

    let alpha = clamp(0.5 - d, 0.0, 1.0);
    if alpha <= 0.0 && dot(light, light) <= 0.0 {
        discard;
    }
    // İç: beyaza yakın (renk tonu hafifçe kalır); kenar: doygun nota rengi.
    let inner = max(-d, 0.0);
    let rim_w = max(1.3 * g.misc.y, w * 0.1);
    let rim = 1.0 - smoothstep(0.0, rim_w, inner);
    // Beyazlık doğrusal ışıkta karıştırıldığı için algıda çok hızlı artar: karesiyle ölçeklenir
    // (ayar 0–1 arasında eşit adımlı görünür, renk doygun kalır).
    let hot = mix(c, vec3f(level) * vec3f(1.0, 0.985, 0.95), g.look.x * g.look.x);
    let body = mix(hot, c * 1.08, rim);
    return vec4f(body * alpha + light * (1.0 - alpha), alpha);
}

// ---------------------------------------------------------------------------
// Klavye ve ışıklar
// ---------------------------------------------------------------------------

const KIND_WHITE: u32 = 0u;
const KIND_BLACK: u32 = 1u;
const KIND_LINE: u32 = 3u;
const KIND_GLOW: u32 = 4u;
const KIND_SHADOW: u32 = 5u;
const KIND_HAZE: u32 = 6u;
const KIND_PLUME: u32 = 7u;
const KIND_LANES: u32 = 8u;

struct KeyOut {
    @builtin(position) pos: vec4f,
    @location(0) uv: vec2f,
    @location(1) size: vec2f,
    @location(2) @interpolate(flat) kind: u32,
    @location(3) @interpolate(flat) pitch: u32,
};

// 3B: klavye eğik bir düzlemde, izleyiciye doğru genişler (ön kenar daha yakın). Üst kenar
// nota yolunun dibiyle birebir aynı ölçekte (z = 1) kalır; böylece notalar tuşlara kesintisiz iner.
fn key_tilt() -> f32 {
    return clamp(g.look.w / 2.0, 0.0, 1.0);
}

@vertex
fn vs_key(
    @builtin(vertex_index) vi: u32,
    @location(0) rect: vec4f,  // sol, üst, genişlik, yükseklik (piksel)
    @location(1) info: vec2u,  // tür, perde
) -> KeyOut {
    let c = corner(vi);
    let p = rect.xy + c * rect.zw;
    var out: KeyOut;
    out.pos = to_clip(p);
    let tilt = key_tilt();
    let on_keys = info.x == KIND_WHITE || info.x == KIND_BLACK || info.x == KIND_SHADOW;
    if tilt > 0.0 && on_keys && p.y > g.keyboard_y {
        // Derinlik w: üstte 1, ön kenarda 1/(1+k). Ekrandaki x ölçeği 1/w; perspektife göre
        // doğru ara değerleme için konum w ile çarpılır.
        let v = clamp((p.y - g.keyboard_y) / max(g.key_h, 1.0), 0.0, 1.0);
        let k = 0.09 * tilt;
        let w = 1.0 / (1.0 + k * v);
        let cx = g.screen.x * 0.5;
        let q = vec2f(cx + (p.x - cx) / w, p.y);
        out.pos = to_clip(q) * w;
    }
    out.uv = c;
    out.size = rect.zw;
    out.kind = info.x;
    out.pitch = info.y;
    return out;
}

// Klavye çizgisinin tuşların üst kısmına düşen ışığı.
fn line_spill(y_px: f32, depth: f32) -> vec3f {
    return g.line_color.rgb * g.line_color.a * exp(-y_px / max(depth, 1.0));
}

// Beyaz tuş: fildişi tonlu, keçe kapağın gölgesinden aşağı doğru aydınlanan gövde; yuvarlak
// alt köşeler; gri ön dudak (3B'de daha yüksek görünür); basılınca nota renginde.
fn white_key(in: KeyOut, state: vec4f, pressed: f32, flash: f32) -> vec4f {
    let px = in.uv * in.size;
    let s = g.misc.y;
    let gap = g.misc.x;
    let y = in.uv.y;
    let tilt = key_tilt();
    let gap_col = vec3f(0.02, 0.02, 0.024) + line_spill(px.y, in.size.y * 0.06) * 0.12;
    if px.x < gap {
        return vec4f(gap_col, 1.0);
    }
    // Tuşun kendi alanı (aralıktan sonra) ve yuvarlak alt köşeler.
    let kw = in.size.x - gap;
    let kx = px.x - gap;
    let r = 3.2 * s;
    let corner_d = rounded_box(vec2f(kx - kw * 0.5, px.y - (in.size.y * 0.5 - r)), vec2f(kw * 0.5, in.size.y * 0.5 + r), r);
    let inside = 1.0 - smoothstep(-0.6, 0.6, corner_d);

    // Basılı tuş aşağı iner: ön dudak kısalır, kapağın gölgesi uzar.
    let lip = max(2.5 * s, in.size.y * mix(mix(0.026, 0.05, tilt), mix(0.014, 0.03, tilt), pressed));
    let face_top = in.size.y - lip;
    let shade_len = mix(0.2, 0.3, pressed);

    // Gövde: fildişi (çok hafif sıcak), yukarıda gölgede.
    var col = vec3f(0.74, 0.735, 0.715);
    col *= 0.52 + 0.48 * smoothstep(0.0, shade_len, y);
    col *= 1.0 + 0.06 * smoothstep(0.35, 0.9, y);
    // Boylu boyunca çok hafif cilalı yansıma ve ön kenara yakın yumuşak ışık.
    col += vec3f(0.035) * exp(-pow((in.uv.x - 0.42) * 3.2, 2.0)) * smoothstep(0.25, 0.85, y);
    // Kenarlar komşu tuşa doğru yuvarlanır: yumuşak koyulaşma; sol kenarda ince ışık.
    let edge = min(kx, kw - kx);
    col *= 0.78 + 0.22 * smoothstep(0.0, 3.5 * s, edge);
    col += vec3f(0.05) * (1.0 - smoothstep(0.0, 1.2 * s, kx)) * smoothstep(0.08, 0.35, y);

    // Basılı: nota renginde, üstten aşağı açılan renk; vuruş anında kısa parlama.
    let lit = state.xyz * (0.26 + 0.34 * smoothstep(0.0, 0.75, y)) * (1.0 + 0.3 * flash * g.misc.z)
        + vec3f(0.04) * smoothstep(0.5, 0.95, y);
    col = mix(col, lit, pressed * 0.92);

    // Ön dudak: gri bant; üst kenarında ince parlak çizgi, alta doğru koyulaşır.
    if px.y > face_top {
        let f = clamp((px.y - face_top) / lip, 0.0, 1.0);
        var front = mix(vec3f(0.5, 0.5, 0.5), vec3f(0.24, 0.24, 0.25), f);
        front = mix(front, state.xyz * 0.22, pressed * 0.8);
        front += vec3f(0.16) * (1.0 - smoothstep(0.0, 1.2 * s, px.y - face_top)) * (1.0 - 0.5 * pressed);
        front *= 0.8 + 0.2 * smoothstep(0.0, 3.0 * s, edge);
        col = front;
    } else {
        // Dudağın hemen üstünde hafif gölge çizgisi (tuş yüzeyi ile dudak arasındaki kırım).
        col *= 1.0 - 0.12 * exp(-(face_top - px.y) / (1.5 * s));
    }
    // Klavye çizgisinin ışığı tuşların üst kısmına yansır.
    col += line_spill(px.y, in.size.y * 0.09) * 0.45;
    return vec4f(mix(gap_col, col, inside), 1.0);
}

// Siyah tuş: cilalı koyu gövde, iki yanda eğimli kenar, boylu boyunca yumuşak yansıma ve
// daha açık, eğimli ön yüz (üst kenarında parlak çizgi). 3B'de ön yüz daha yüksek görünür.
fn black_key(in: KeyOut, state: vec4f, pressed: f32, flash: f32) -> vec4f {
    let px = in.uv * in.size;
    let s = g.misc.y;
    let w = in.size.x;
    let tilt = key_tilt();
    let front = max(3.0 * s, in.size.y * mix(mix(0.095, 0.15, tilt), mix(0.06, 0.1, tilt), pressed));
    let face_top = in.size.y - front;
    let side = min(px.x, w - px.x);
    let r = 2.4 * s;
    let corner_d = rounded_box(vec2f(px.x - w * 0.5, px.y - (in.size.y * 0.5 - r)), vec2f(w * 0.5, in.size.y * 0.5 + r), r);
    let alpha = 1.0 - smoothstep(-0.6, 0.6, corner_d);

    let v = px.y / max(face_top, 1.0);
    // Üst yüzey: çok koyu, öne doğru hafifçe açılır.
    var col = vec3f(0.007, 0.007, 0.009) + vec3f(0.011) * smoothstep(0.1, 1.0, v);
    // Eğimli yan kenarlar (biraz daha açık) ve kenarla yüzey arasındaki ince ışık çizgisi.
    let bevel_w = w * 0.16;
    let bevel = 1.0 - smoothstep(bevel_w * 0.85, bevel_w, side);
    col = mix(col, vec3f(0.03, 0.03, 0.035) * (0.6 + 0.4 * v), bevel);
    col += vec3f(0.035) * exp(-pow((side - bevel_w) / (0.6 * s), 2.0)) * smoothstep(0.05, 0.6, v);
    // Cilalı yüzeyde boylu boyunca yansıma (ortadan biraz solda) ve üstte kısa parlak bölge.
    col += vec3f(0.018) * exp(-pow((in.uv.x - 0.42) * 5.0, 2.0)) * smoothstep(0.05, 0.75, v);
    col += vec3f(0.025) * exp(-pow((in.uv.x - 0.42) * 7.0, 2.0)) * exp(-pow((v - 0.12) * 6.0, 2.0));

    let lit = state.xyz * (0.1 + 0.16 * v) * (1.0 + 0.3 * flash * g.misc.z);
    col = mix(col, lit + col * 0.6, pressed);

    // Ön yüz: daha açık eğimli yüz; üst kenarında parlak çizgi, alta doğru koyulaşır.
    if px.y > face_top {
        let f = clamp((px.y - face_top) / front, 0.0, 1.0);
        var fc = mix(vec3f(0.06, 0.06, 0.068), vec3f(0.02, 0.02, 0.024), f);
        fc = mix(fc, state.xyz * mix(0.16, 0.08, f), pressed);
        fc += vec3f(0.2) * (1.0 - smoothstep(0.0, 1.2 * s, px.y - face_top)) * (1.0 - smoothstep(w * 0.3, w * 0.46, abs(px.x - w * 0.5)))
            * (1.0 - 0.4 * pressed);
        fc *= 0.6 + 0.4 * smoothstep(0.0, bevel_w * 0.8, side);
        col = fc;
    }
    // Kenarda ince koyu çerçeve.
    col *= 0.45 + 0.55 * smoothstep(0.0, 0.9 * s, side);
    // Çizginin ışığı cilalı yüzeye yansır.
    col += line_spill(px.y, g.key_h * 0.07) * 0.28;
    return vec4f(col * alpha, alpha);
}

@fragment
fn fs_key(in: KeyOut) -> @location(0) vec4f {
    let state = keys.color[min(in.pitch, 127u)];
    let pressed = min(state.w, 1.0);
    let flash = max(state.w - 1.0, 0.0);

    switch in.kind {
        case KIND_WHITE: {
            return white_key(in, state, pressed, flash);
        }
        case KIND_BLACK: {
            return black_key(in, state, pressed, flash);
        }
        case KIND_SHADOW: {
            // Siyah tuşun beyaz tuşlara düşen yumuşak gölgesi (ışık sol üstten).
            let blur = in.size.x * 0.25;
            let p = in.uv * in.size - in.size * 0.5;
            let d = rounded_box(p, in.size * 0.5 - blur, blur);
            let a = 0.42 * (1.0 - smoothstep(-blur, blur, d));
            return vec4f(0.0, 0.0, 0.0, a);
        }
        case KIND_LINE: {
            // Parlak çizgi: beyaz-sıcak ince çekirdek, çizgi renginde iki kademeli hale ve
            // çizgi boyunca titreşen ince ışık zerreleri; toplamsal.
            let s = g.misc.y;
            let d = (in.uv.y - 0.5) * in.size.y;
            let lc = g.line_color.rgb * g.line_color.a;
            let level = max(lc.r, max(lc.g, lc.b));
            let core = exp(-pow(d / (1.15 * s), 2.0));
            // Geniş ışık Gauss biçiminde söner ve dörtgenin kenarına varmadan sıfıra iner:
            // çizginin üstünde keskin biten yatay şerit kalmaz.
            let fall = 1.0 - smoothstep(0.55, 1.0, abs(d) / (in.size.y * 0.5));
            let glow = (0.42 * exp(-abs(d) / (3.0 * s)) + 0.1 * exp(-pow(d / (14.0 * s), 2.0))) * fall;
            let cell = u32(max(in.uv.x * in.size.x / (2.0 * s), 0.0));
            let r1 = hash_u(cell);
            let r2 = hash_u(cell ^ 0x9E3779B9u);
            let tw = pow(0.5 + 0.5 * sin(g.time * (1.5 + 5.0 * r2) + r1 * 6.2832), 12.0);
            let sparkle = tw * step(0.5, r1) * exp(-pow((d + 3.0 * s * (r2 - 0.6)) / (1.2 * s), 2.0));
            let white = mix(lc, vec3f(level), 0.7);
            return vec4f(white * (core * 1.7 + sparkle * 1.4) + lc * glow, 0.0);
        }
        case KIND_HAZE: {
            // Klavye üstü duman: düz bir ışıma değil, çizgiden kopup yavaşça yükselen,
            // kıvrılıp incelen duman tülleri. Alan bükmeli (domain warp) gürültüyle çizilir;
            // dokular yukarı ve hafifçe yana sürüklenir, yükseldikçe dağılır.
            let px = in.uv * in.size;
            let h = 1.0 - in.uv.y;
            let t = g.time;
            let unit = max(g.white_w, 1.0) * 2.4;
            let p = vec2f(px.x / unit, (px.y - in.size.y) / unit);
            let warp = vec2f(
                fbm(p * 0.9 + vec2f(0.0, t * 0.11)),
                fbm(p * 0.9 + vec2f(5.2, 1.3 - t * 0.09)),
            );
            let flow = p + 1.7 * warp + vec2f(t * 0.035, t * 0.32);
            let smoke = fbm(flow);
            let fine = fbm(flow * 2.7 + vec2f(1.7, t * 0.2));
            // Yoğunluk eşiği yükseldikçe artar: dip dolgun, üst kısım ince tüller.
            let edge = mix(0.3, 0.62, h);
            let wisps = smoothstep(edge, edge + 0.3, smoke * 0.78 + fine * 0.32);
            let rise = exp(-h * 3.0);
            let base = exp(-h * 16.0) * 0.35;
            let a = g.look.z * (wisps * rise * 0.85 + base) * smoothstep(0.0, 0.35, in.uv.y)
                * (1.0 - smoothstep(0.985, 1.0, in.uv.y) * 0.5);
            let lc = g.line_color.rgb;
            let level = max(lc.r, max(lc.g, lc.b));
            let tint = mix(lc, vec3f(level), 0.4);
            return vec4f(tint * a * 0.13, 0.0);
        }
        case KIND_LANES: {
            // 3B: oktav sınırlarında ufka doğru birleşen ince çizgiler (yolun derinliği görünsün).
            if g.look.w <= 0.0 {
                return vec4f(0.0);
            }
            let p = unproject(in.uv * in.size);
            let u = clamp((g.keyboard_y - p.y) / max(g.keyboard_y, 1.0), 0.0, 1.0);
            let s = 1.0 / (1.0 + g.look.w * u);
            let wi = p.x / max(g.white_w, 1.0) + g.keys.x - 2.0;
            let d = abs(wi - round(wi / 7.0) * 7.0) * g.white_w * s;
            let line = 1.0 - smoothstep(0.35, 1.3, d);
            let fade = pow(1.0 - u, 1.4);
            return vec4f(g.line_color.rgb * g.line_color.a * line * fade * 0.12, 0.0);
        }
        case KIND_PLUME: {
            // Basılı tuşun üstünde yükselen yumuşak ışık sütunu (nota renginde): buğu
            // düz durmaz, çalınan yerlerde canlanır.
            if pressed <= 0.0 {
                return vec4f(0.0);
            }
            let x = (in.uv.x - 0.5) * 2.0;
            let h = 1.0 - in.uv.y;
            let side = exp(-x * x * 4.0) * (1.0 - smoothstep(0.7, 1.0, abs(x)));
            let up = exp(-h * 3.2) * smoothstep(0.0, 0.25, in.uv.y);
            let a = g.look.z * side * up * (0.35 + 0.5 * flash);
            return vec4f(state.xyz * a * 0.32, 0.0);
        }
        case KIND_GLOW: {
            // Çarpma noktası: notanın renginde yumuşak ışık ve çizgi boyunca kısa parıltı.
            if pressed <= 0.0 {
                return vec4f(0.0);
            }
            // Hesaplar beyaz tuş genişliği biriminde: biçimler her çözünürlükte aynı.
            let center = vec2f(0.5, 0.65);
            let p = (in.uv - center) * in.size / max(g.white_w, 1.0);
            let ball = exp(-(p.x * p.x * 3.0 + p.y * p.y * 6.0)) * (0.2 + 0.9 * flash);
            let streak = exp(-pow(p.y / 0.05, 2.0)) * exp(-abs(p.x) * 1.7) * (0.45 + flash);
            // Pencere: ışık dörtgenin her kenarında tam sıfıra iner.
            let e = length((in.uv - center) / vec2f(0.5, select(0.35, 0.65, in.uv.y < center.y)));
            let window = 1.0 - smoothstep(0.5, 1.0, e);
            return vec4f(state.xyz * g.misc.z * (ball + streak) * window, 0.0);
        }
        default: {
            return vec4f(0.0);
        }
    }
}

// ---------------------------------------------------------------------------
// Parçacıklar: ışık tozu ve ışık izleri (işlemcide zamanın saf fonksiyonu olarak
// hesaplanır). Her biçim yumuşak kenarlıdır ve dörtgeninin kenarında tam sıfıra iner.
// ---------------------------------------------------------------------------

struct SparkOut {
    @builtin(position) pos: vec4f,
    // x: hareket ekseni boyunca, y: eksene dik (piksel)
    @location(0) local: vec2f,
    // x: iz yarı uzunluğu, y: yarıçap / yarı kalınlık, z: tür, w: tohum
    @location(1) shape: vec4f,
    @location(2) color: vec4f,
    // Halka: x = kalınlık, y = basıklık; yaprak: x = takla oranı
    @location(3) extra: vec2f,
};

// Parçacık türleri (sparks.rs'deki KIND_* ile aynı).
const SPARK_DUST: u32 = 0u;
const SPARK_STREAK: u32 = 1u;
const SPARK_BOKEH: u32 = 2u;
const SPARK_STAR: u32 = 3u;
const SPARK_RING: u32 = 4u;
const SPARK_BUBBLE: u32 = 5u;
const SPARK_PETAL: u32 = 6u;

fn rotate(p: vec2f, a: f32) -> vec2f {
    let s = sin(a);
    let c = cos(a);
    return vec2f(c * p.x - s * p.y, s * p.x + c * p.y);
}

@vertex
fn vs_spark(
    @builtin(vertex_index) vi: u32,
    @location(0) pos_axis: vec4f,  // merkez (piksel); ışık izinde hareket ekseninin yarısı,
                                   // halkada kalınlık ve basıklık, yaprakta yön × takla oranı
    @location(1) shape: vec4f,     // yarıçap, tür, tohum, yaş oranı
    @location(2) color: vec4f,     // ışık rengi (şiddet dahil)
) -> SparkOut {
    let c = corner(vi) * 2.0 - 1.0;
    let kind = u32(shape.y + 0.5);
    let w = shape.x;
    var out: SparkOut;
    out.color = color;
    out.extra = vec2f(0.0);
    if kind == SPARK_RING {
        // Halka: basık elips, dörtgen halkayı ve kalınlığını tam kapsar.
        let thick = pos_axis.z;
        let aspect = pos_axis.w;
        let local = c * vec2f(w + thick * 3.0, w * aspect + thick * 3.0);
        out.pos = to_clip(project(pos_axis.xy + local));
        out.local = local;
        out.shape = vec4f(0.0, w, shape.y, shape.z);
        out.extra = vec2f(thick, aspect);
        return out;
    }
    // Dörtgenin yönü: ışık izinde hareket yönü, yaprakta yaprağın yönü, diğerlerinde dik.
    var axis = vec2f(0.0);
    var len = 0.0;
    if kind == SPARK_STREAK {
        axis = pos_axis.zw;
        len = length(axis);
    } else if kind == SPARK_PETAL {
        axis = pos_axis.zw;
        out.extra = vec2f(length(axis), 0.0);
    }
    let al = length(axis);
    let u = select(vec2f(0.0, -1.0), axis / max(al, 1e-4), al > 1e-4);
    let v = vec2f(-u.y, u.x);
    // Dörtgenin ışığı kesmeden kapsaması gereken pay (yarıçapa oran).
    var pad = 2.0;
    switch kind {
        case SPARK_STREAK: { pad = 2.5; }
        case SPARK_BOKEH, SPARK_BUBBLE: { pad = 1.15; }
        case SPARK_STAR: { pad = 1.0; }
        case SPARK_PETAL: { pad = 1.1; }
        default: {}
    }
    let local = vec2f(c.x * (len + w * pad), c.y * w * pad);
    out.pos = to_clip(project(pos_axis.xy + u * local.x + v * local.y));
    out.local = local;
    out.shape = vec4f(len, w, shape.y, shape.z);
    return out;
}

@fragment
fn fs_spark(in: SparkOut) -> @location(0) vec4f {
    // Parçacıklar klavyenin üstünde kalır.
    if in.pos.y > g.keyboard_y {
        discard;
    }
    let len = in.shape.x;
    let w = max(in.shape.y, 0.5);
    let kind = u32(in.shape.z + 0.5);
    var k = 0.0;
    switch kind {
        case SPARK_RING: {
            // Vuruş halkası: basık elipsin çevresinde ince ışık.
            let q = vec2f(in.local.x, in.local.y / max(in.extra.y, 0.05));
            let d = abs(length(q) - w) / max(in.extra.x, 0.5);
            k = exp(-d * d) * (1.0 - smoothstep(2.2, 3.0, d));
        }
        case SPARK_STAR: {
            // Yıldız: parlak çekirdek ve dört ince kol; kenarda tam sıfır.
            let p = rotate(in.local, in.shape.w * 0.8) / w;
            let r2 = dot(p, p);
            let core = exp(-r2 * 60.0) * 2.2 + exp(-r2 * 9.0) * 0.18;
            // Ana kollar sivri uçlu (uzunluk boyunca incelir), çapraz kollar kısa ve sönük.
            let ax = abs(p.x);
            let ay = abs(p.y);
            let rays = exp(-ay * 42.0 / max(1.0 - ax, 0.05)) * pow(max(0.0, 1.0 - ax), 1.5)
                + exp(-ax * 42.0 / max(1.0 - ay, 0.05)) * pow(max(0.0, 1.0 - ay), 1.5);
            let d = rotate(p, 0.785398);
            let dx = abs(d.x) * 1.8;
            let dy = abs(d.y) * 1.8;
            let diag = exp(-dy * 50.0) * max(0.0, 1.0 - dx) + exp(-dx * 50.0) * max(0.0, 1.0 - dy);
            let window = 1.0 - smoothstep(0.85, 1.0, max(ax, ay));
            k = (core + rays * 1.1 + diag * 0.35) * window;
        }
        case SPARK_BOKEH: {
            // Bokeh: yumuşak kenarlı disk, kenarında hafif parlak halka.
            let d = length(in.local) / w;
            let disc = 1.0 - smoothstep(0.8, 1.0, d);
            let rim = exp(-pow((d - 0.88) / 0.07, 2.0)) * 0.55;
            k = (0.5 * disc + rim) * (1.0 - smoothstep(1.0, 1.12, d));
        }
        case SPARK_BUBBLE: {
            // Kabarcık: içi neredeyse saydam, ince parlak zar; sol üstte küçük bir yansıma,
            // karşı kenarda daha sönük ikinci yansıma.
            let p = in.local / w;
            let d = length(p);
            let rim = exp(-pow((d - 0.9) / 0.055, 2.0));
            let inner = (1.0 - smoothstep(0.7, 0.95, d)) * 0.05 + smoothstep(0.55, 0.92, d) * 0.1;
            let hl = exp(-dot(p - vec2f(-0.38, -0.4), p - vec2f(-0.38, -0.4)) * 55.0) * 1.3;
            let hl2 = exp(-dot(p - vec2f(0.42, 0.45), p - vec2f(0.42, 0.45)) * 90.0) * 0.35;
            k = (rim * 0.75 + inner + hl + hl2) * (1.0 - smoothstep(1.0, 1.12, d));
        }
        case SPARK_PETAL: {
            // Yaprak: bir ucu sivri, öbür ucu yuvarlak ince elips; ortasında hafif damar.
            // Takla attıkça (extra.x küçüldükçe) incelir.
            let flip = max(in.extra.x, 0.15);
            let px = in.local.x / w;
            let half_w = 0.42 * flip * (1.0 - 0.55 * max(px, 0.0));
            let py = in.local.y / (w * max(half_w, 0.02));
            let d = length(vec2f(px, py));
            let body = 1.0 - smoothstep(0.7, 1.0, d);
            let vein = exp(-py * py * 30.0) * (1.0 - abs(px)) * 0.3;
            let sheen = 0.55 + 0.45 * (1.0 - d);
            k = (body * sheen + vein) * (1.0 - smoothstep(0.98, 1.05, max(abs(px), d)));
        }
        case SPARK_STREAK: {
            // Işık izi: ince Gauss kesit; baş parlak, kuyruk söner.
            let dx = max(abs(in.local.x) - len, 0.0);
            let d = length(vec2f(dx, in.local.y)) / w;
            let tail = smoothstep(-len - w, len, in.local.x);
            let window = 1.0 - smoothstep(1.8, 2.5, d);
            k = exp(-d * d * 1.6) * (0.08 + 0.92 * tail * tail) * window;
        }
        default: {
            // Toz zerresi: yumuşak, yuvarlak ışık noktası.
            let d2 = dot(in.local, in.local) / (w * w);
            k = exp(-d2 * 2.0) * (1.0 - smoothstep(2.4, 4.0, d2));
        }
    }
    return vec4f(in.color.rgb * k, 0.0);
}
