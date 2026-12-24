// Stable-fluids simulation. Velocity is in screen heights per second, y points down.
// Dye: rgb = ink colour x amount, a = weight (positive sinks, negative rises).

struct Splat {
    pos: vec2f,    // uv
    vel: vec2f,    // heights per second
    color: vec4f,  // rgb + weight, per second
    radius: f32,   // heights
    push: f32,     // how strongly the water is dragged towards vel
    _pad: vec2f,
}

struct Globals {
    dt: f32,
    time: f32,
    aspect: f32,
    splat_count: u32,
    swirl: f32,
    _pad0: f32,
    _pad1: f32,
    _pad2: f32,
    splats: array<Splat, 8>,
}

@group(0) @binding(0) var<uniform> g: Globals;
@group(0) @binding(1) var samp: sampler;
@group(0) @binding(2) var tex_a: texture_2d<f32>;
@group(0) @binding(3) var tex_b: texture_2d<f32>;
@group(0) @binding(4) var tex_c: texture_2d<f32>;
@group(0) @binding(5) var out: texture_storage_2d<rgba16float, write>;

fn uv_of(id: vec2u, size: vec2u) -> vec2f {
    return (vec2f(id) + 0.5) / vec2f(size);
}

fn samp_at(t: texture_2d<f32>, uv: vec2f) -> vec4f {
    return textureSampleLevel(t, samp, uv, 0.0);
}

// Heights per second -> uv per second.
fn to_uv(v: vec2f) -> vec2f {
    return vec2f(v.x / g.aspect, v.y);
}

fn load(t: texture_2d<f32>, p: vec2i) -> vec4f {
    let hi = vec2i(textureDimensions(t)) - 1;
    return textureLoad(t, clamp(p, vec2i(0), hi), 0);
}

fn falloff(uv: vec2f, s: Splat) -> f32 {
    var d = uv - s.pos;
    d.x *= g.aspect;
    return exp(-dot(d, d) / (s.radius * s.radius));
}

// tex_a = velocity
@compute @workgroup_size(8, 8)
fn advect_velocity(@builtin(global_invocation_id) id: vec3u) {
    let size = textureDimensions(out);
    let uv = uv_of(id.xy, size);
    let v = samp_at(tex_a, uv).xy;
    let moved = samp_at(tex_a, uv - to_uv(v) * g.dt).xy * exp(-0.12 * g.dt);
    textureStore(out, id.xy, vec4f(moved, 0.0, 0.0));
}

fn curl_at(p: vec2i) -> f32 {
    let l = load(tex_a, p - vec2i(1, 0)).y;
    let r = load(tex_a, p + vec2i(1, 0)).y;
    let u = load(tex_a, p - vec2i(0, 1)).x;
    let d = load(tex_a, p + vec2i(0, 1)).x;
    return 0.5 * ((r - l) - (d - u));
}

// tex_a = velocity, tex_b = dye. Vorticity confinement, buoyancy, splats.
@compute @workgroup_size(8, 8)
fn forces(@builtin(global_invocation_id) id: vec3u) {
    let size = textureDimensions(out);
    let p = vec2i(id.xy);
    let uv = uv_of(id.xy, size);
    var v = load(tex_a, p).xy;

    let c = curl_at(p);
    var grad = 0.5 * vec2f(
        abs(curl_at(p + vec2i(1, 0))) - abs(curl_at(p - vec2i(1, 0))),
        abs(curl_at(p + vec2i(0, 1))) - abs(curl_at(p - vec2i(0, 1))));
    grad /= length(grad) + 1e-5;
    // The curl is measured from cell to cell, so a coarser grid reads larger.
    let cells = f32(size.y) / 360.0;
    v += vec2f(grad.y, -grad.x) * c * cells * g.swirl * g.dt;

    v.y += clamp(samp_at(tex_b, uv).a, -2.0, 2.0) * 0.11 * g.dt;

    for (var i = 0u; i < g.splat_count; i++) {
        let s = g.splats[i];
        let k = clamp(falloff(uv, s) * s.push * g.dt, 0.0, 1.0);
        v = mix(v, s.vel, k);
    }

    // Closed tank.
    if (p.x == 0 || p.x == i32(size.x) - 1) { v.x = 0.0; }
    if (p.y == 0 || p.y == i32(size.y) - 1) { v.y = 0.0; }

    textureStore(out, id.xy, vec4f(v, 0.0, 0.0));
}

