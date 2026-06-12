// ---------------------------------------------------------------------------
// Voxel mode: DDA traversal of a baked occupancy grid (4 cells packed per
// u32). Glowing-cube aesthetic with face shading, contact AO, voxel shadows
// and edge lines. Shares background/palette/fog with the ray marcher.
// ---------------------------------------------------------------------------

@group(1) @binding(0) var<storage, read> voxels: array<u32>;

fn voxel_at(c: vec3<i32>, r: i32) -> f32 {
    if (any(c < vec3<i32>(0)) || any(c >= vec3<i32>(r))) {
        return 0.0;
    }
    let idx = c.x + r * (c.y + r * c.z);
    let word = voxels[u32(idx) >> 2u];
    let byte = (word >> ((u32(idx) & 3u) * 8u)) & 0xffu;
    return f32(byte) / 255.0;
}

struct VHit {
    ok: bool,
    t: f32,
    v: f32,
    cell: vec3<i32>,
    n: vec3<f32>,
};

fn dda(ro: vec3<f32>, rd: vec3<f32>, t_enter: f32, t_exit: f32, entry_n: vec3<f32>, max_steps: i32) -> VHit {
    var h: VHit;
    h.ok = false;
    let r = i32(P.voxel.x);
    let b = P.boxp.w;
    let cell = 2.0 * b / f32(r);

    var t = t_enter;
    let p0 = ro + rd * (t + cell * 1e-4);
    var c = clamp(vec3<i32>(floor((p0 + vec3<f32>(b)) / cell)), vec3<i32>(0), vec3<i32>(r - 1));
    let stp = vec3<i32>(sign(rd));
    let delta = abs(vec3<f32>(cell) / rd);
    let next_b = (vec3<f32>(c) + max(vec3<f32>(stp), vec3<f32>(0.0))) * cell - vec3<f32>(b);
    var tm = (next_b - ro) / rd;
    var n = entry_n;

    for (var i = 0; i < max_steps; i++) {
        let v = voxel_at(c, r);
        if (v > 0.0) {
            h.ok = true;
            h.t = t;
            h.v = v;
            h.cell = c;
            h.n = n;
            return h;
        }
        if (tm.x < tm.y && tm.x < tm.z) {
            c.x += stp.x;
            t = tm.x;
            tm.x += delta.x;
            n = vec3<f32>(-f32(stp.x), 0.0, 0.0);
        } else if (tm.y < tm.z) {
            c.y += stp.y;
            t = tm.y;
            tm.y += delta.y;
            n = vec3<f32>(0.0, -f32(stp.y), 0.0);
        } else {
            c.z += stp.z;
            t = tm.z;
            tm.z += delta.z;
            n = vec3<f32>(0.0, 0.0, -f32(stp.z));
        }
        if (t > t_exit || any(c < vec3<i32>(0)) || any(c >= vec3<i32>(r))) {
            break;
        }
    }
    return h;
}

// Fraction of the 3x3 neighbor layer just outside the hit face that is solid.
fn face_occlusion(cell: vec3<i32>, n: vec3<f32>, r: i32) -> f32 {
    let ni = vec3<i32>(n);
    let above = cell + ni;
    var ta = vec3<i32>(0, 0, 1);
    if (abs(ni.z) == 1) { ta = vec3<i32>(1, 0, 0); }
    let tb = vec3<i32>(
        ni.y * ta.z - ni.z * ta.y,
        ni.z * ta.x - ni.x * ta.z,
        ni.x * ta.y - ni.y * ta.x,
    );
    var occ = 0.0;
    for (var u = -1; u <= 1; u++) {
        for (var v = -1; v <= 1; v++) {
            if (u == 0 && v == 0) { continue; }
            let s = voxel_at(above + ta * u + tb * v, r);
            occ += select(0.0, 1.0, s > 0.0);
        }
    }
    return occ / 8.0;
}

@fragment
fn fs_main(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    let ro = P.cam_pos.xyz;
    let rd = camera_ray(frag.xy);
    let b = P.boxp.w;
    let r = i32(P.voxel.x);
    let cell = 2.0 * b / f32(r);

    let bg = background(rd);
    var col = bg;

    let bb = box_intersect(ro, rd, b);
    if (bb.x < bb.y && bb.y > 0.0) {
        let t0 = max(bb.x, 0.0);

        // entry face normal (which slab clipped t_near)
        var en = vec3<f32>(0.0);
        if (bb.x > 0.0) {
            let pe = ro + rd * bb.x;
            let a = abs(pe) / b;
            if (a.x > a.y && a.x > a.z) {
                en = vec3<f32>(-sign(rd.x), 0.0, 0.0);
            } else if (a.y > a.z) {
                en = vec3<f32>(0.0, -sign(rd.y), 0.0);
            } else {
                en = vec3<f32>(0.0, 0.0, -sign(rd.z));
            }
        }

        let h = dda(ro, rd, t0, bb.y, en, r * 3 + 8);
        if (h.ok) {
            let pos = ro + rd * h.t;
            let n = normalize(select(h.n, -rd, dot(h.n, h.n) < 0.5));
            let l_dir = P.light.xyz;

            let base = palette(h.v * clamp(P.colorp.w, 0.3, 2.5) * 1.3) * mix(0.35, 1.0, h.v);
            let dif = max(dot(n, l_dir), 0.0);

            // voxel shadow: short DDA toward the light
            var sh = 1.0;
            if (P.voxel.z > 0.5 && dif > 0.001) {
                let sro = pos + n * cell * 0.51;
                let sbb = box_intersect(sro, l_dir, b);
                if (sbb.y > 0.0) {
                    let s = dda(sro, l_dir, max(sbb.x, 0.0), sbb.y, n, 96);
                    if (s.ok) { sh = 0.25; }
                }
            }

            let occ = face_occlusion(h.cell, n, r);
            let ao = mix(1.0, 1.0 - occ * 0.75, clamp(P.shading.x, 0.0, 1.5));

            // edge lines on the hit face for that crisp voxel look
            let local = fract((pos + vec3<f32>(b)) / cell);
            let mask = vec3<f32>(1.0) - abs(n);
            let edge2 = min(local, vec3<f32>(1.0) - local) * mask + (vec3<f32>(1.0) - mask);
            let edge_d = min(min(edge2.x, edge2.y), edge2.z);
            let edge = mix(0.5, 1.0, smoothstep(0.02, 0.12, edge_d));

            let sky_amb = mix(palette(0.1), palette(0.6), clamp(0.5 + 0.5 * n.y, 0.0, 1.0));
            let hal = normalize(l_dir - rd);
            let spe = pow(max(dot(n, hal), 0.0), 24.0) * P.shading.z * dif * sh;

            var lit = base * sky_amb * P.light_color.w * ao * 1.1;
            lit += base * dif * sh * P.light_color.rgb * P.light.w * 0.7;
            lit += P.light_color.rgb * spe * P.light.w * 0.6;

            // emissive cores: high-trap voxels glow from within
            let emit = pow(h.v, 3.0) * P.glowfog.x;
            lit += palette(h.v + 0.35) * emit * 1.4;

            lit *= edge;
            col = mix(bg, lit, exp(-P.glowfog.y * h.t * h.t * 0.5));
        }
    }

    return vec4<f32>(col, 1.0);
}
