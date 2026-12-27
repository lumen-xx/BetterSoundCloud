// Blurs a copy of what is already drawn and lays a colour over it.

struct Uniforms {
    // Top left, top right, bottom right, bottom left.
    corners: vec4<f32>,
    // The colour, and how much of it covers the blur.
    tint: vec4<f32>,
    // Where the shape starts in the copy, and how much of the copy it takes.
    from_uv: vec2<f32>,
    span: vec2<f32>,
    size: vec2<f32>,
    pad: vec2<f32>,
}

@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var image: texture_2d<f32>;
@group(0) @binding(2) var smooth_sampler: sampler;

struct Vertex {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> Vertex {
    let uv = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    var out: Vertex;
    out.position = vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0);
    out.uv = uv;
    return out;
}

fn read(uv: vec2<f32>) -> vec4<f32> {
    return textureSampleLevel(image, smooth_sampler, uv, 0.0);
}

// To a quarter of the size.
@fragment
fn fs_shrink(in: Vertex) -> @location(0) vec4<f32> {
    let texel = 1.0 / vec2<f32>(textureDimensions(image));
    return (read(in.uv + texel * vec2<f32>(-1.0, -1.0)) + read(in.uv + texel * vec2<f32>(1.0, -1.0))
        + read(in.uv + texel * vec2<f32>(-1.0, 1.0)) + read(in.uv + texel * vec2<f32>(1.0, 1.0))) * 0.25;
}

fn blur(uv: vec2<f32>, step: vec2<f32>) -> vec4<f32> {
    let texel = step / vec2<f32>(textureDimensions(image));
    var sum = vec4<f32>(0.0);
    var weights = 0.0;
    for (var i = -10; i <= 10; i++) {
        let weight = exp(-f32(i * i) / 40.0);
        sum += read(uv + texel * f32(i)) * weight;
        weights += weight;
    }
    return sum / weights;
}

@fragment
fn fs_across(in: Vertex) -> @location(0) vec4<f32> {
    return blur(in.uv, vec2<f32>(1.0, 0.0));
}

@fragment
fn fs_down(in: Vertex) -> @location(0) vec4<f32> {
    return blur(in.uv, vec2<f32>(0.0, 1.0));
}

@fragment
fn fs_main(in: Vertex) -> @location(0) vec4<f32> {
    let half_size = u.size * 0.5;
    let p = in.uv * u.size - half_size;
    let upper = select(u.corners.x, u.corners.y, p.x > 0.0);
    let lower = select(u.corners.w, u.corners.z, p.x > 0.0);
    let radius = select(upper, lower, p.y > 0.0);
    let q = abs(p) - half_size + radius;
    let distance = length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - radius;
    let inside = select(clamp(0.5 - distance * 2.0, 0.0, 1.0), 1.0, radius <= 0.0);
    let behind = read(u.from_uv + in.uv * u.span).rgb;
    return vec4<f32>(mix(behind, u.tint.rgb, u.tint.a), inside);
}
