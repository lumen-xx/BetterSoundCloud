// Layered paper shapes that move to the music.

struct Uniforms {
    size: vec2<f32>,
    flow: f32,
    linear: f32,
    center: vec2<f32>,
    radius: f32,
    alpha: f32,
    bass: f32,
    energy: f32,
    from_scene: f32,
    to_scene: f32,
    blend: f32,
    pad0: f32,
    pad1: f32,
    pad2: f32,
    dark: vec4<f32>,
    middle: vec4<f32>,
    light: vec4<f32>,
    bars: array<vec4<f32>, 16>,
};

@group(0) @binding(0) var<uniform> u: Uniforms;

struct Out {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> Out {
    let corner = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    var out: Out;
    out.position = vec4<f32>(corner * 2.0 - 1.0, 0.0, 1.0);
    out.uv = vec2<f32>(corner.x, 1.0 - corner.y);
    return out;
}

fn bar(index: i32) -> f32 {
    let i = clamp(index, 0, 63);
    return u.bars[i / 4][i % 4];
}

// The spectrum at 0..1 as one flowing curve without corners.
fn spectrum(at: f32) -> f32 {
    let x = clamp(at, 0.0, 1.0) * 63.0;
    let i = i32(floor(x));
    let f = fract(x);
    let g = 1.0 - f;
    return (bar(i - 1) * g * g * g
        + bar(i) * (3.0 * f * f * f - 6.0 * f * f + 4.0)
        + bar(i + 1) * (3.0 * g * g * g - 6.0 * g * g + 4.0)
        + bar(i + 2) * f * f * f) / 6.0;
}

// Runs back and forth instead of jumping from the end to the start.
fn mirrored(x: f32) -> f32 {
    return abs(fract(x * 0.5) * 2.0 - 1.0);
}

fn hash(p: vec2<f32>) -> f32 {
    let q = fract(p * vec2<f32>(0.1031, 0.1030));
    let r = q + dot(q, q.yx + 33.33);
    return fract((r.x + r.y) * r.x);
}

fn tone(level: f32) -> vec3<f32> {
    if (level < 0.5) {
        return mix(u.dark.rgb, u.middle.rgb, level * 2.0);
    }
    return mix(u.middle.rgb, u.light.rgb, level * 2.0 - 1.0);
}

// Every scene returns how far inside layer `k` a point is, in units of the window height.

fn lava(point: vec2<f32>, k: f32) -> f32 {
    let aspect = u.size.x / u.size.y;
    // Bends space a little, so no drop is ever a plain circle.
    let p = point + vec2<f32>(
        sin(point.y * 5.0 + u.flow * 0.31 + k * 0.5),
        cos(point.x * 4.3 - u.flow * 0.27 + k * 0.4)
    ) * 0.035;
    var field = 0.0;
    for (var i = 0; i < 7; i++) {
        let n = f32(i);
        // Each sheet follows a moment later, which keeps them from being rings.
        let time = u.flow - k * 0.55;
        let drift = vec2<f32>(
            sin(time * (0.19 + n * 0.021) + n * 2.4),
            cos(time * (0.16 + n * 0.027) + n * 1.7)
        );
        let spot = vec2<f32>(0.5 * aspect, 0.5) + drift * vec2<f32>(0.5 * aspect, 0.46);
        let r = 0.17 + 0.035 * sin(n * 3.1) + spectrum(n / 9.0) * 0.13 + u.bass * 0.03;
        let d = p - spot;
        field += r * r / (dot(d, d) + 0.002);
    }
    return (sqrt(field / (0.95 + k * 0.62)) - 1.0) * 0.14;
}

fn halo(p: vec2<f32>, k: f32) -> f32 {
    let d = p - u.center / u.size.y;
    let r = length(d);
    let angle = atan2(d.y, d.x) + u.flow * (0.09 + 0.05 * k) * select(-1.0, 1.0, k % 2.0 < 0.5);
    let around = mirrored(angle / 3.14159265);
    let wave = sin(angle * 3.0 + u.flow * 0.6 + k) * 0.018
        + sin(angle * 5.0 - u.flow * 0.45 + k * 2.0) * 0.011;
    let base = u.radius / u.size.y * (2.05 - k * 0.24);
    let edge = base + wave * (1.0 + u.energy) + spectrum(around * 0.75) * (0.15 - k * 0.018) + u.bass * 0.025;
    return edge - r;
}

fn aurora(p: vec2<f32>, k: f32) -> f32 {
    let x = p.x * u.size.y / u.size.x;
    let sway = sin(x * (4.0 + k) + u.flow * (0.32 + k * 0.08) + k * 1.9) * 0.055
        + sin(x * (8.5 - k) - u.flow * 0.24 + k * 0.7) * 0.026;
    let loud = spectrum(mirrored(x * 1.3 + k * 0.23)) * (0.24 - k * 0.03);
    let top = 0.30 + k * 0.155 + sway - loud - u.bass * 0.03;
    return p.y - top;
}

fn ripple(p: vec2<f32>, k: f32) -> f32 {
    let d = p - u.center / u.size.y;
    let angle = atan2(d.y, d.x);
    let wobble = sin(angle * 4.0 + u.flow * 0.5 + k * 1.3) * 0.012
        + sin(angle * 7.0 - u.flow * 0.4) * 0.007;
    let travel = fract(u.flow * 0.11);
    let step = 0.17;
    let edge = u.radius / u.size.y * 1.1 + (4.0 - k + travel) * step
        + wobble * (1.0 + 2.0 * u.energy) + spectrum(k * 0.16) * 0.07;
    return edge - length(d);
}

fn bloom(p: vec2<f32>, k: f32) -> f32 {
    let d = p - u.center / u.size.y;
    let turn = u.flow * (0.07 + 0.03 * k) * select(-1.0, 1.0, k % 2.0 < 0.5);
    let angle = atan2(d.y, d.x);
    let petal = pow(0.5 + 0.5 * cos((angle + turn) * (5.0 + k)), 0.7);
    let loud = spectrum(mirrored(angle / 3.14159265) * 0.6);
    let base = u.radius / u.size.y * (1.5 - k * 0.16);
    let edge = base * (1.0 + 0.12 * k) + petal * (0.27 - k * 0.03) * (0.75 + u.bass * 0.9) + loud * 0.09;
    return (edge - length(d)) * 0.6;
}

fn skyline(p: vec2<f32>, k: f32) -> f32 {
    let wide = 0.105 - k * 0.008;
    let x = p.x / wide + k * 0.43 + sin(u.flow * 0.1 + k) * 0.4;
    let column = floor(x);
    let half = wide * 0.44;
    let loud = spectrum(mirrored(column * 0.075 + k * 0.21));
    let sway = sin(column * 1.7 + u.flow * 0.5 + k) * 0.035;
    let top = 0.34 + k * 0.135 + sway - loud * (0.42 - k * 0.05);
    let side = (x - column - 0.5) * wide;
    return half - length(vec2<f32>(side, max(top + half - p.y, 0.0)));
}

fn bubbles(p: vec2<f32>, k: f32) -> f32 {
    let size = 0.44 - k * 0.06;
    let q = p + vec2<f32>(k * 0.37 + sin(u.flow * 0.2 + k) * 0.03, u.flow * (0.025 + 0.014 * k));
    let cell = floor(q / size);
    let seed = hash(cell + k * 17.0);
    let r = 0.13 + 0.1 * seed + 0.24 * spectrum(seed * 0.8);
    let room = 0.5 - r;
    let spot = vec2<f32>(0.5) + room * vec2<f32>(
        sin(seed * 40.0 + u.flow * 0.3), cos(seed * 70.0 + u.flow * 0.23));
    return (r - length(q / size - cell - spot)) * size;
}

fn spiral(p: vec2<f32>, k: f32) -> f32 {
    let d = p - u.center / u.size.y;
    let r = length(d) + 0.02;
    let angle = atan2(d.y, d.x);
    let arm = sin(angle * 3.0 - log(r) * 4.2 + u.flow * 0.55 - k * 0.42);
    return (arm - 0.55 + k * -0.09 + spectrum(clamp(r * 0.7, 0.0, 1.0)) * 1.1 + 0.3) * r * 0.16;
}

fn prism(p: vec2<f32>, k: f32) -> f32 {
    let middle = vec2<f32>(0.5 * u.size.x / u.size.y, 0.5);
    let d = p - middle;
    let part = 1.0471976;
    let angle = atan2(d.y, d.x) + u.flow * 0.04;
    let folded = abs(fract(angle / part) - 0.5) * part;
    return lava(middle + length(d) * vec2<f32>(cos(folded), sin(folded)), k);
}

fn noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = p - i;
    let s = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(hash(i), hash(i + vec2<f32>(1.0, 0.0)), s.x),
        mix(hash(i + vec2<f32>(0.0, 1.0)), hash(i + vec2<f32>(1.0, 1.0)), s.x),
        s.y
    );
}

