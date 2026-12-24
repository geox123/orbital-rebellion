struct CockpitUniforms {
    // x = armor_damage_ratio [0..1], y = time_sec, z = critical (0/1), w = viewport aspect
    params: vec4<f32>,
    // x = optics_comms_degraded (0/1), y = shield_raised (0/1), z = graft_progress [0..1], w = reserved
    status_flags: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> cockpit: CockpitUniforms;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_cockpit(@builtin(vertex_index) idx: u32) -> VsOut {
    var positions = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -3.0),
        vec2<f32>(-1.0, 1.0),
        vec2<f32>(3.0, 1.0),
    );
    let p = positions[idx];
    var out: VsOut;
    out.pos = vec4<f32>(p, 0.0, 1.0);
    out.uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    return out;
}

fn hash21(p: vec2<f32>) -> f32 {
    let h = dot(p, vec2<f32>(127.1, 311.7));
    return fract(sin(h) * 43758.5453123);
}

fn crack_web(uv: vec2<f32>, origin: vec2<f32>, aspect: f32, reach: f32, seed: f32) -> f32 {
    var d = uv - origin;
    d.x *= aspect;
    let r = length(d);
    if (r > reach || r < 0.002) {
        return 0.0;
    }
    let angle = atan2(d.y, d.x);
    let radial_freq = 9.0;
    let spoke_id = floor((angle + 3.14159) / (6.28318 / radial_freq));
    let jitter = (hash21(vec2<f32>(spoke_id, seed)) - 0.5) * 0.35;
    let bend = sin(r * 34.0 + spoke_id * 2.1 + seed) * 0.04;
    let spoke_phase = abs(fract((angle + jitter + bend) * radial_freq / 6.28318) - 0.5);
    let spoke_line = smoothstep(0.032, 0.006, spoke_phase * max(r, 0.04) * 3.8);

    // Concentric fracture rings connecting radial cracks.
    let ring_dist = abs(fract(r * 8.5 + seed * 0.3 + spoke_id * 0.13) - 0.5);
    let ring_line = smoothstep(0.045, 0.008, ring_dist) * step(0.06, r) * step(r, reach * 0.88);
    let falloff = 1.0 - smoothstep(reach * 0.65, reach, r);
    return clamp(max(spoke_line, ring_line * 0.72) * falloff, 0.0, 1.0);
}

// Distance inside each of the three chamfered panes, in units of screen
// height. One shared distance field keeps seals and rolled edges concentric.
fn glass_extent(uv: vec2f, aspect: f32) -> f32 {
    let x = abs(uv.x - 0.5);
    let front_x = (0.244 - x) * aspect;
    let front_y = min(uv.y - 0.148, 0.838 - uv.y);
    let front = min(min(front_x, front_y), (front_x + front_y - 0.038) * 0.707);
    let side_x = min(x - 0.268, 0.463 - x) * aspect;
    let side_y = min(uv.y - 0.154 + (x - 0.268) * 0.37, 0.809 - uv.y + (x - 0.268) * 0.27);
    let side = min(min(side_x, side_y), (side_x + side_y - 0.044) * 0.707);
    return max(front, side);
}

fn metal_seam(distance: f32, edge: f32, width: f32) -> f32 {
    return 1.0 - smoothstep(width * 0.25, width, abs(distance - edge));
}

