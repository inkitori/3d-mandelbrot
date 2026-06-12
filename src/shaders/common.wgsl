// ---------------------------------------------------------------------------
// Shared between all pipelines: uniform params, hashing/noise, palettes,
// distance estimators, background.
// Concatenated in front of raymarch.wgsl / voxel.wgsl / voxel_bake.wgsl /
// tonemap.wgsl at pipeline creation.
// ---------------------------------------------------------------------------

struct Params {
    cam_pos:     vec4<f32>, // xyz = camera position, w = tan(fov/2)
    cam_right:   vec4<f32>, // xyz = right,           w = aspect
    cam_up:      vec4<f32>, // xyz = up,              w = time (s)
    cam_fwd:     vec4<f32>, // xyz = forward,         w = unused
    resolution:  vec4<f32>, // internal render w, h, 1/w, 1/h
    fractal:     vec4<f32>, // power, iterations, bailout, fractal kind
    julia:       vec4<f32>, // xyz = julia c, w = julia enabled
    boxp:        vec4<f32>, // box scale, min radius, fold limit, scene bounds
    light:       vec4<f32>, // xyz = dir to light, w = intensity
    light_color: vec4<f32>, // rgb = light color, w = ambient
    render:      vec4<f32>, // max steps, de stop factor, max dist, step scale
    shading:     vec4<f32>, // ao strength, shadow softness, specular, rim
    colorp:      vec4<f32>, // palette id, color shift, saturation, trap scale
    glowfog:     vec4<f32>, // glow, fog density, bg brightness, reflections
    post:        vec4<f32>, // exposure, vignette, grain, unused
    jitter:      vec4<f32>, // xy = subpixel jitter, zw = output (window) size
    voxel:       vec4<f32>, // grid res, bake z offset, voxel shadows, unused
};
@group(0) @binding(0) var<uniform> P: Params;

const FRACTAL_MANDELBULB: i32 = 0;
const FRACTAL_MANDELBOX:  i32 = 1;
const FRACTAL_MENGER:     i32 = 2;
const FRACTAL_SIERPINSKI: i32 = 3;
const FRACTAL_KLEINIAN:   i32 = 4;

// ---------------------------------------------------------------- hashing --

