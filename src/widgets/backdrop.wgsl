// Still backgrounds for the pages, dark enough to read on and tinted by the cover.

struct Uniforms {
    size: vec2<f32>,
    radius: f32,
    alpha: f32,
    style: f32,
    linear: f32,
    // Only the top corners are round.
    top_only: f32,
    // Logical pixels per unit, so small previews show the whole picture.
    unit: f32,
    colors: array<vec4<f32>, 3>,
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

const BASE: vec3<f32> = vec3<f32>(0.090, 0.082, 0.078);

fn hash(p: vec2<f32>) -> f32 {
    let q = fract(p * vec2<f32>(0.1031, 0.1030));
    let r = q + dot(q, q.yx + 33.33);
    return fract((r.x + r.y) * r.x);
}

fn noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = p - i;
    let s = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    return mix(
        mix(hash(i), hash(i + vec2<f32>(1.0, 0.0)), s.x),
        mix(hash(i + vec2<f32>(0.0, 1.0)), hash(i + vec2<f32>(1.0, 1.0)), s.x),
        s.y
    );
}

fn clouds(p: vec2<f32>) -> f32 {
    return noise(p) * 0.62 + noise(p * 2.03 + 7.3) * 0.27 + noise(p * 4.1 + 3.1) * 0.11;
}

fn tint(level: f32, strength: f32) -> vec3<f32> {
    let low = mix(u.colors[0].rgb, u.colors[1].rgb, clamp(level * 2.0, 0.0, 1.0));
    let color = mix(low, u.colors[2].rgb, clamp(level * 2.0 - 1.0, 0.0, 1.0));
    return mix(BASE, color, strength);
}

fn spot(p: vec2<f32>, at: vec2<f32>, reach: f32) -> f32 {
    let d = (p - at) / reach;
    return exp(-dot(d, d));
}

// Bright covers would make white text hard to read.
fn calm(color: vec3<f32>) -> vec3<f32> {
    let light = dot(color, vec3<f32>(0.3, 0.59, 0.11));
    return color * min(1.0, 0.45 / max(light, 0.01));
}

// Light falling in from the corners.
fn glow(p: vec2<f32>, edge: vec2<f32>) -> vec3<f32> {
    let bent = p + (vec2<f32>(clouds(p * 1.6 + 4.0), clouds(p * 1.6 + 19.0)) - 0.5) * 0.7;
    var color = BASE * 0.92;
    color = mix(color, calm(u.colors[1].rgb), spot(bent, vec2<f32>(0.05, -0.1), 0.75) * 0.34);
    color = mix(color, calm(u.colors[2].rgb), spot(bent, vec2<f32>(edge.x * 0.95, 0.0), 0.62) * 0.20);
    color = mix(color, calm(u.colors[1].rgb), spot(bent, vec2<f32>(edge.x * 0.7, edge.y * 1.1), 0.7) * 0.20);
    return color;
}

// Sheets of cut paper, one behind the other.
fn paper(p: vec2<f32>, edge: vec2<f32>) -> vec3<f32> {
    var color = BASE * 0.86;
    let pixel = 1.2 / u.unit;
    for (var i = 0; i < 5; i++) {
        let k = f32(i);
        let slope = (p.x / max(edge.x, 0.01) - 0.5) * (0.34 - k * 0.05);
        let wave = sin(p.x * (2.1 + k * 0.35) + k * 2.4) * 0.075
            + sin(p.x * (4.3 - k * 0.3) + k * 5.1) * 0.026;
        let top = edge.y * (0.16 + k * 0.19) + slope + wave;
        let depth = p.y - top;
        color *= 1.0 - smoothstep(-0.07, 0.01, depth) * 0.26;
        let sheet = tint(0.2 + k * 0.13, 0.10 + k * 0.035);
        let rim = 1.0 + 0.16 * (1.0 - smoothstep(0.0, 0.005, depth));
        color = mix(color, sheet * rim, smoothstep(-pixel, pixel, depth));
    }
    return color;
}

fn silk(p: vec2<f32>) -> vec3<f32> {
    let q = p * 1.25 + 20.0;
    let bend = vec2<f32>(clouds(q + 3.0), clouds(q.yx + 9.0));
    let v = noise(q + bend * 2.3);
    let fold = 0.5 + 0.5 * sin(v * 17.0);
    return tint(0.25 + v * 0.45, 0.06 + 0.24 * fold * fold) * (0.80 + 0.2 * fold);
}

fn contour(p: vec2<f32>) -> vec3<f32> {
    let hill = clouds(p * 1.7 + 30.0);
    let height = hill * 15.0;
    let near = abs(fract(height) - 0.5) / max(fwidth(height), 0.0001);
    let line = 1.0 - smoothstep(0.4, 1.5, near);
    let bold = select(0.17, 0.30, i32(floor(height)) % 4 == 0);
    return mix(tint(0.3, 0.05 + hill * 0.12), tint(0.75, 0.9), line * bold);
}

// Threads that part and meet.
fn waves(p: vec2<f32>) -> vec3<f32> {
    let bend = sin(p.x * 2.3 + 0.6) * 0.10 + sin(p.x * 5.1 + p.y * 2.2) * 0.035
        + (clouds(p * 1.4 + 11.0) - 0.5) * 0.34;
    let height = (p.y + bend) * 30.0;
    let near = abs(fract(height) - 0.5) / max(fwidth(height), 0.0001);
    let line = 1.0 - smoothstep(0.35, 1.45, near);
    let light = clouds(p * 1.1 + 50.0);
    return mix(tint(0.3, 0.07), tint(0.8, 0.9), line * smoothstep(0.25, 0.8, light) * 0.34);
}

fn dots(p: vec2<f32>) -> vec3<f32> {
    let size = 0.030;
    let cell = floor(p / size);
    let light = smoothstep(0.30, 0.78, clouds(cell * size * 1.8 + 40.0));
    let r = size * (0.05 + 0.20 * light);
    let pixel = 0.7 / u.unit;
    let cover = smoothstep(-pixel, pixel, r - length(p - (cell + 0.5) * size));
    return mix(tint(0.3, 0.06), tint(0.75, 0.9), cover * (0.10 + 0.24 * light));
}

fn corners(at: vec2<f32>) -> f32 {
    let middle = u.size * 0.5;
    var d = abs(at - middle) - middle + u.radius;
    if (u.top_only > 0.5 && at.y > middle.y) {
        d.y = -u.radius;
    }
    let outside = length(max(d, vec2<f32>(0.0))) + min(max(d.x, d.y), 0.0) - u.radius;
    return 1.0 - smoothstep(-0.75, 0.25, outside);
}

@fragment
fn fs_main(in: Out) -> @location(0) vec4<f32> {
    let at = in.uv * u.size;
    let p = at / u.unit;
    let edge = u.size / u.unit;
    var color = BASE;
    switch i32(u.style) {
        case 0: { color = glow(p, edge); }
        case 1: { color = paper(p, edge); }
        case 2: { color = silk(p); }
        case 3: { color = contour(p); }
        case 4: { color = waves(p); }
        case 5: { color = dots(p); }
        default: {}
    }
    // Hides the steps between dark shades; too fine to be seen as grain.
    color += (hash(floor(in.position.xy)) - 0.5) / 255.0;
    color = clamp(color, vec3<f32>(0.0), vec3<f32>(1.0));
    if (u.linear > 0.5) {
        color = pow(color, vec3<f32>(2.2));
    }
    return vec4<f32>(color, u.alpha * corners(at));
}
