// ---------------------------------------------------------------------------
// Resolve pass: reads the HDR accumulation texture, applies exposure, ACES
// tonemapping, vignette and grain/dither, and writes to the (sRGB) target.
// Also upsamples when rendering at reduced internal resolution.
// ---------------------------------------------------------------------------

@group(1) @binding(0) var t_accum: texture_2d<f32>;
@group(1) @binding(1) var s_linear: sampler;

fn aces(x: vec3<f32>) -> vec3<f32> {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    return clamp((x * (a * x + b)) / (x * (c * x + d) + e), vec3<f32>(0.0), vec3<f32>(1.0));
}

@fragment
fn fs_main(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    let out_size = P.jitter.zw;
    let uv = frag.xy / out_size;

    var col = textureSampleLevel(t_accum, s_linear, uv, 0.0).rgb;
    col = max(col, vec3<f32>(0.0));

    col *= P.post.x; // exposure
    col = aces(col);

    // vignette
    let q = uv * 2.0 - 1.0;
    let vig = 1.0 - P.post.y * smoothstep(0.4, 1.9, dot(q, q));
    col *= clamp(vig, 0.0, 1.0);

    // film grain / dither (kills gradient banding)
    let g = hash12(frag.xy + vec2<f32>(fract(P.cam_up.w) * 731.7, 0.0)) - 0.5;
    col += g * (0.012 * P.post.z + 0.004);

    return vec4<f32>(max(col, vec3<f32>(0.0)), 1.0);
}