fn clouds(p: vec2<f32>) -> f32 {
    return noise(p) * 0.6 + noise(p * 2.1 + 7.3) * 0.28 + noise(p * 4.3 + 3.1) * 0.12;
}

// Cloth in the wind.
fn silk(p: vec2<f32>) -> vec3<f32> {
    let q = p * 1.5 + 20.0;
    let bend = vec2<f32>(clouds(q + u.flow * 0.13), clouds(q.yx + 9.0 - u.flow * 0.11));
    let v = noise(q + bend * (2.2 + u.bass * 0.5));
    let loud = spectrum(v * 0.8);
    let fold = 0.5 + 0.5 * sin(v * 15.0 + u.flow * 0.4 + loud * 2.5);
    let level = clamp(v * 0.75 + fold * 0.22 + loud * 0.25, 0.0, 1.0);
    return tone(level) * (0.34 + 0.5 * fold + u.bass * 0.12);
}

// A map whose hills rise with the music.
fn contour(p: vec2<f32>) -> vec3<f32> {
    let q = p * 1.9 + 30.0;
    let hill = clouds(q + vec2<f32>(u.flow * 0.05, -u.flow * 0.035));
    let height = (hill + spectrum(hill) * 0.28) * 11.0 - u.flow * 0.12;
    let near = abs(fract(height) - 0.5) / max(fwidth(height), 0.0001);
    let line = 1.0 - smoothstep(0.6, 1.8, abs(near - 0.0));
    let level = clamp(hill * 1.25 - 0.1, 0.0, 1.0);
    return tone(level * 0.7) * 0.42 + tone(0.55 + level * 0.45) * line * (0.55 + u.bass * 0.4);
}

