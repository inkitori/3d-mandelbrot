// ---------------------------------------------------------------------------
// Bakes the current fractal into the packed voxel grid. One invocation
// evaluates 4 cells along x and writes a single u32 word (no write races).
// Baking proceeds in z-slabs across frames; P.voxel.y is this slab's offset.
// ---------------------------------------------------------------------------

@group(1) @binding(0) var<storage, read_write> voxels: array<u32>;

@compute @workgroup_size(8, 8, 4)
fn cs_main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let r = u32(P.voxel.x);
    let words_x = r / 4u;
    if (gid.x >= words_x || gid.y >= r) {
        return;
    }
    let z = gid.z + u32(P.voxel.y);
    if (z >= r) {
        return;
    }

    let b = P.boxp.w;
    let cell = 2.0 * b / f32(r);
    let fill_dist = cell * 0.75;

    var word = 0u;
    for (var k = 0u; k < 4u; k++) {
        let xi = gid.x * 4u + k;
        let pc = (vec3<f32>(f32(xi), f32(gid.y), f32(z)) + 0.5) / f32(r) * 2.0 * b - vec3<f32>(b);
        var trap: f32 = 0.0;
        let d = map(pc, &trap);
        if (d < fill_dist) {
            let v = clamp(1.0 - exp(-trap * 1.5), 0.0, 1.0);
            let byte = u32(1.0 + v * 254.0);
            word |= byte << (k * 8u);
        }
    }
    voxels[gid.x + words_x * (gid.y + r * z)] = word;
}