fn canopy(uv: vec2f, aspect: f32, glass: f32, alert: f32) -> vec3f {
    let p = vec2f(abs(uv.x - 0.5) * aspect, uv.y);
    let d = -glass;
    let grain = hash21(floor(p * vec2f(680.0, 1040.0)));
    let wear = hash21(floor(p * 186.0));
    let metal = vec3f(0.043, 0.053, 0.054);
    let brass = vec3f(0.23, 0.154, 0.073);
    var result = metal * (0.70 + 0.26 * grain + 0.16 * wear);
    // Rubber seal, brass retainer, folded steel and grime in the groove.
    result *= 0.16 + 0.84 * smoothstep(0.003, 0.008, d);
    result += metal * 2.8 * metal_seam(d, 0.003, 0.0018);
    result += brass * (0.55 + 0.35 * wear) * metal_seam(d, 0.009, 0.002);
    result *= 1.0 - 0.77 * metal_seam(d, 0.013, 0.0035);
    result += metal * 2.2 * metal_seam(d, 0.017, 0.003);
    result *= 1.0 - 0.85 * metal_seam(d, 0.032, 0.0028);

    // Vertical fasteners and recessed horizontal seams in the side pillars.
    let side = abs(p.x - aspect * 0.256);
    if (side < 0.022 && uv.y > 0.16 && uv.y < 0.825) {
        let row = abs(fract(uv.y * 10.0) - 0.5) * 0.1;
        let bolt = length(vec2f(side, row));
        result *= 1.0 - 0.92 * metal_seam(row, 0.016, 0.0016);
        result = mix(result, metal * 0.11, 1.0 - smoothstep(0.005, 0.007, bolt));
        result += brass * metal_seam(bolt, 0.003, 0.0019);
    }

    // Armored overhead conduit bundles and their compression collars.
    let band = p.x - 0.354 - 0.68 * uv.y;
    if (abs(band) < 0.071 && uv.y < 0.143 && d > 0.021) {
        let wire = fract(band * 31.0) - 0.5;
        let cuff = metal_seam(uv.y, 0.072, 0.008);
        let sheen = metal_seam(wire, -0.20, 0.19);
        result = metal * (0.12 + 0.57 * (1.0 - abs(wire) * 2.0) + sheen);
        result += brass * cuff * (0.45 + sheen);
    }
    // Glass-side vents, then the raised lower console.
    if (d > 0.033 && uv.y > 0.87) {
        let sloped = p.x + (uv.y - 0.94) * 0.28;
        let joint = abs(fract(sloped * 5.0) - 0.5);
        result *= 0.54 + smoothstep(0.0, 0.035, joint) * 0.45;
        if (joint < 0.28 && p.x > 0.28 && uv.y < 0.952) {
            result *= 0.12 + 0.88 * smoothstep(0.21, 0.37, abs(fract(uv.y * 93.0) - 0.5));
        }
        result += metal * metal_seam(uv.y, 0.872, 0.004);
    }
    let edge_light = exp(-abs(uv.y - 0.83) * 19.0) + exp(-abs(uv.y - 0.158) * 24.0);
    result *= 0.42 + 0.84 * edge_light;
    result += vec3f(0.24, 0.029, 0.008) * alert * edge_light;
    return result;
}

