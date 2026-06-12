// ---------------------------------------------------------------------------
// Real-time distance-estimated ray marcher with soft shadows, AO, fog, glow
// and optional one-bounce reflections. Writes linear HDR into the
// accumulation target (blend constants average successive jittered samples).
// ---------------------------------------------------------------------------

struct Hit {
    ok: bool,
    t: f32,
    trap: f32,
    steps: f32,
};

fn march(ro: vec3<f32>, rd: vec3<f32>, t_start: f32, t_max: f32, max_steps: i32, pix: f32) -> Hit {
    var h: Hit;
    h.ok = false;
    h.t = t_start;
    h.trap = 0.0;
    h.steps = 0.0;
    var t = t_start;
    for (var i = 0; i < max_steps; i++) {
        let pos = ro + rd * t;
        var tr: f32 = 0.0;
        let d = map(pos, &tr);
        let eps = pix * t * P.render.y;
        if (d < eps) {
            h.ok = true;
            h.t = t;
            h.trap = tr;
            h.steps = f32(i);
            return h;
        }
        t += d * P.render.w;
        h.steps = f32(i);
        if (t > t_max) { break; }
    }
    h.t = t;
    return h;
}

fn calc_normal(p: vec3<f32>, eps: f32) -> vec3<f32> {
    let e = vec2<f32>(1.0, -1.0) * 0.5773 * eps;
    var tr: f32 = 0.0;
    let n = e.xyy * map(p + e.xyy, &tr)
          + e.yyx * map(p + e.yyx, &tr)
          + e.yxy * map(p + e.yxy, &tr)
          + e.xxx * map(p + e.xxx, &tr);
    return normalize(n);
}

fn calc_ao(p: vec3<f32>, n: vec3<f32>) -> f32 {
    let scale = P.boxp.w * 0.018;
    var occ = 0.0;
    var sca = 1.0;
    for (var i = 1; i <= 5; i++) {
        let h = scale * f32(i);
        var tr: f32 = 0.0;
        let d = map(p + n * h, &tr);
        occ += (h - d) * sca;
        sca *= 0.72;
    }
    let ao = clamp(1.0 - 2.0 * occ / scale * 0.2, 0.0, 1.0);
    return mix(1.0, ao, clamp(P.shading.x, 0.0, 1.5));
}

fn soft_shadow(ro: vec3<f32>, rd: vec3<f32>, t_min: f32, t_max: f32) -> f32 {
    let k = P.shading.y;
    var res = 1.0;
    var t = t_min;
    for (var i = 0; i < 48; i++) {
        var tr: f32 = 0.0;
        let d = map(ro + rd * t, &tr);
        res = min(res, k * d / t);
        t += clamp(d, t_min * 0.5, P.boxp.w * 0.08);
        if (res < 0.004 || t > t_max) { break; }
    }
    return clamp(res, 0.0, 1.0);
}

fn shade(pos: vec3<f32>, rd: vec3<f32>, n: vec3<f32>, trap: f32, ao: f32, with_shadow: bool) -> vec3<f32> {
    let l_dir = P.light.xyz;
    let t1 = trap_color(trap);
    // ridges take the main palette tone; crevices sink into a darker,
    // hue-shifted partner tone — the classic two-tone fractal look
    let ridge = palette(t1);
    let crevice = palette(t1 + 0.45) * 0.35;
    let base = mix(crevice, ridge, ao * ao);
    let dif = max(dot(n, l_dir), 0.0);

    var sh = 1.0;
    if (with_shadow && dif > 0.001) {
        sh = soft_shadow(pos + n * P.boxp.w * 0.002, l_dir, P.boxp.w * 0.004, P.boxp.w * 2.0);
    }

    let hal = normalize(l_dir - rd);
    let spe = pow(max(dot(n, hal), 0.0), 36.0) * P.shading.z * dif * sh;
    let fre = pow(clamp(1.0 + dot(n, rd), 0.0, 1.0), 4.0);

    // sky-ish ambient tinted by the palette so everything stays cohesive
    let sky_amb = mix(palette(0.1), palette(0.6), clamp(0.5 + 0.5 * n.y, 0.0, 1.0));

    var col = base * sky_amb * P.light_color.w * ao * 1.3;
    col += base * dif * sh * P.light_color.rgb * P.light.w * 0.85;
    col += P.light_color.rgb * spe * P.light.w * 0.8;
    col += ridge * fre * P.shading.w * ao;
    return col;
}

@fragment
fn fs_main(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    let ro = P.cam_pos.xyz;
    let rd = camera_ray(frag.xy);
    let bounds = P.boxp.w;
    let max_steps = i32(P.render.x);
    let pix = 2.0 * P.cam_pos.w * P.resolution.w; // pixel cone angle

    let bg = background(rd);
    var col = bg;

    let bb = box_intersect(ro, rd, bounds * 1.05);
    var glow_amt = 0.0;

    if (bb.x < bb.y && bb.y > 0.0) {
        let t0 = max(bb.x, pix);
        let t1 = min(bb.y, P.render.z);
        let h = march(ro, rd, t0, t1, max_steps, pix);
        glow_amt = h.steps / f32(max_steps);

        if (h.ok) {
            let pos = ro + rd * h.t;
            let eps = pix * h.t * P.render.y;
            let n = calc_normal(pos, eps * 1.5);
            let ao = calc_ao(pos, n);
            var lit = shade(pos, rd, n, h.trap, ao, true);

            // one-bounce reflection
            if (P.glowfog.w > 0.5) {
                let rdir = reflect(rd, n);
                let rro = pos + n * eps * 4.0;
                let rbb = box_intersect(rro, rdir, bounds * 1.05);
                var rcol = background(rdir);
                if (rbb.x < rbb.y && rbb.y > 0.0) {
                    let rh = march(rro, rdir, eps * 4.0, min(rbb.y, P.render.z), max_steps / 2, pix * 2.0);
                    if (rh.ok) {
                        let rpos = rro + rdir * rh.t;
                        let rn = calc_normal(rpos, pix * rh.t * P.render.y * 2.0);
                        let rao = calc_ao(rpos, rn);
                        rcol = shade(rpos, rdir, rn, rh.trap, rao, false);
                        rcol = mix(background(rdir), rcol, exp(-P.glowfog.y * rh.t * rh.t * 0.5));
                    }
                }
                let fre = pow(clamp(1.0 + dot(n, rd), 0.0, 1.0), 3.0);
                lit += rcol * fre * clamp(P.shading.z, 0.0, 1.0) * 0.7;
            }

            // distance fog toward background
            col = mix(bg, lit, exp(-P.glowfog.y * h.t * h.t * 0.5));
        }
    }

    // step-count glow: outlines silhouettes and tight crevices
    let glow_col = palette(0.85) + vec3<f32>(0.1);
    col += glow_col * pow(glow_amt, 2.6) * P.glowfog.x;

    return vec4<f32>(col, 1.0);
}
