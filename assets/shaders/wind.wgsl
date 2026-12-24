// Shared by the main view, both mirrors, the shadow maps and light injection.
// All phases use the resting position, independent of eye and draw order.
fn wind_position(in: VertexIn, p: vec3f) -> vec3f {
    let blade = in.material == 13u;
    let leaf = in.material == 10u;
    let branch = in.material == 3u && in.uv.y == -1.;
    if !(blade || leaf || branch) { return p; }

    // Follow the rain along +X and +Z. A gust travels across the stand,
    // with the higher, more flexible shoots responding a little later.
    let t = frame.camera_pos_time.w;
    let along = vec2f(0.90, 0.435);
    let side = vec2f(-along.y, along.x);
    let front = dot(p.xz, along);
    let gust = sin(1.63*t - 0.29*front - 0.12*p.y);
    let roll = sin(0.93*t - 0.17*front + 0.33*dot(p.xz, side));
    let load = 0.4 + 0.68*gust + 0.28*roll;
    let flex = select(0.14*smoothstep(0.6, 8.5, p.y), 0.054*in.uv.x, blade);
    let bend = flex*load;
    var drift = along*bend + side*(0.23*flex*roll);
    var lift = -1.4*bend*bend;
    if !branch {
        // Small, fast ripples run over the slower stroke of the branch.
        let ripple = sin(6.7*t - 3.4*front + 5.1*p.y);
        let flutter = flex*(0.09 + 0.057*gust)*ripple;
        drift += side*flutter;
        lift += flutter;
    }
    return p + vec3f(drift.x, lift, drift.y);
}