// tex_a = velocity
@compute @workgroup_size(8, 8)
fn divergence(@builtin(global_invocation_id) id: vec3u) {
    let p = vec2i(id.xy);
    let l = load(tex_a, p - vec2i(1, 0)).x;
    let r = load(tex_a, p + vec2i(1, 0)).x;
    let u = load(tex_a, p - vec2i(0, 1)).y;
    let d = load(tex_a, p + vec2i(0, 1)).y;
    textureStore(out, id.xy, vec4f(0.5 * (r - l + d - u), 0.0, 0.0, 0.0));
}

// tex_a = pressure, tex_b = divergence
@compute @workgroup_size(8, 8)
fn jacobi(@builtin(global_invocation_id) id: vec3u) {
    let p = vec2i(id.xy);
    let sum = load(tex_a, p - vec2i(1, 0)).x + load(tex_a, p + vec2i(1, 0)).x
            + load(tex_a, p - vec2i(0, 1)).x + load(tex_a, p + vec2i(0, 1)).x;
    textureStore(out, id.xy, vec4f((sum - load(tex_b, p).x) * 0.25, 0.0, 0.0, 0.0));
}

// tex_a = pressure, tex_b = velocity
@compute @workgroup_size(8, 8)
fn project(@builtin(global_invocation_id) id: vec3u) {
    let p = vec2i(id.xy);
    let l = load(tex_a, p - vec2i(1, 0)).x;
    let r = load(tex_a, p + vec2i(1, 0)).x;
    let u = load(tex_a, p - vec2i(0, 1)).x;
    let d = load(tex_a, p + vec2i(0, 1)).x;
    let v = load(tex_b, p).xy - 0.5 * vec2f(r - l, d - u);
    textureStore(out, id.xy, vec4f(v, 0.0, 0.0));
}

// MacCormack dye advection, step 1. tex_a = velocity, tex_b = dye
@compute @workgroup_size(8, 8)
fn advect_dye(@builtin(global_invocation_id) id: vec3u) {
    let uv = uv_of(id.xy, textureDimensions(out));
    let v = samp_at(tex_a, uv).xy;
    textureStore(out, id.xy, samp_at(tex_b, uv - to_uv(v) * g.dt));
}

// Step 2: error correction, then decay and new ink.
// tex_a = velocity, tex_b = dye, tex_c = step 1 result
@compute @workgroup_size(8, 8)
fn correct_dye(@builtin(global_invocation_id) id: vec3u) {
    let size = textureDimensions(out);
    let uv = uv_of(id.xy, size);
    let v = samp_at(tex_a, uv).xy;
    let fwd = load(tex_c, vec2i(id.xy));
    let back = samp_at(tex_c, uv + to_uv(v) * g.dt);
    var c = fwd + 0.5 * (load(tex_b, vec2i(id.xy)) - back);

    // Limit to the source neighbourhood so the correction cannot ring.
    let src = (uv - to_uv(v) * g.dt) * vec2f(size) - 0.5;
    let q = vec2i(floor(src));
    let a = load(tex_b, q);
    let b = load(tex_b, q + vec2i(1, 0));
    let d = load(tex_b, q + vec2i(0, 1));
    let e = load(tex_b, q + vec2i(1, 1));
    c = clamp(c, min(min(a, b), min(d, e)), max(max(a, b), max(d, e)));

    // Ink slowly disperses so the water never turns to mud.
    c *= exp(-0.055 * g.dt);

    for (var i = 0u; i < g.splat_count; i++) {
        let s = g.splats[i];
        c += s.color * falloff(uv, s) * g.dt;
    }
    textureStore(out, id.xy, c);
}
