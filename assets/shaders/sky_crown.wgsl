struct FrameUniforms {
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    camera_pos_time: vec4<f32>,
    sun_dir_reflect: vec4<f32>,
    fog_color: vec4<f32>,
    lighting: vec4f,
    mist: vec4f,
};

@group(0) @binding(0)
var<uniform> frame: FrameUniforms;

@group(1) @binding(2) var sky_sampler: sampler;
@group(1) @binding(8) var clouds: texture_2d<f32>;
@group(1) @binding(12) var air_grid: texture_3d<f32>;
@group(1) @binding(13) var air_sampler: sampler;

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
    let sun_dir = normalize(frame.sun_dir_reflect.xyz);

    // Slowly advect the cloud deck above the fixed horizon.
    let elev = dir.y;
    let angle = atan2(dir.x,-dir.z);
    let uv = vec2f(angle * 0.15915494 + time*0.00058, 0.5-asin(clamp(elev,0.003,1.0))*0.31830989);
    let rgb = textureSampleLevel(clouds,sky_sampler,uv,0.0).rgb;
    let ceiling = rgb * rgb * 16.0;
    let value = dot(ceiling,vec3f(0.2126,0.7152,0.0722));
    let haze = vec3f(0.43,0.515,0.63);
    let overcast = mix(ceiling,vec3f(value),0.39)*vec3f(0.68,0.82,1.0);
    let cloud = overcast * (0.69+0.52*smoothstep(0.16,1.24,value));
    let alignment = saturate(dot(dir,sun_dir));
    let halo = pow(alignment,12.);
    let opening = smoothstep(0.13,1.11,value);
    var sky = mix(haze,cloud,smoothstep(-0.04,0.30,dir.y));
    sky += vec3f(0.61,0.39,0.19)*halo*(0.36+0.64*opening);
    sky += vec3f(2.37,1.86,1.24)*pow(alignment,253.0)*opening;
    sky += vec3f(0.125,0.081,0.046)*pow(alignment,3.)*(1.-smoothstep(0.08,0.54,elev));

    // Two parallel rails joined by gilded trusses and towers, lost in low cloud.
    let ring = dot(dir,normalize(vec3f(0.27,0.83,0.48)));
    let span = angle*14.005635;
    let rib = abs(fract(span)-0.5);
    let truss = abs(abs(ring)-0.066*rib);
    let rail = 1.0-smoothstep(0.0015,0.004,abs(abs(ring)-0.034));
    let web = (1.0-smoothstep(0.0005,0.0020,truss))*(1.0-smoothstep(0.033,0.034,abs(ring)));
    let tower = step(0.86, hash12(vec2f(floor(span*6.0),0.5))) * (1.0-smoothstep(0.022,0.025,abs(ring)));
    let haze_factor = smoothstep(0.045,0.33,dir.y) * (1.0-smoothstep(0.20,1.4,value)*0.85);
    let girders = max(max(rail,web),tower);
    sky = mix(sky,vec3f(0.29,0.27,0.24),girders*haze_factor*0.53);
    let glint = pow(max(0.0,cos(span*6.28318)),16.0);
    sky += vec3f(0.56,0.40,0.22)*rail*glint*haze_factor;
    if elev < 0.0 { sky = mix(haze,vec3f(0.21,0.25,0.29),smoothstep(0.0,0.09,-elev)); }

    // Coastal Star-Fort climax storm sky + descending Orbital Crown flagship reactor overhead.
    let storm_factor = clamp(frame.fog_color.w, 0.0, 2.0);
    if (storm_factor > 0.01) {
        let storm_t = clamp(storm_factor, 0.0, 1.0);
        let flash = max(storm_factor - 1.15, 0.0);
        let lightning = pow(max(sin(time * 3.7) * sin(time * 9.3), 0.0), 16.0) * 0.55;
        let storm_zenith = vec3<f32>(0.05, 0.07, 0.12);
        let storm_horizon = vec3<f32>(0.32, 0.14, 0.09);
        var storm_sky = mix(storm_zenith, storm_horizon, pow(1.0 - clamp(elev, 0.0, 1.0), 2.0));
        storm_sky += vec3<f32>(0.55, 0.70, 0.95) * lightning;

        // Colossal descending Orbital Crown flagship dreadnought hull overhead.
        if (dir.y > 0.52) {
            let hull_mask = smoothstep(0.52, 0.62, dir.y);
            let radial = length(dir.xz);
            let rib = smoothstep(0.75, 0.96, abs(sin(atan2(dir.x, dir.z) * 14.0)));
            let hull_col = mix(vec3<f32>(0.08, 0.09, 0.12), vec3<f32>(0.28, 0.24, 0.18), rib * 0.55);
            storm_sky = mix(storm_sky, hull_col, hull_mask * 0.92);

            // Exposed blazing golden-crimson ventral reactor core directly at zenith (dir.y -> 1.0).
            let core_glow = exp(-pow(radial / 0.16, 2.0));
            let core_hot = exp(-pow(radial / 0.055, 2.0));
            let reactor_tint = mix(vec3<f32>(1.0, 0.36, 0.18), vec3<f32>(1.0, 0.92, 0.64), core_hot);
            let impact_boost = mix(reactor_tint, vec3<f32>(0.65, 0.88, 1.0), clamp(flash * 0.8, 0.0, 0.7));
            storm_sky += impact_boost * (core_glow * 1.15 + flash * 1.8 * core_glow);
        }
        sky = mix(sky, storm_sky, storm_t);
    }

    // Continue the air at the skyline without veiling the overhead Ring.
    if frame.mist.z>0. {
        let uvw = vec3f(in.clip_pos.xy*frame.mist.xy,1.);
        let air = textureSampleLevel(air_grid,air_sampler,uvw,0.);
        sky = air.rgb+air.a*sky;
    }
    return vec4<f32>(sky, 1.0);
}
