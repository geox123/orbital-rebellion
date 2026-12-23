struct FrameUniforms {
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    camera_pos_time: vec4<f32>,
    sun_dir_outline: vec4<f32>,
    fog_color_unused: vec4<f32>,
    viewport_unused: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> frame: FrameUniforms;

struct VertexIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
};

struct ToonOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) base_color: vec4<f32>,
};

@vertex
fn vs_toon(in: VertexIn) -> ToonOut {
    var out: ToonOut;
    out.clip_pos = frame.view_proj * vec4<f32>(in.position, 1.0);
    out.world_pos = in.position;
    out.world_normal = normalize(in.normal);
    out.base_color = in.color;
    return out;
}

@fragment
fn fs_toon(in: ToonOut) -> @location(0) vec4<f32> {
    let n = normalize(in.world_normal);
    let sun_dir = normalize(frame.sun_dir_outline.xyz);
    let view_vec = frame.camera_pos_time.xyz - in.world_pos;
    let dist = length(view_vec);
    let v = view_vec / max(dist, 0.001);

    // 3-band stepped toon diffuse lighting for graphic comic clarity.
    let ndl = dot(n, sun_dir);
    var band = 0.40;
    if (ndl > 0.56) {
        band = 1.02;
    } else if (ndl > 0.14) {
        band = 0.72;
    }

    // Cool sky / warm earth hemisphere ambient fill so shadows stay rich and readable.
    let hemi_t = clamp(n.y * 0.5 + 0.5, 0.0, 1.0);
    let ambient = mix(vec3<f32>(0.24, 0.19, 0.18), vec3<f32>(0.34, 0.39, 0.48), hemi_t);
    let sun_tint = vec3<f32>(1.04, 0.94, 0.78);

    // Crisp rim highlight separating foreground silhouettes from the sky and walls.
    let fresnel = pow(1.0 - max(dot(n, v), 0.0), 3.2);
    let rim = step(0.58, fresnel) * max(dot(n, sun_dir) * 0.5 + 0.5, 0.15);

    var color = in.base_color.rgb * (ambient * 0.52 + sun_tint * band * 0.78);
    color += vec3<f32>(1.0, 0.85, 0.58) * rim * 0.16;

    // Gentle distance horizon haze blending far walls toward the autumn sky.
    let fog_t = clamp((dist - 22.0) / 68.0, 0.0, 0.48);
    color = mix(color, frame.fog_color_unused.rgb, fog_t);

    return vec4<f32>(color, in.base_color.a);
}

@vertex
fn vs_outline(in: VertexIn) -> @builtin(position) vec4<f32> {
    let base_width = frame.sun_dir_outline.w;
    let dist = length(frame.camera_pos_time.xyz - in.position);
    // Distance-scaled extrusion clamped so outlines stay sharp close-up and visible afar.
    let extrude = clamp(base_width * (0.65 + dist * 0.032), 0.012, 0.075);
    let expanded = in.position + normalize(in.normal) * extrude;
    return frame.view_proj * vec4<f32>(expanded, 1.0);
}

@fragment
fn fs_outline() -> @location(0) vec4<f32> {
    // Deep warm-charcoal ink matching graphic comic line art (never harsh pure black).
    return vec4<f32>(0.09, 0.075, 0.10, 1.0);
}