fn hash12(p: vec2<f32>) -> f32 {
    var p3 = fract(vec3<f32>(p.xyx) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

fn hash13(p: vec3<f32>) -> f32 {
    var p3 = fract(p * 0.1031);
    p3 += dot(p3, p3.zyx + 31.32);
    return fract((p3.x + p3.y) * p3.z);
}

fn vnoise(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = mix(hash13(i + vec3<f32>(0.0, 0.0, 0.0)), hash13(i + vec3<f32>(1.0, 0.0, 0.0)), u.x);
    let b = mix(hash13(i + vec3<f32>(0.0, 1.0, 0.0)), hash13(i + vec3<f32>(1.0, 1.0, 0.0)), u.x);
    let c = mix(hash13(i + vec3<f32>(0.0, 0.0, 1.0)), hash13(i + vec3<f32>(1.0, 0.0, 1.0)), u.x);
    let d = mix(hash13(i + vec3<f32>(0.0, 1.0, 1.0)), hash13(i + vec3<f32>(1.0, 1.0, 1.0)), u.x);
    return mix(mix(a, b, u.y), mix(c, d, u.y), u.z);
}

fn fbm(p: vec3<f32>) -> f32 {
    var v = 0.0;
    var a = 0.5;
    var q = p;
    for (var i = 0; i < 4; i++) {
        v += a * vnoise(q);
        q = q * 2.13 + vec3<f32>(1.7, 9.2, 4.1);
        a *= 0.5;
    }
    return v;
}

// --------------------------------------------------------------- palettes --

fn cospal(t: f32, a: vec3<f32>, b: vec3<f32>, c: vec3<f32>, d: vec3<f32>) -> vec3<f32> {
    return a + b * cos(6.28318530 * (c * t + d));
}

fn palette(t_in: f32) -> vec3<f32> {
    let t = t_in + P.colorp.y;
    let id = i32(P.colorp.x + 0.5);
    var col = vec3<f32>(0.5);
    if (id == 0) {        // Nebula
        col = cospal(t, vec3<f32>(0.50, 0.50, 0.55), vec3<f32>(0.45, 0.40, 0.50), vec3<f32>(1.0, 1.0, 1.0), vec3<f32>(0.00, 0.33, 0.67));
    } else if (id == 1) { // Molten
        col = cospal(t, vec3<f32>(0.55, 0.40, 0.30), vec3<f32>(0.50, 0.45, 0.35), vec3<f32>(1.0, 1.0, 1.0), vec3<f32>(0.00, 0.12, 0.25));
    } else if (id == 2) { // Glacier
        col = cospal(t, vec3<f32>(0.45, 0.52, 0.60), vec3<f32>(0.35, 0.40, 0.45), vec3<f32>(1.0, 1.0, 1.0), vec3<f32>(0.55, 0.64, 0.75));
    } else if (id == 3) { // Verdant
        col = cospal(t, vec3<f32>(0.40, 0.50, 0.40), vec3<f32>(0.40, 0.45, 0.35), vec3<f32>(1.0, 1.0, 0.6), vec3<f32>(0.25, 0.40, 0.25));
    } else if (id == 4) { // Aurora
        col = cospal(t, vec3<f32>(0.40, 0.55, 0.55), vec3<f32>(0.40, 0.45, 0.45), vec3<f32>(0.9, 0.9, 0.7), vec3<f32>(0.10, 0.45, 0.65));
    } else if (id == 5) { // Candy
        col = cospal(t, vec3<f32>(0.65, 0.50, 0.60), vec3<f32>(0.40, 0.40, 0.40), vec3<f32>(1.0, 1.0, 1.0), vec3<f32>(0.85, 0.05, 0.30));
    } else if (id == 6) { // Pearl
        col = cospal(t, vec3<f32>(0.75, 0.74, 0.72), vec3<f32>(0.18, 0.18, 0.20), vec3<f32>(1.0, 1.0, 1.0), vec3<f32>(0.00, 0.05, 0.12));
    } else {              // Sunset
        col = cospal(t, vec3<f32>(0.55, 0.42, 0.45), vec3<f32>(0.45, 0.38, 0.40), vec3<f32>(1.0, 1.0, 0.8), vec3<f32>(0.95, 0.15, 0.35));
    }
    col = max(col, vec3<f32>(0.0));
    let g = dot(col, vec3<f32>(0.299, 0.587, 0.114));
    return mix(vec3<f32>(g), col, P.colorp.z);
}

// Maps a raw orbit-trap value to a palette coordinate.
fn trap_color(trap: f32) -> f32 {
    return clamp(1.0 - exp(-trap * P.colorp.w), 0.0, 1.0);
}

// ----------------------------------------------------- distance estimators --

fn sd_box(p: vec3<f32>, b: vec3<f32>) -> f32 {
    let q = abs(p) - b;
    return length(max(q, vec3<f32>(0.0))) + min(max(q.x, max(q.y, q.z)), 0.0);
}

fn de_mandelbulb(pos: vec3<f32>, trap: ptr<function, f32>) -> f32 {
    let power = P.fractal.x;
    let iters = i32(P.fractal.y);
    let bailout = P.fractal.z;
    let c = select(pos, P.julia.xyz, P.julia.w > 0.5);
    var z = pos;
    var dr = 1.0;
    var r = length(z);
    var t = 1e10;
    for (var i = 0; i < iters; i++) {
        r = max(length(z), 1e-9);
        if (r > bailout) { break; }
        t = min(t, r);
        let theta = acos(clamp(z.z / r, -1.0, 1.0)) * power;
        let phi = atan2(z.y, z.x) * power;
        dr = pow(r, power - 1.0) * power * dr + 1.0;
        let zr = pow(r, power);
        z = zr * vec3<f32>(sin(theta) * cos(phi), sin(theta) * sin(phi), cos(theta)) + c;
    }
    *trap = t;
    return 0.5 * log(max(r, 1e-9)) * r / dr;
}

fn de_mandelbox(pos: vec3<f32>, trap: ptr<function, f32>) -> f32 {
    let scale = P.boxp.x;
    let mr2 = P.boxp.y * P.boxp.y;
    let fold = P.boxp.z;
    let iters = i32(P.fractal.y);
    let c = select(pos, P.julia.xyz, P.julia.w > 0.5);
    var z = pos;
    var dr = 1.0;
    var t = 1e10;
    for (var i = 0; i < iters; i++) {
        z = clamp(z, vec3<f32>(-fold), vec3<f32>(fold)) * 2.0 - z;
        let r2 = dot(z, z);
        t = min(t, sqrt(r2));
        if (r2 < mr2) {
            let f = 1.0 / mr2;
            z *= f;
            dr *= f;
        } else if (r2 < 1.0) {
            let f = 1.0 / r2;
            z *= f;
            dr *= f;
        }
        z = z * scale + c;
        dr = dr * abs(scale) + 1.0;
        if (dot(z, z) > 4000.0) { break; }
    }
    *trap = t;
    return length(z) / abs(dr);
}

fn de_menger(pos: vec3<f32>, trap: ptr<function, f32>) -> f32 {
    var d = sd_box(pos, vec3<f32>(1.0));
    var s = 1.0;
    var t = 1e10;
    let iters = min(i32(P.fractal.y), 8);
    for (var m = 0; m < iters; m++) {
        let a = fract(pos * s * 0.5) * 2.0 - 1.0;
        s *= 3.0;
        let r = abs(1.0 - 3.0 * abs(a));
        t = min(t, length(a));
        let da = max(r.x, r.y);
        let db = max(r.y, r.z);
        let dc = max(r.z, r.x);
        let c = (min(da, min(db, dc)) - 1.0) / s;
        d = max(d, c);
    }
    *trap = t;
    return d;
}

fn de_sierpinski(pos: vec3<f32>, trap: ptr<function, f32>) -> f32 {
    let scale = 2.0;
    let offset = vec3<f32>(1.0);
    let iters = min(i32(P.fractal.y), 20);
    var z = pos;
    var t = 1e10;
    for (var i = 0; i < iters; i++) {
        if (z.x + z.y < 0.0) { z = vec3<f32>(-z.y, -z.x, z.z); }
        if (z.x + z.z < 0.0) { z = vec3<f32>(-z.z, z.y, -z.x); }
        if (z.y + z.z < 0.0) { z = vec3<f32>(z.x, -z.z, -z.y); }
        z = z * scale - offset * (scale - 1.0);
        t = min(t, length(z) * pow(0.5, f32(i)));
    }
    *trap = t;
    return length(z) * pow(scale, -f32(iters));
}

fn de_kleinian(pos: vec3<f32>, trap: ptr<function, f32>) -> f32 {
    let csize = vec3<f32>(0.92436, 0.90756, 0.92436);
    let size = 1.0;
    let c = select(vec3<f32>(0.0), P.julia.xyz * 0.2, P.julia.w > 0.5);
    let iters = min(i32(P.fractal.y), 14);
    var p = pos;
    var defac = 1.0;
    var t = 1e10;
    for (var i = 0; i < iters; i++) {
        p = 2.0 * clamp(p, -csize, csize) - p;
        let r2 = max(dot(p, p), 1e-9);
        t = min(t, r2);
        let k = max(size / r2, 1.0);
        p *= k;
        defac *= k;
        p += c;
    }
    let rxy = length(p.xy);
    return max(rxy - 0.92784, abs(rxy * p.z) / max(length(p), 1e-9)) / defac;
}

// Scene distance with orbit-trap output.
fn map(p: vec3<f32>, trap: ptr<function, f32>) -> f32 {
    let kind = i32(P.fractal.w + 0.5);
    if (kind == FRACTAL_MANDELBOX) {
        return de_mandelbox(p, trap);
    } else if (kind == FRACTAL_MENGER) {
        return de_menger(p, trap);
    } else if (kind == FRACTAL_SIERPINSKI) {
        return de_sierpinski(p, trap);
    } else if (kind == FRACTAL_KLEINIAN) {
        return de_kleinian(p, trap);
    }
    return de_mandelbulb(p, trap);
}

fn map_d(p: vec3<f32>) -> f32 {
    var t: f32 = 0.0;
    return map(p, &t);
}

// --------------------------------------------------------------- geometry --

// Slab intersection with the cube [-b, b]^3. Returns (t_near, t_far).
fn box_intersect(ro: vec3<f32>, rd: vec3<f32>, b: f32) -> vec2<f32> {
    let inv = 1.0 / rd;
    let t0 = (vec3<f32>(-b) - ro) * inv;
    let t1 = (vec3<f32>(b) - ro) * inv;
    let tmin = min(t0, t1);
    let tmax = max(t0, t1);
    let tn = max(max(tmin.x, tmin.y), tmin.z);
    let tf = min(min(tmax.x, tmax.y), tmax.z);
    return vec2<f32>(tn, tf);
}

fn camera_ray(frag_xy: vec2<f32>) -> vec3<f32> {
    let res = P.resolution.xy;
    var p = (2.0 * (frag_xy + P.jitter.xy) - res) / res.y;
    p.y = -p.y;
    let tanf = P.cam_pos.w;
    return normalize(P.cam_fwd.xyz + tanf * (p.x * P.cam_right.xyz + p.y * P.cam_up.xyz));
}

// ------------------------------------------------------------- background --

fn stars(rd: vec3<f32>) -> f32 {
    let p = rd * 70.0;
    let id = floor(p);
    let h = hash13(id);
    let f = fract(p) - 0.5;
    let core = smoothstep(0.28, 0.0, length(f));
    let gate = step(0.997, h);
    let tw = 0.55 + 0.45 * sin(P.cam_up.w * 2.0 + h * 41.0);
    return core * gate * tw * 0.8;
}

fn background(rd: vec3<f32>) -> vec3<f32> {
    let lo = palette(0.05);
    let hi = palette(0.55);
    var col = mix(lo * 0.030, hi * 0.075, smoothstep(-0.6, 0.7, rd.y));
    let n = fbm(rd * 2.5 + vec3<f32>(7.1, 3.7, 1.3));
    col += palette(n * 0.9 + 0.25) * n * n * n * 0.16;
    col += hi * 0.03 * pow(1.0 - abs(rd.y), 3.0);
    let sd = max(dot(rd, P.light.xyz), 0.0);
    col += P.light_color.rgb * (pow(sd, 600.0) * 6.0 + pow(sd, 24.0) * 0.22) * P.light.w * 0.5;
    col += vec3<f32>(stars(rd));
    return col * P.glowfog.z;
}

// ------------------------------------------------------- fullscreen vertex --

@vertex
fn vs_main(@builtin(vertex_index) vi: u32) -> @builtin(position) vec4<f32> {
    let xy = vec2<f32>(f32((vi << 1u) & 2u), f32(vi & 2u));
    return vec4<f32>(xy * 2.0 - 1.0, 0.0, 1.0);
}
