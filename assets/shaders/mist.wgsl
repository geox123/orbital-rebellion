// One invocation integrates a column, from the lens to the far shadow fade.
// This is the prefix shared by the surface and sky uniforms.
struct Camera {
    view_proj: mat4x4f,
    inv_view_proj: mat4x4f,
    camera_pos_time: vec4f,
    sun_dir_reflect: vec4f,
    fog_color: vec4f,
    lighting: vec4f,
    mist: vec4f,
    shadows: array<mat4x4f, 2>,
    fires: array<vec4f,10>,
    beacon: vec4f,
    beam: vec4f,
};
@group(0) @binding(0) var<uniform> frame: Camera;
@group(0) @binding(1) var near_depth: texture_depth_2d;
@group(0) @binding(2) var far_depth: texture_depth_2d;
@group(0) @binding(3) var shadow_sampler: sampler_comparison;
@group(0) @binding(4) var moisture: texture_3d<f32>;
@group(0) @binding(5) var repeat_linear: sampler;
@group(0) @binding(6) var field: texture_storage_3d<rgba16float, write>;

fn exposure(p:vec3f, d:f32) -> f32 {
    var light = 1.;
    if d > 27. {
        let q = frame.shadows[1]*vec4f(p,1.);
        let uv = q.xy*vec2f(0.5,-0.5)+0.5;
        let far = textureSampleCompareLevel(far_depth,shadow_sampler,uv,q.z-0.00046);
        light = mix(far,1.,smoothstep(104.,132.,d));
    }
    if d < 31. {
        let q = frame.shadows[0]*vec4f(p,1.);
        let uv = q.xy*vec2f(0.5,-0.5)+0.5;
        let near = textureSampleCompareLevel(near_depth,shadow_sampler,uv,q.z-0.00016);
        light = mix(near,light,smoothstep(27.,31.,d));
    }
    return light;
}

// The two lighthouse beams point in opposite directions
// and both dip toward the water. The widening core spans several columns.
fn lighthouse(p:vec3f, dir:vec3f) -> f32 {
    if frame.beacon.w <= 0. { return 0.; }
    let offset = p-frame.beacon.xyz;
    let side = select(-1.,1.,dot(offset.xz,frame.beam.xz)>=0.);
    let axis = frame.beam.xyz*vec3f(side,1.,side);
    let depth = dot(offset,axis);
    if depth<=0. || depth>=frame.beacon.w { return 0.; }
    let lateral = offset-axis*depth;
    let radius = 1.65+0.095*depth;
    let core = exp(-2.*dot(lateral,lateral)/(radius*radius));
    let facing = pow(saturate(-dot(dir,axis)),6.);
    return core*(1.-smoothstep(36.,frame.beacon.w,depth))*(1.+1.7*facing);
}

fn firelight(p:vec3f) -> vec3f {
    var heat = 0.;
    for(var i=0u;i<10u;i++) {
        let fire = frame.fires[i];
        if fire.w<=0. { break; }
        let delta = fire.xyz-p;
        let d2 = dot(delta,delta)/(fire.w*fire.w);
        let edge = saturate(1.-d2/60.);
        heat += edge*edge/(1.+d2);
    }
    return vec3f(6.4,1.73,0.25)*heat;
}

@compute @workgroup_size(8,8,1)
fn integrate(@builtin(global_invocation_id) id: vec3u) {
    let size = textureDimensions(field);
    if any(id.xy >= size.xy) { return; }
    let uv = (vec2f(id.xy)+0.5)/vec2f(size.xy);
    let eye = frame.camera_pos_time.xyz;
    let point = frame.inv_view_proj*vec4f(uv*vec2f(2.,-2.)+vec2f(-1.,1.),0.5,1.);
    let dir = normalize(point.xyz/point.w-eye);
    let t = frame.camera_pos_time.w;
    let coast = frame.mist.w < -1.;
    let storm = saturate(frame.fog_color.w);
    let wind = select(vec2f(2.9,1.4),vec2f(5.7,3.3),coast);
    let travel = (t*wind + vec2f(0.93,0.44)*((1.-cos(1.63*t))/1.63))*0.48;
    let ultra = frame.lighting.y > 2.5;
    let alignment = dot(dir,frame.sun_dir_reflect.xyz);
    // Forward scattering relative to the peak of a Henyey-Greenstein lobe.
    let g = 0.53;
    let phase = pow((1.-g)*(1.-g)/(1.+g*g-2.*g*alignment),1.5);
    let ambient = frame.fog_color.rgb*vec3f(0.52,0.67,0.82);
    let sunlight = vec3f(1.,0.78,0.48)*(0.24+0.91*phase)*(1.-storm);
    var sum = vec3f(0.);
    var transmission = 1.;
    var start = 0.;
    // Slice zero is empty. The inverse square-root lookup in the forward
    // shader places a sample on each slice centre, including both endpoints.
    textureStore(field,vec3u(id.xy,0u),vec4f(sum,transmission));
    for (var z=1u; z<size.z; z++) {
        let fraction = f32(z)/f32(size.z-1u);
        let end = frame.mist.z*fraction*fraction;
        let d = (start+end)*0.5;
        let p = eye+dir*d;
        let length_m = end-start;
        start = end;
        // The sea sits below the paved terrace. Allow spindrift to build
        // at sea level while leaving the ramparts exposed.
        let height = max(0.,p.y-frame.mist.w);
        let humidity = exp(-height*select(0.34,0.22,coast));
        let pos = vec3f(p.x-travel.x, p.y, p.z-travel.y);
        let coord = pos*vec3f(1./104.,1./21.,1./104.);
        var cloud = textureSampleLevel(moisture,repeat_linear,coord,0.).r;
        if ultra {
            let detail = textureSampleLevel(moisture,repeat_linear,coord*2.36+vec3f(0.41,-0.013*t,0.2),0.).r;
            cloud += 0.32*(detail-0.5);
        }
        let bank = smoothstep(0.35,0.73,cloud);
        let layer = humidity*bank;
        let density = 0.00225+0.0013*humidity+select(0.017,0.021,coast)*layer;
        let ceiling = mix(1.,0.13,smoothstep(10.,34.,height));
        let sigma = density*ceiling*(1.+0.73*storm)*smoothstep(3.,12.,d);
        let through = exp(-sigma*length_m);
        var sun = exposure(p,d);
        if ultra {
            let delta = 0.29*length_m;
            sun = 0.5*sun + 0.25*(exposure(p-dir*delta,d-delta)+exposure(p+dir*delta,d+delta));
        }
        let shaft = vec3f(0.028,0.021,0.011)*lighthouse(p,dir)*(0.76+0.49*bank);
        let source = ambient+sunlight*sun*(0.86+0.49*bank)+firelight(p);
        // A depth-tested slice carries the sweep beyond the last cells.
        let near_beam = 1.-smoothstep(frame.mist.z-12.,frame.mist.z,d);
        sum += transmission*length_m*shaft*near_beam;
        sum += transmission*(1.-through)*source;
        transmission *= through;
        textureStore(field,vec3u(id.xy,z),vec4f(sum,transmission));
    }
}
