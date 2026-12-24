@group(0) @binding(0) var samp: sampler;
@group(0) @binding(1) var dye: texture_2d<f32>;

struct V {
    @builtin(position) pos: vec4f,
    @location(0) uv: vec2f,
}

@vertex
fn vs(@builtin(vertex_index) i: u32) -> V {
    let uv = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
    return V(vec4f(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0), uv);
}

fn thickness(uv: vec2f) -> f32 {
    return dot(textureSample(dye, samp, uv).rgb, vec3f(0.333));
}

@fragment
fn fs(v: V) -> @location(0) vec4f {
    let c = max(textureSample(dye, samp, v.uv).rgb, vec3f(0.0));
    let px = 1.5 / vec2f(textureDimensions(dye));

    // Light from the upper left picks out folds in the plumes.
    let slope = thickness(v.uv - px) - thickness(v.uv + px);
    let light = clamp(1.0 + slope * 1.6, 0.65, 1.45);

    let depth = mix(vec3f(0.010, 0.018, 0.032), vec3f(0.002, 0.003, 0.008), v.uv.y);
    let ink = (vec3f(1.0) - exp(-c * 1.5)) * light;
    var col = depth * (vec3f(1.0) - ink) + ink;

    // Dither against banding in the dark gradient.
    let n = fract(52.9829189 * fract(dot(v.pos.xy, vec2f(0.06711056, 0.00583715))));
    col += (n - 0.5) / 255.0;
    return vec4f(col, 1.0);
}