// Printed dots that swell where the music is.
fn halftone(p: vec2<f32>) -> vec3<f32> {
    let size = 0.034;
    let turned = vec2<f32>(p.x * 0.866 - p.y * 0.5, p.x * 0.5 + p.y * 0.866) + 5.0;
    let cell = floor(turned / size);
    let dot_at = (cell + 0.5) * size - 5.0;
    let spot = vec2<f32>(dot_at.x * 0.866 + dot_at.y * 0.5, dot_at.y * 0.866 - dot_at.x * 0.5);
    let far = length(spot - u.center / u.size.y);
    let wave = 0.5 + 0.5 * sin(far * 9.0 - u.flow * 1.1 + sin(spot.x * 3.0 + u.flow * 0.3) * 1.2);
    let loud = spectrum(clamp(far * 0.6, 0.0, 1.0));
    let r = size * (0.09 + 0.24 * wave + 0.34 * loud);
    let cover = smoothstep(-0.0012, 0.0012, r - length(turned - (cell + 0.5) * size));
    let ground = u.dark.rgb * (0.5 + 0.2 * wave);
    return mix(ground, tone(0.35 + 0.6 * wave) * (0.62 + loud * 0.35), cover);
}

fn inside(scene: i32, p: vec2<f32>, k: f32) -> f32 {
    switch scene {
        case 0: { return lava(p, k); }
        case 1: { return halo(p, k); }
        case 2: { return aurora(p, k); }
        case 3: { return ripple(p, k); }
        case 4: { return bloom(p, k); }
        case 5: { return skyline(p, k); }
        case 6: { return bubbles(p, k); }
        case 7: { return spiral(p, k); }
        default: { return prism(p, k); }
    }
}

fn paint(scene: i32, p: vec2<f32>) -> vec3<f32> {
    switch scene {
        case 9: { return silk(p); }
        case 10: { return contour(p); }
        case 11: { return halftone(p); }
        default: {}
    }
    let pixel = 1.2 / u.size.y;
    var color = u.dark.rgb * (0.42 + 0.12 * (1.0 - p.y));
    let lift = vec2<f32>(0.0, 0.012);
    for (var i = 0; i < 5; i++) {
        let k = f32(i);
        // A soft shadow on the sheet below, then the sheet itself.
        let shadow = smoothstep(-0.035, 0.02, inside(scene, p - lift, k));
        color *= 1.0 - shadow * 0.34;
        let depth = inside(scene, p, k);
        let cover = smoothstep(-pixel, pixel, depth);
        var level = (k + 1.0) / 5.0;
        if (scene == 3) {
            // Rings travel, so their colour travels along.
            level = fract((k - fract(u.flow * 0.11)) / 5.0 + 0.2);
            level = 1.0 - abs(level * 2.0 - 1.0);
        }
        let rim = 1.0 + 0.09 * (1.0 - smoothstep(0.0, 0.006, depth));
        color = mix(color, tone(level) * (0.62 + 0.09 * k + u.bass * 0.12) * rim, cover);
    }
    return color;
}

@fragment
fn fs_main(in: Out) -> @location(0) vec4<f32> {
    let p = vec2<f32>(in.uv.x * u.size.x / u.size.y, in.uv.y);
    var color = paint(i32(u.to_scene), p);
    if (u.blend < 1.0) {
        color = mix(paint(i32(u.from_scene), p), color, u.blend);
    }
    color += (hash(floor(in.position.xy)) - 0.5) * 0.028;
    color = clamp(color, vec3<f32>(0.0), vec3<f32>(1.0));
    if (u.linear > 0.5) {
        color = pow(color, vec3<f32>(2.2));
    }
    return vec4<f32>(color, u.alpha);
}