@fragment
fn fs_cockpit(in: VsOut) -> @location(0) vec4<f32> {
    let damage = clamp(cockpit.params.x, 0.0, 1.0);
    let time_sec = cockpit.params.y;
    let critical = cockpit.params.z;
    let aspect = max(cockpit.params.w, 0.5);
    let uv = in.uv;

    let glass = glass_extent(uv, aspect);
    let aa = max(fwidth(glass), 0.0003);
    let rim = 1.0 - smoothstep(0.0, 0.032, glass);
    let grazing = smoothstep(0.2, 0.47, abs(uv.x - 0.5));
    var color = vec3f(0.065, 0.115, 0.149);
    var alpha = 0.34 * rim + 0.1 * grazing;

    // 2. Damage-driven spiderweb canopy cracks (upper-right & lower-left impact origins).
    if (damage > 0.08) {
        let reach_a = mix(0.14, 0.72, clamp((damage - 0.08) / 0.85, 0.0, 1.0));
        var crack = crack_web(uv, vec2<f32>(0.838, 0.29), aspect, reach_a, 1.3);
        if (damage > 0.38) {
            let reach_b = mix(0.12, 0.58, clamp((damage - 0.38) / 0.62, 0.0, 1.0));
            crack = max(crack, crack_web(uv, vec2<f32>(0.168, 0.65), aspect, reach_b, 4.7));
        }
        let crack_col = mix(vec3<f32>(0.85, 0.91, 0.96), vec3<f32>(1.0, 0.76, 0.44), damage * 0.45);
        color = mix(color, crack_col, crack * 0.88);
        alpha = max(alpha, crack * (0.42 + damage * 0.45));
    }

    // 3. Scanline static glitch bands intensifying at moderate/critical hull loss.
    if (damage > 0.22) {
        let row = floor(uv.y * 96.0);
        let flicker = step(0.92 - damage * 0.16, hash21(vec2<f32>(row, floor(time_sec * 18.0))));
        let glitch_band = flicker * (damage - 0.20) * 0.42;
        let scan_grain = hash21(vec2<f32>(uv.x * 160.0, row + time_sec * 41.0));
        let static_col = mix(vec3<f32>(0.92, 0.64, 0.24), vec3<f32>(0.95, 0.92, 0.88), scan_grain);
        color = mix(color, static_col, clamp(glitch_band, 0.0, 0.65));
        alpha = max(alpha, glitch_band);
    }

    // 4. Overhead amber-gold spark streaks showering downward from the canopy seam.
    if (damage > 0.30) {
        for (var i = 0; i < 4; i = i + 1) {
            let fi = f32(i);
            let cycle = fract(time_sec * (1.35 + fi * 0.29) + fi * 0.37);
            let sx = 0.22 + fi * 0.19 + sin(time_sec * 3.1 + fi * 2.0) * 0.04;
            let sy = 0.136 + cycle * cycle * 0.68;
            let dx = (uv.x - sx) * aspect;
            let dy = uv.y - sy;
            let streak = smoothstep(0.008, 0.001, abs(dx - dy * 0.25))
                * smoothstep(0.065, 0.0, abs(dy))
                * (1.0 - cycle);
            let spark_strength = streak * clamp((damage - 0.25) * 1.4, 0.0, 1.0);
            color += vec3<f32>(1.0, 0.72, 0.22) * spark_strength * 1.4;
            alpha = max(alpha, spark_strength * 0.9);
        }
    }

    // 5. Edge warning vignette (amber at moderate damage, pulsing crimson at critical eject).
    let radial = length((uv - vec2<f32>(0.5, 0.5)) * vec2<f32>(1.15, 1.0));
    let vig = smoothstep(0.42, 0.92, radial);
    let pulse = 0.55 + 0.45 * sin(time_sec * 7.5);
    let warn_strength = vig * (damage * 0.34 + critical * pulse * 0.38);
    let warn_col = mix(vec3<f32>(0.88, 0.42, 0.10), vec3<f32>(0.92, 0.10, 0.08), critical);
    color = mix(color, warn_col, clamp(warn_strength * 1.4, 0.0, 0.85));
    alpha = max(alpha, clamp(warn_strength, 0.0, 0.72));

    // 6. Optics/comms interference when Head socket is destroyed.
    let comms_degraded = cockpit.status_flags.x;
    if (comms_degraded > 0.5) {
        let bar = floor(uv.y * 54.0);
        let static_hit = step(0.84, hash21(vec2<f32>(bar, floor(time_sec * 24.0))));
        let noise = hash21(vec2<f32>(uv.x * 210.0 + time_sec * 13.0, bar));
        let band_alpha = static_hit * 0.28;
        color = mix(color, vec3<f32>(0.95, 0.82, 0.55) * noise, band_alpha);
        alpha = max(alpha, band_alpha);
    }

    // 7. Subtle left-rim steel-blue shimmer when off-hand shield is raised.
    let shield_raised = cockpit.status_flags.y;
    if (shield_raised > 0.5) {
        let shield_rim = smoothstep(0.24, 0.0, uv.x) * (1.0 - abs(uv.y - 0.5) * 1.6);
        let s_alpha = clamp(shield_rim, 0.0, 1.0) * 0.26;
        color = mix(color, vec3<f32>(0.42, 0.78, 0.98), s_alpha);
        alpha = max(alpha, s_alpha);
    }

    // 8. Lower-edge magnetic arc pulse during ~1.5s Field Grafting clamp.
    let graft_p = clamp(cockpit.status_flags.z, 0.0, 1.0);
    if (graft_p > 0.01) {
        let arc_pulse = 0.5 + 0.5 * sin(time_sec * 22.0 + uv.x * 16.0);
        let edge = smoothstep(0.76, 1.0, uv.y) * arc_pulse * 0.34;
        color = mix(color, vec3<f32>(0.36, 0.88, 1.0), edge);
        alpha = max(alpha, edge);
    }

    if (glass < aa) {
        let metal = canopy(uv, aspect, glass, critical * pulse);
        let weight = smoothstep(-aa, aa, glass);
        return vec4f(mix(metal, color, weight), mix(1.0, alpha, weight));
    }
    return vec4<f32>(color, clamp(alpha, 0.0, 0.92));
}
