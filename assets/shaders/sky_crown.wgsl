struct FrameUniforms {
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    camera_pos_time: vec4<f32>,
    sun_dir_outline: vec4<f32>,
    fog_color: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> frame: FrameUniforms;

struct SkyOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) ndc: vec2<f32>,
};

@vertex
fn vs_sky(@builtin(vertex_index) idx: u32) -> SkyOut {
    // Fullscreen oversized triangle covering NDC [-1, 1].
    var positions = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -3.0),
        vec2<f32>(3.0, 1.0),
        vec2<f32>(-1.0, 1.0),
    );
    let p = positions[idx];
    var out: SkyOut;
    out.clip_pos = vec4<f32>(p, 0.9999, 1.0);
    out.ndc = p;
    return out;
}

fn hash12(p: vec2<f32>) -> f32 {
    let h = dot(p, vec2<f32>(127.1, 311.7));
    return fract(sin(h) * 43758.5453123);
}

@fragment
fn fs_sky(in: SkyOut) -> @location(0) vec4<f32> {
    let clip_far = vec4<f32>(in.ndc, 1.0, 1.0);
    let world_far = frame.inv_view_proj * clip_far;
    let dir = normalize(world_far.xyz / world_far.w - frame.camera_pos_time.xyz);
    let time = frame.camera_pos_time.w;
    let sun_dir = normalize(frame.sun_dir_outline.xyz);

    // Autumn Appalachian sky gradient: crisp high cerulean into golden horizon haze.
    let elev = clamp(dir.y, -0.2, 1.0);
    let horizon_t = pow(1.0 - clamp(elev, 0.0, 1.0), 2.35);
    let zenith_col = vec3<f32>(0.16, 0.30, 0.50);
    let mid_col = vec3<f32>(0.39, 0.53, 0.66);
    let horizon_col = vec3<f32>(0.88, 0.72, 0.52);

    var sky = mix(zenith_col, mid_col, clamp(1.0 - elev * 1.45, 0.0, 1.0));
    sky = mix(sky, horizon_col, horizon_t);

    // Warm sun disc and Mie scatter halo.
    let sun_dot = max(dot(dir, sun_dir), 0.0);
    let sun_halo = pow(sun_dot, 8.0) * 0.28 + pow(sun_dot, 64.0) * 0.45;
    let sun_disc = smoothstep(0.9985, 0.9994, sun_dot);
    sky += vec3<f32>(1.0, 0.80, 0.48) * sun_halo + vec3<f32>(1.0, 0.95, 0.80) * sun_disc * 1.5;

    // Subtle painterly cloud bands stretched gently across the sky dome.
    if (dir.y > 0.04) {
        let uv = dir.xz / (dir.y + 0.18);
        let band = sin(uv.x * 0.75 + time * 0.015) * cos(uv.y * 0.9 - uv.x * 0.3);
        let puff = smoothstep(0.28, 0.72, band * 0.5 + 0.5) * smoothstep(0.04, 0.22, dir.y);
        let cloud_col = mix(vec3<f32>(0.95, 0.86, 0.74), vec3<f32>(0.76, 0.66, 0.62), 0.35);
        sky = mix(sky, cloud_col, puff * 0.28);
    }

    // Procedural Crown Ring arching majestically across the northern sky (-Z).
    // With dir.z < 0 and dir.y > 0 in the north, positive Z tilts the plane so dot(dir, n) = 0
    // rises ~46 deg above the northern horizon straight through the North Gate.
    let ring_normal = normalize(vec3<f32>(0.18, 0.68, 0.71));
    let plane_dist = dot(dir, ring_normal);
    let ring_core = exp(-pow(abs(plane_dist) / 0.016, 2.0));
    let ring_bevel = exp(-pow(abs(abs(plane_dist) - 0.022) / 0.0055, 2.0));
    let north_mask = smoothstep(-0.15, 0.12, -dir.z + 0.22) * smoothstep(0.01, 0.09, dir.y);

    // Azimuthal truss / window segmentation along the gilded orbital ring.
    let angle = atan2(dir.x, -dir.z + 0.001);
    let seg = sin(angle * 48.0);
    let rib = smoothstep(0.75, 0.95, abs(seg));
    let city_lights = step(0.84, hash12(vec2<f32>(floor(angle * 95.0), floor(plane_dist * 320.0))));

    // Inner bright biodomes & gilded hull coloration.
    let ring_gold = vec3<f32>(0.90, 0.74, 0.42);
    let ring_steel = vec3<f32>(0.34, 0.39, 0.46);
    let ring_shadow = mix(ring_steel, ring_gold, 0.58 + 0.32 * rib);
    let lit_factor = 0.55 + 0.45 * clamp(dot(dir, sun_dir) * 0.5 + 0.5, 0.0, 1.0);
    var ring_color = ring_shadow * lit_factor;
    ring_color += vec3<f32>(1.0, 0.88, 0.60) * city_lights * ring_core * 0.55;

    // Slight glowing compliance drop trails descending softly from the ring.
    let drop_a = exp(-pow((angle - 0.24) / 0.005, 2.0)) * smoothstep(0.08, 0.35, dir.y) * smoothstep(0.58, 0.34, dir.y);
    let drop_b = exp(-pow((angle + 0.31) / 0.004, 2.0)) * smoothstep(0.10, 0.30, dir.y) * smoothstep(0.52, 0.28, dir.y);
    let pulse = 0.65 + 0.35 * sin(time * 0.9 + dir.y * 12.0);
    let trail_mask = (drop_a + drop_b) * pulse * north_mask;

    // Composite Crown Ring with subtle atmospheric scattering tint so it feels genuinely orbital.
    let ring_alpha = clamp((ring_core * 0.92 + ring_bevel * 0.55) * north_mask, 0.0, 0.95);
    let atmo_ring = mix(ring_color, horizon_col, 0.16);
    sky = mix(sky, atmo_ring, ring_alpha);
    sky += vec3<f32>(1.0, 0.86, 0.68) * trail_mask * 0.24;

    // Distant Appalachian ridge silhouettes framing the horizon beyond the courtyard walls.
    let ridge_far = 0.055 + 0.028 * sin(angle * 3.1 + 0.7) + 0.015 * sin(angle * 7.5 - 1.2);
    let ridge_near = 0.022 + 0.016 * sin(angle * 5.2 + 2.1) + 0.009 * cos(angle * 11.3);
    if (dir.y < ridge_far) {
        sky = mix(vec3<f32>(0.34, 0.37, 0.48), horizon_col, 0.35);
    }
    if (dir.y < ridge_near) {
        sky = vec3<f32>(0.24, 0.25, 0.32);
    }

    return vec4<f32>(sky, 1.0);
}
