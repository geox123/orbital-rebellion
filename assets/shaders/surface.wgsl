// Materials are resolved at upload from glTF names. The two armor atlases
// remain bound across every draw, including Field Grafting and debris.
struct PulseLight { origin_radius: vec4f, radiance: vec4f };
struct FrameUniforms {
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    camera_pos_time: vec4<f32>,
    sun_dir_reflect: vec4<f32>,
    fog_color: vec4<f32>,
    lighting: vec4<f32>,
    mist: vec4f,
    shadows: array<mat4x4<f32>, 2>,
    fires: array<vec4f,10>,
    beacon: vec4f,
    beam: vec4f,
    lights: array<PulseLight,8>,
    contacts: array<vec4f,8>,
    weather: vec4f,
    lamps: array<vec4f,8>,
    soles: array<vec4f,32>,
    sky_sh: array<vec4f,9>,
    sconces: array<vec4f,12>,
    ultra: vec4f,
    volume: vec4f,
    // World XZ, seconds since entry, signed strength (negative on paving).
    impacts: array<vec4f,12>,
};
struct ObjectUniforms {
    model: mat4x4<f32>,
    tint: vec4<f32>,
    gait: vec4f,
    joints: array<mat4x4f, 56>,
};

@group(0) @binding(0) var<uniform> frame: FrameUniforms;
@group(1) @binding(0) var<uniform> object: ObjectUniforms;
@group(2) @binding(0) var militia: texture_2d<f32>;
@group(2) @binding(1) var crown: texture_2d<f32>;
@group(2) @binding(2) var metal_sampler: sampler;
@group(2) @binding(3) var near_depth: texture_depth_2d;
@group(2) @binding(4) var far_depth: texture_depth_2d;
@group(2) @binding(5) var shadow_sampler: sampler_comparison;

@group(2) @binding(6) var tiles: texture_2d_array<f32>;
@group(2) @binding(7) var tile_normals: texture_2d_array<f32>;
@group(2) @binding(8) var sky: texture_2d<f32>;
@group(2) @binding(9) var field_coat: texture_2d<f32>;
@group(2) @binding(10) var flight_suit: texture_2d<f32>;
@group(2) @binding(11) var chassis: texture_2d_array<f32>;
@group(2) @binding(12) var air_grid: texture_3d<f32>;
@group(2) @binding(13) var air_sampler: sampler;
@group(2) @binding(14) var air_noise: texture_3d<f32>;

@group(3) @binding(0) var mirror: texture_2d<f32>;
@group(3) @binding(1) var radiance: texture_3d<f32>;
@group(3) @binding(2) var volume_sampler: sampler;
@group(3) @binding(4) var mirror_sampler: sampler;

struct VertexIn {
    @location(0) position: vec3f,
    @location(1) normal: vec3f,
    @location(2) color: vec4f,
    @location(3) outline_normal: vec3f,
    @location(4) uv: vec2f,
    @location(5) material: u32,
};
struct SurfaceOut {
    @builtin(position) clip_pos: vec4f,
    @location(0) world_pos: vec3f,
    @location(1) world_normal: vec3f,
    @location(2) base_color: vec4f,
    @location(3) uv: vec2f,
    @location(4) @interpolate(flat) material: u32,
    @location(5) optic: vec2f,
};

// Height and exact horizontal gradient for each component. Vertex displacement
// and shading use the same phases. Smaller capillary waves live in the fragment.
fn swell(q: vec2f, t: f32, k: vec2f, omega: f32, amp: f32) -> vec3f {
    let phase = dot(q,k) - t*omega;
    return vec3f(sin(phase), k*cos(phase))*amp;
}

fn water_motion(q: vec2f, t: f32, sea: bool) -> vec3f {
    if sea {
        return swell(q,t,vec2f(0.19,0.36),1.96,0.38)
             + swell(q,t,vec2f(-0.26,0.53),2.41,0.21)
             + swell(q,t,vec2f(0.72,0.28),2.77,0.098)
             + swell(q,t,vec2f(0.33,1.26),3.44,0.046);
    }
    let current = q + vec2f(0.0, t * 0.92);
    let fade = 1.0 - smoothstep(3.8,5.6,abs(q.x));
    return (swell(current,t,vec2f(1.4,2.63),1.57,0.018)
          + swell(current,t,vec2f(-2.51,1.46),1.92,0.011)
          + swell(current,t,vec2f(1.21,-4.8),2.11,0.007))*fade;
}

fn world_point(in: VertexIn) -> vec3f {
    var p = (object.model * posed(in,vec4f(in.position, 1))).xyz;
    if in.material == 9u && p.y < 0.0 {
        p.y += water_motion(in.uv, frame.camera_pos_time.w, p.y < -1.0).x;
    }
    return wind_position(in, p);
}

@vertex
fn vs_surface(in: VertexIn) -> SurfaceOut {
    var out: SurfaceOut;
    out.world_pos = world_point(in);
    out.clip_pos = frame.view_proj * vec4f(out.world_pos, 1);
    out.world_normal = (object.model * posed(in,vec4f(in.normal,0))).xyz;
    out.base_color = vertex_tint(in) * object.tint;
    out.optic = vertex_tint(in).xy;
    if in.material>=30u && in.material<38u {
        let m = in.color.b;
        out.base_color = vec4f(max(m,0.),max(-m,0.),1.,in.color.a) * object.tint;
    }
    out.material = in.material;
    out.uv = in.uv;
    if in.material == 10u {
        // Project before the wind transform. The holes move with the leaves.
        let q = in.position;
        out.uv = vec2f(q.x-0.57*q.z,q.y+0.48*q.z+0.17*q.x);
    }
    return out;
}

struct ShadowOut {
    @builtin(position) clip: vec4f,
    @location(0) leaf: vec2f,
    @location(1) @interpolate(flat) material: u32,
};

@vertex
fn vs_shadow(in: VertexIn) -> ShadowOut {
    var out: ShadowOut;
    let q = in.position;
    out.leaf = vec2f(q.x-0.57*q.z,q.y+0.48*q.z+0.17*q.x);
    out.material = in.material;
    out.clip = frame.view_proj * vec4f(world_point(in),1);
    if in.material==9u { out.clip = vec4f(0,0,2,1); }
    return out;
}

// Use the same rest-space leaf pattern in both views. Very small gaps
// merge in the distant cascade, preventing a stippled moving shadow.
@fragment
fn fs_shadow(in: ShadowOut) {
    let area = max(length(dpdx(in.leaf)),length(dpdy(in.leaf)));
    if in.material==10u && leaf_mask(in.leaf,area)<0. { discard; }
}

fn leaf_mask(coord:vec2f, area:f32) -> f32 {
    let fine = 1.-smoothstep(0.017,0.093,area);
    return mix(0.50,noise(coord*11.9),fine)*0.64+noise(coord*3.2)*0.36 - (0.402+0.05*fine);
}

fn hash(p: vec2f) -> f32 {
    var h = fract(vec3f(p.xyx) * vec3f(0.1031, 0.1030, 0.0973));
    h += dot(h, h.yzx + 33.33);
    return fract((h.x + h.y) * h.z);
}

fn noise(p: vec2f) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f*f*(3.0 - 2.0*f);
    return mix(mix(hash(i),hash(i + vec2f(1,0)),u.x),
               mix(hash(i + vec2f(0,1)),hash(i + vec2f(1,1)),u.x),u.y);
}

// A quadratic filter hands a blocker to the next texel with zero weight
// at the boundary. The three weights sum to one on each axis.
fn blocker_weights(t:f32) -> vec3f {
    return vec3f(0.5*(1.-t)*(1.-t),0.5+t*(1.-t),0.5*t*t);
}

fn filtered_penumbra(uv:vec2f, depth:f32, pitch:f32, gradient:vec2f) -> f32 {
    let pos = uv*vec2f(textureDimensions(near_depth));
    let fraction = fract(pos);
    let wx = blocker_weights(fraction.x);
    let wy = blocker_weights(fraction.y);
    var total = 0.;
    var weight = 0.;
    for (var y=0; y<3; y++) {
        for (var x=0; x<3; x++) {
            let offset = vec2i(x,y)-1;
            let blocker = textureLoad(near_depth,vec2i(pos)+offset,0);
            // Compare at the blocker texel center, including on sloped paving.
            let delta = vec2f(offset)+0.5-fraction;
            let gap = (depth+dot(gradient,delta)-blocker)*419.-0.065;
            let w = wx[x]*wy[y]*smoothstep(0.,0.23,gap);
            weight += w;
            total += w*min(gap,5.);
        }
    }
    let separation = total/(weight+0.17);
    return 0.52+min(1.88,separation*0.027/pitch);
}

// Approximate a directional area light. The orthographic cascades cover
// 419 m in depth. Near receivers get a narrow kernel, while shadows cast
// from the eaves spread as they travel down the street.
fn near_penumbra(uv:vec2f, depth:f32, pitch:f32) -> f32 {
    let pixel = vec2i(uv*vec2f(textureDimensions(near_depth)));
    let blockers = vec4f(
        textureLoad(near_depth,pixel+vec2i(-1,-1),0),
        textureLoad(near_depth,pixel+vec2i( 1,-1),0),
        textureLoad(near_depth,pixel+vec2i(-1, 1),0),
        textureLoad(near_depth,pixel+vec2i( 1, 1),0));
    let gap = max(vec4f(0.),(depth-blockers)*419.-0.065);
    // A soft gate gives thin rails partial weight as the edge crosses.
    let w = smoothstep(vec4f(0.),vec4f(0.23),gap);
    let separation = dot(w,min(gap,vec4f(5.)))/(dot(w,vec4f(1.))+0.68);
    return 0.52+min(1.88,separation*0.027/pitch);
}

fn shadow_at(p: vec3f, n: vec3f, i: u32, view_distance:f32) -> f32 {
    let radius = select(select(32.,14.,frame.lighting.x>0.5),135.,i==1u);
    let texel = 1./select(f32(textureDimensions(near_depth).x),f32(textureDimensions(far_depth).x),i==1u);
    let pitch = 2.*radius*texel;
    let cosine = clamp(dot(n,frame.sun_dir_reflect.xyz),0.,1.);
    let lift = pitch*(0.19+0.57*sqrt(1.-cosine*cosine));
    let l = (frame.shadows[i] * vec4f(p+n*lift, 1)).xyz;
    let uv = l.xy * vec2f(0.5,-0.5) + 0.5;
    let depth = l.z - (0.14+0.18*(1.-cosine))*pitch/419.;
    if i==1u {
        let t = texel*0.54;
        return 0.25*(textureSampleCompareLevel(far_depth,shadow_sampler,uv+vec2f(t,t),depth)
                    +textureSampleCompareLevel(far_depth,shadow_sampler,uv-vec2f(t,t),depth)
                    +textureSampleCompareLevel(far_depth,shadow_sampler,uv+vec2f(t,-t),depth)
                    +textureSampleCompareLevel(far_depth,shadow_sampler,uv-vec2f(t,-t),depth));
    }
    if frame.lighting.y<1.5 || view_distance>=22. {
        let s = vec2f(0.72*texel);
        return 0.25*(textureSampleCompareLevel(near_depth,shadow_sampler,uv+s,depth)
                    +textureSampleCompareLevel(near_depth,shadow_sampler,uv-s,depth)
                    +textureSampleCompareLevel(near_depth,shadow_sampler,uv+vec2f(s.x,-s.y),depth)
                    +textureSampleCompareLevel(near_depth,shadow_sampler,uv+vec2f(-s.x,s.y),depth));
    }
    let transition = smoothstep(16.,22.,view_distance);
    // Receiver-plane correction. NDC Y runs opposite to texture V.
    let slope = (frame.shadows[0]*vec4f(n,0.)).xy*vec2f(1.,-1.)*radius;
    let gradient = slope*(pitch/(419.*max(cosine,0.24)));
    var penumbra:f32;
    if frame.lighting.y>2.5 {
        penumbra = filtered_penumbra(uv,depth,pitch,gradient);
    } else {
        penumbra = near_penumbra(uv,depth,pitch);
    }
    let r = mix(penumbra,0.72,transition);
    let dz = gradient*r*(1.-transition);
    let a = vec2f(texel*r,0.);
    let b = a.yx;
    let center = textureSampleCompareLevel(near_depth,shadow_sampler,uv,depth);
    let cross4 = textureSampleCompareLevel(near_depth,shadow_sampler,uv+a,depth+dz.x)
               + textureSampleCompareLevel(near_depth,shadow_sampler,uv-a,depth-dz.x)
               + textureSampleCompareLevel(near_depth,shadow_sampler,uv+b,depth+dz.y)
               + textureSampleCompareLevel(near_depth,shadow_sampler,uv-b,depth-dz.y);
    let corners = textureSampleCompareLevel(near_depth,shadow_sampler,uv+a+b,depth+dz.x+dz.y)
                + textureSampleCompareLevel(near_depth,shadow_sampler,uv-a+b,depth-dz.x+dz.y)
                + textureSampleCompareLevel(near_depth,shadow_sampler,uv-a-b,depth-dz.x-dz.y)
                + textureSampleCompareLevel(near_depth,shadow_sampler,uv+a-b,depth+dz.x-dz.y);
    return mix((center*3.+cross4*2.+corners)/15.,corners*0.25,transition);
}

// Both views share shadow maps centered on the physical camera. Keep
// reflected distance for optics, but select the same cascade and filter.
fn shadow_eye() -> vec3f {
    var eye = frame.camera_pos_time.xyz;
    if frame.ultra.z>0.5 { eye.y = 2.*frame.weather.y-eye.y; }
    return eye;
}

fn visibility(p: vec3f,n: vec3f,ray_length: f32) -> f32 {
    var dist = ray_length;
    if frame.ultra.z>0.5 { dist = distance(p,shadow_eye()); }
    if frame.lighting.y < 0.5 || dist < 0.57 { return 1.0; }
    let indoors = frame.lighting.x > 0.5;
    let d = select(dist,length(p-vec3f(0,3,0)),indoors);
    let edge = select(31.0,13.0,indoors);
    var far = 1.0;
    if frame.lighting.y > 1.5 && d > edge-4.0 && d < 132.0 {
        far = mix(shadow_at(p,n,1u,dist),1.0,smoothstep(104.0,132.0,d));
    }
    if d >= edge { return far; }
    let near = mix(shadow_at(p,n,0u,dist),far,smoothstep(edge-4.0,edge,d));
    return mix(1.0,near,smoothstep(0.57,1.42,dist));
}

// Rotate the diffuse lobe at the same rate as the panorama in sky_crown.
// The SH coefficients already include the clamped cosine kernel.
fn cloud_irradiance(n:vec3f, time:f32) -> vec3f {
    let angle = time*0.0036442475;
    let cs = vec2f(cos(angle),sin(angle));
    let x = dot(n.xz,cs*vec2f(1.,-1.));
    let y = n.y;
    let z = dot(n.zx,cs);
    let value = frame.sky_sh[0]+frame.sky_sh[1]*x+frame.sky_sh[2]*y+frame.sky_sh[3]*z
        +frame.sky_sh[4]*(x*y)+frame.sky_sh[5]*(y*z)+frame.sky_sh[6]*(z*x)
        +frame.sky_sh[7]*(3.*y*y-1.)+frame.sky_sh[8]*(x*x-z*z);
    return max(vec3f(0.02),value.rgb);
}

// A soft capsule around each sole. Use the interpolated height along the
// foot so the leading edge makes contact before the heel during a stride.
fn sole_shade(p:vec3f, heel:vec4f, toe:vec4f) -> f32 {
    let axis = toe.xyz-heel.xyz;
    let u = saturate(dot(p.xz-heel.xz,axis.xz)/max(dot(axis.xz,axis.xz),0.0001));
    let delta = heel.xyz+u*axis-p;
    let lift = max(0.,delta.y);
    let width = heel.w*1.29+0.09+0.68*lift;
    let r2 = dot(delta.xz,delta.xz)/(width*width);
    let seated = smoothstep(-0.36,-0.045,delta.y)*(1.-smoothstep(0.,0.79,lift));
    return seated*(1.-smoothstep(0.12,1.88,r2));
}

fn sky_light(r: vec3f, rough: f32) -> vec3f {
    let uv = vec2f(atan2(r.x,-r.z)*0.15915494 + frame.camera_pos_time.w*0.00058, 0.5-asin(clamp(r.y,0.001,1.0))*0.31830989);
    let s = textureSampleLevel(sky,metal_sampler,uv,clamp(rough*10.0-0.65,0.0,6.0)).rgb;
    let cloud = s*s*16.0;
    let value = dot(cloud,vec3f(0.2126,0.7152,0.0722));
    let tinted = mix(cloud,vec3f(value),0.39)*vec3f(0.68,0.82,1.0);
    let deck = tinted*(0.69+0.52*smoothstep(0.16,1.24,value));
    let sun = saturate(dot(r,normalize(frame.sun_dir_reflect.xyz)));
    let opening = smoothstep(0.18,1.05,value);
    let halo = vec3f(0.61,0.39,0.19)*pow(sun,11.)*(0.36+0.64*opening);
    let horizon = mix(vec3f(0.31,0.375,0.462),deck,smoothstep(0.01,0.32,r.y));
    let storm = saturate(frame.fog_color.w);
    let above = mix(horizon+halo,deck*vec3f(0.17,0.21,0.3)+frame.fog_color.rgb*0.52,storm);
    return mix(vec3f(0.052,0.049,0.046), above, smoothstep(-0.19,0.035,r.y));
}

fn luminance(rgb: vec3f) -> f32 { return dot(rgb,vec3f(0.2126,0.7152,0.0722)); }

// Energy-preserving Oren–Nayar (Portsmouth, Kutz & Hill, JCGT 2025).
// Work with the fraction lost on the first bounce. Using the complementary
// form avoids subtracting almost equal albedos on smooth wet surfaces.
fn diffuse_loss(mu: vec2f, slope: f32) -> vec2f {
    let u = 1.-mu;
    let g = u*(0.05710853+u*(0.49188187+u*(0.071443*u-0.33218144)));
    return max(vec2f(0.),0.28779341-g)*slope;
}

// The scene's irradiance is normalized so a Lambert surface returns its
// albedo. Fold the incident cosine into both lobes, including at grazing.
fn porous_light(rgb:vec3f, rough:f32, nl:f32, nv:f32, lv:f32, sky:vec3f, sun:vec3f) -> vec3f {
    let pigment = saturate(rgb);
    let scale = 1./(1.+0.28779341*rough);
    let slope = rough*scale;
    let loss = diffuse_loss(vec2f(nl,nv),slope);
    let mean = 0.2153052*slope;
    let bounce = pigment*pigment*(1.-mean)/(1.-pigment*mean);
    let tangent = lv-nl*nv;
    let ratio = nl/max(0.00001,max(nl,nv));
    let angular = min(tangent,0.)*nl+max(tangent,0.)*ratio;
    let direct = pigment*(scale*nl+slope*angular)+bounce*(nl*loss.x*loss.y/max(mean,0.00001));
    let ambient = mix(pigment,bounce,loss.y);
    return ambient*sky+direct*sun;
}

fn rain_ring(q: vec2f, t: f32) -> vec2f {
    let cell = floor(q);
    let seed = hash(cell);
    let age = fract(seed + t);
    let d = fract(q) - 0.5 + (vec2f(hash(cell+18.7),hash(cell-31.1))-0.5)*0.23;
    let r = length(d);
    let crest = r - age * 0.35;
    let envelope = (1.0-age)*smoothstep(0.0,0.08,age)*exp(-abs(crest)*24.0);
    return d * (envelope * sin(crest*84.0) / (r + 0.015));
}

fn rain_slope(p: vec2f,t: f32,dist: f32) -> vec3f {
    if frame.weather.z<0.5 || dist>19.0 { return vec3f(0); }
    var wave = rain_ring(p*2.31,t*1.43);
    if frame.weather.z > 1.5 {
        let rotated = vec2f(p.x*0.8-p.y*0.6,p.y*0.8+p.x*0.6);
        let g = rain_ring(rotated*3.25+vec2f(0.32,0.68),t*1.62);
        wave += vec2f(g.x*0.8+g.y*0.6,g.y*0.8-g.x*0.6)*0.81;
    }
    return vec3f(wave.x,0,wave.y)*(0.102*(1.0-smoothstep(4.0,19.0,dist)));
}

// Differentiate a travelling, Gaussian-windowed cosine in metres. The packet
// dies behind the crest and the last ripple expires even on a planted foot.
fn impact_slope(p:vec2f, footprint:f32, puddle:bool) -> vec3f {
    if frame.impacts[0].w == 0. || footprint >= 0.175 { return vec3f(0.); }
    let speed = select(2.75,1.92,puddle);
    let k = select(10.5,15.5,puddle);
    let width = select(4.8,10.0,puddle);
    let lifetime = select(1.68,1.10,puddle);
    let resolved = 1.-smoothstep(0.045,select(0.175,0.125,puddle),footprint);
    var result = vec2f(0);
    for(var i=0u; i<12u; i++){
        let hit = frame.impacts[i];
        if hit.w == 0. { break; }
        if (hit.w < 0.) != puddle { continue; }
        let delta = p-hit.xy;
        let radius = 0.29 + hit.z*speed;
        let d2 = dot(delta,delta);
        if d2 > (radius+1.1)*(radius+1.1) { continue; }
        let r = sqrt(d2+0.004);
        let x = r-radius;
        if abs(x)>1.1 { continue; }
        let fade = smoothstep(0.,0.04,hit.z)*(1.-smoothstep(0.,lifetime,hit.z));
        let amplitude = abs(hit.w)*fade*exp(-width*x*x)/(1.+0.48*hit.z);
        let derivative = k*sin(k*x) + 2.*width*x*cos(k*x);
        result -= delta * (amplitude * derivative / r);
    }
    return vec3f(result.x,0,result.y)*(resolved*select(0.024,0.014,puddle));
}

// The six slabs store radiance leaving along +/- X,Y,Z. Our cones point
// toward the source so sample the opposite face of each axis. Squared
// direction cosines form a smooth partition of unity, including on edges.
const FIELD_SIZE=vec3f(128.,64.,128.);
fn field_sample(q:vec3f,dir:vec3f,lod:f32)->vec4f{
    let uvw=q/FIELD_SIZE;
    let start=(16.+fract(uvw.x)*128.)/160.;
    let odd=step(vec3f(0.),dir);
    let x=(vec3f(0.,2.,4.)+odd+start)/6.;
    let weight=dir*dir;
    var total=vec4f(0.);
    if weight.x>0.001 { total+=textureSampleLevel(radiance,volume_sampler,vec3f(x.x,uvw.yz),lod)*weight.x; }
    if weight.y>0.001 { total+=textureSampleLevel(radiance,volume_sampler,vec3f(x.y,uvw.yz),lod)*weight.y; }
    if weight.z>0.001 { total+=textureSampleLevel(radiance,volume_sampler,vec3f(x.z,uvw.yz),lod)*weight.z; }
    return total;
}

// Radiance is stored premultiplied by coverage. Trace inside the moving
// bounds, but address the periodic volume in absolute world coordinates.
// Keeping this transform independent of the eye also works in the mirror.
fn cone(p:vec3f, dir:vec3f, aperture:f32, steps:u32) -> vec4f {
    let dim=FIELD_SIZE;
    let origin=p*frame.volume.w;
    var light=vec4f(0.);
    var t=0.88;
    for(var i=0u;i<steps;i++){
        let q=origin+dir*t;
        let local=q-frame.volume.xyz;
        let margin=min(local,dim-local);
        let border=min(margin.x,min(margin.y,margin.z));
        let diameter=clamp(t*aperture,1.,16.);
        // Never leak through the opposite face of the wrapping grid, even
        // at fractional mip levels. Fade to sky before the filter footprint.
        if border<diameter*0.85 || t>51. || light.a>0.975 {break;}
        let lod=log2(diameter);
        let footprint=min(diameter*1.29,16.);
        let edge=smoothstep(0.86*footprint,1.55*footprint+2.,border);
        let sample=field_sample(q,dir,lod);
        let coverage=edge*(1.-smoothstep(34.,51.,t));
        light+=sample*((1.-light.a)*coverage);
        t+=max(0.94,diameter*0.84);
    }
    return light;
}

// One central lobe and four oblique lobes. Construct a continuous orthogonal
// basis on flat paving to avoid abrupt rotations as the normal map changes.
fn diffuse_transfer(p:vec3f,n:vec3f)->vec4f{
    let axis=select(vec3f(0.,1.,0.),vec3f(1.,0.,0.),abs(n.y)>0.85);
    let x=normalize(cross(n,axis))*0.8;
    let y=cross(n,x);
    let start=p+n*0.49;
    let d=n*0.6;
    var sum=cone(start,n,0.96,7u)*0.28;
    sum+=cone(start,d+x,0.91,7u)*0.18;
    sum+=cone(start,d-x,0.91,7u)*0.18;
    sum+=cone(start,d+y,0.91,7u)*0.18;
    sum+=cone(start,d-y,0.91,7u)*0.18;
    return sum;
}

fn glossy_transfer(p:vec3f,n:vec3f,r:vec3f,rough:f32,fallback:vec3f)->vec3f{
    if frame.ultra.x<0.5 || frame.ultra.w<0.5 {return fallback;}
    // Microfacet normals can direct a ray into the reflecting mesh.
    let facing=dot(r,n);
    if facing< -0.04 {return fallback;}
    let dist=length(p-frame.camera_pos_time.xyz);
    let fade=(1.-smoothstep(16.,31.,dist))*smoothstep(-0.04,0.18,facing);
    if fade<0.003 {return fallback;}
    let width=0.119+1.25*rough*rough;
    let field=cone(p+n*0.52,r,width,17u);
    return mix(fallback,field.rgb+fallback*(1.-field.a),fade*0.92);
}

fn mirror_radiance(p:vec3f,r:vec3f,dist:f32,rough:f32,sky_rgb:vec3f,water:bool,footprint:f32) -> vec3f {
    let h = frame.weather.y;
    let coplanar = frame.sun_dir_reflect.w*(1.0-smoothstep(0.1,select(0.58,1.6,water),abs(p.y-h)));
    if coplanar <= 0.0 || frame.camera_pos_time.y < h { return sky_rgb; }
    let projected = frame.view_proj * vec4f(p.x,h,p.z,1.0);
    let center = vec2f(0.5,-0.5)*projected.xy / max(0.1,projected.w) + 0.5;
    // Step along the reflected ray in the mirror camera's space. Using
    // homogeneous coordinates keeps the wave distortion stable as we pitch.
    let travel = min(dist*select(0.051,0.149,water),3.2);
    let bent = projected + frame.view_proj*vec4f(r*vec3f(1.,-1.,1.)*travel,0.);
    let shift = vec2f(0.5,-0.5)*bent.xy/max(0.1,bent.w)+0.5-center;
    let limit = select(0.021,0.054,water);
    let delta = shift * (limit*inverseSqrt(limit*limit + dot(shift,shift)));
    // Taper only the distortion at screen edges. Fading the entire
    // reflection to sky would paint a bright border under a dark bridge.
    let border = max(vec2f(0.),select(center,1.-center,delta>vec2f(0.)));
    let uv = center + delta*border*inverseSqrt(border*border+delta*delta+vec2f(1e-8));
    let size = vec2f(textureDimensions(mirror));
    // Filter reflected HDR color and coverage together. Broad reflections
    // blend coarser levels, reserving the finest detail for still pools.
    let levels = f32(textureNumLevels(mirror)-1u);
    let widening=frame.ultra.x*0.74*smoothstep(0.16,0.46,rough);
    var lod = rough*4.72-select(0.455,0.605,water)+0.39*smoothstep(18.,70.,dist)+widening;
    if frame.ultra.x>0.5 {
        // Estimate unresolved slopes from the undistorted world footprint.
        // Changing wave curvature must not switch mips at a stationary pixel.
        let span = footprint*select(1.,0.37,water && p.y < -1.);
        let slope = select(0.024,0.017,water)*smoothstep(0.003,0.065,span);
        let spread = size.y*slope*travel/max(projected.w,0.1);
        lod = 0.5*log2(exp2(2.*lod)+spread*spread);
    }
    lod = clamp(lod,0.,levels);
    var coord = uv;
    // The full material pass preserves winding by reflecting clip X as well as Y.
    if frame.ultra.x>0.5 {coord.x=1.-coord.x;}
    var tap = textureSampleLevel(mirror,mirror_sampler,coord,lod);
    if !water && rough>0.19 {
        // A damp road stretches highlights along the sightline.
        let d = vec2f(0.,min(0.76,rough*1.16)*exp2(lod)/size.y);
        let sides = textureSampleLevel(mirror,mirror_sampler,coord+d,lod)
                   +textureSampleLevel(mirror,mirror_sampler,coord-d,lod);
        tap = mix(tap,0.5*sides,smoothstep(0.19,0.49,rough)*0.48);
    }
    return mix(sky_rgb,tap.rgb+sky_rgb*(1.0-tap.a),coplanar);
}

// A pair of six-pane sashes opens onto one shallow room. Ray/box exit
// coordinates keep the depth cue behind the glass as the Pilot strafes.
fn sash(p:vec3f, n:vec3f, v:vec3f, uv:vec2f, color:vec3f, dist:f32, footprint:f32) -> vec3f {
    let side = normalize(cross(vec3f(0.,1.,0.),n)+vec3f(1e-6,0.,0.));
    let home = p - side*uv.x - vec3f(0.,uv.y,0.);
    let seed = hash(floor(home.xz*0.8)+round(home.y)*7.31);
    let facing = saturate(dot(n,v));
    let lit = color.r>0.32;
    let pane = floor(uv*vec2f(2.69,2.127)+vec2f(1.5,2.));
    let tilt = (hash(pane+seed*32.)-0.5)*0.043;
    let old_glass = (noise(uv*6.+seed)-0.5)*0.022;
    let r = reflect(-v,normalize(n+side*(old_glass+tilt)+vec3f(0.,tilt,0.)));
    let above = smoothstep(-0.13,0.38,r.y + 0.12*seed);
    let sky = glossy_transfer(p,n,r,0.22,sky_light(r,0.22)*mix(0.29,0.94,above));
    let warmth = select(vec3f(0.13,0.134,0.127),vec3f(1.29,0.59,0.22),lit);
    var room = warmth * (0.19+0.19*seed);
    if dist<28. && frame.lighting.w>0.5 {
        let ray = vec3f(-dot(v,side),-v.y,max(facing,0.001));
        let extent = vec3f(1.18+seed*0.65,1.57,2.68+seed*1.63);
        let start = vec3f(uv,0.);
        let t3 = (extent-sign(ray)*start)/max(abs(ray),vec3f(0.0001));
        let stop = min(t3.x,min(t3.y,t3.z));
        let hit = start+ray*stop;
        let back = step(t3.z,min(t3.x,t3.y));
        let dado = smoothstep(-0.91,-0.86,hit.y);
        let reveal = smoothstep(0.00,0.23,hit.z);
        let bounce = 0.18+0.35*dado+0.18*back;
        let curtain = uv.x - dot(v,side)*0.155/max(facing,0.055);
        let drape = smoothstep(0.31,0.35,abs(curtain)+seed*0.27-0.13);
        let material = 0.57+0.20*sin(58.*curtain)*(1.-smoothstep(0.016,0.064,footprint));
        let shade = mix(bounce*reveal*(0.18+0.62*seed),material,drape*step(0.41,seed));
        room = mix(warmth*shade,room,smoothstep(16.,28.,dist));
    }
    let rain = noise(uv*vec2f(41.,5.)+seed)*(1.-smoothstep(0.012,0.05,footprint));
    let fresnel = 0.053+0.947*pow(1.-facing,5.);
    return mix(room,sky,0.064+fresnel*0.91+frame.ultra.x*0.095*(1.-fresnel)) + color*0.19 + vec3f(0.014*rain);
}

// Each displacement scan uses a different part of the linear 8-bit
// range. Normalize the working relief, retaining the eroded edge profile.
// Keep the tiling period, black point, gain and relief in one register.
fn tile_profile(layer:u32) -> vec4f {
    switch layer {
        case 0u: { return vec4f(1.82,0.28,1.77,0.022); }
        case 1u: { return vec4f(2.57,0.49,4.79,0.019); }
        case 2u: { return vec4f(2.16,0.64,3.95,0.011); }
        case 3u: { return vec4f(2.75,0.49,5.02,0.038); }
        case 4u: { return vec4f(3.15,0.11,1.37,0.023); }
        case 5u: { return vec4f(3.10,0.,1.,0.); }
        case 6u: { return vec4f(1.95,0.,1.,0.); }
        default: { return vec4f(2.60,0.,1.,0.); }
    }
}

fn tile_height(profile:vec4f, raw:f32) -> f32 {
    return saturate((raw-profile.y)*profile.z);
}

// Intersect the camera ray against the upper few centimetres of stone.
// Explicit gradients keep the mip choice stable as the sample count changes.
// Refine the crossing between the last two layers to avoid visible stair steps.
fn relief_uv(uv: vec2f, dx: vec2f, dy: vec2f, layer:u32, profile:vec4f, ray: vec2f, fade: f32) -> vec2f {
    let count = select(4,7,fade>0.68);
    let step = 1./f32(count);
    var previous = 0.;
    var s = 0.;
    for (var i=0; i<=count; i++) {
        let texel = textureSampleGrad(tile_normals,metal_sampler,uv+ray*s,i32(layer),dx,dy);
        let gap = 1.-tile_height(profile,texel.a)-s;
        if gap<=0. {
            let fraction = saturate(previous/max(0.0001,previous-gap));
            return uv+ray*max(0.,s-step*(1.-fraction));
        }
        previous = gap;
        s += step;
    }
    return uv+ray;
}

// Water collects in actual mortar beds. A subpixel joint approaches the
// average wet response instead of alternating between water and dry rock.
fn basin(p:vec2f) -> f32 {
    let roll = noise(p*0.30);
    let mid = noise(p*1.51+vec2f(33.,-9.));
    return 0.70*roll+0.25*mid+0.05*noise(p*9.1);
}

// Tangent frames follow the dominant plane so stone courses continue across
// adjacent meshes and window reveals, including negative facing walls.
fn tangent_for(n: vec3f) -> vec3f {
    if abs(n.y)>0.71 { return vec3f(1,0,0); }
    if abs(n.x)>abs(n.z) { return vec3f(0,0,-sign(n.x)); }
    return vec3f(sign(n.z),0,0);
}

// Pendant lamps, furnace light and blue skylight share the same metric coordinates as the foundry.
fn pool(p: vec3f, n: vec3f, source: vec3f) -> f32 {
    let delta = source-p;
    let d2 = dot(delta,delta);
    return (0.17 + 0.83*max(0.0,dot(n,delta)*inverseSqrt(max(d2,0.01))))/(1.0 + d2*0.36);
}

// Preserve the painted aperture shape, including Spectre's split visor.
// Each machined recess has a narrow hot emitter surrounded by colored glass.
// Fade the ribs before they fall below two pixels.
fn optics(paint:vec3f, q:vec2f, lamp:f32, visor:f32, clean:bool, footprint:f32, facing:f32) -> vec3f {
    let detail = 1.-smoothstep(0.007,0.028,footprint);
    let glint = pow(1.-saturate(facing),3.);
    if visor>lamp {
        let color = select(vec3f(0.031,0.94,1.),vec3f(1.,0.032,0.019),clean);
        let diode = 0.88+0.12*cos(q.x*277.);
        let beam = exp(-abs(q.y)*46.);
        let lens = (0.75+beam*2.8)*mix(1.,diode,detail);
        let reflection = exp(-abs(q.y-0.022)*135.)*(0.19+0.78*glint);
        return mix(paint*0.6, color*lens+vec3f(0.34,0.53,0.64)*reflection, saturate(visor*1.65));
    }
    let r = length(q);
    let axis = q / max(r,0.001);
    let brass = select(vec3f(1.,0.44,0.085),vec3f(0.01,0.75,1.),clean);
    // Concentric glass rings and six vanes around the inner projector.
    let ribs = 0.5+0.5*cos(6.*acos(clamp(axis.x,-1.,1.)));
    let bezel = smoothstep(0.59,0.655,r)*(1.-smoothstep(0.73,0.81,r));
    let rim = exp(-abs(r-0.84)*37.);
    let center = 1.-smoothstep(0.20,0.58,r);
    let direct = 0.63 + 2.1*center + 2.6*rim + 0.45*glint;
    let color = brass*(direct*(1.-bezel*(0.62+0.3*ribs)))+vec3f(0.62,0.56,0.46)*center;
    return mix(paint*0.75,mix(brass*2.14,color,detail),saturate(lamp*1.7));
}

// Cotangent frame from the moving surface. Mirrored UVs flip the matching
// tangent, while collapsed UVs produce no perturbation. Slopes are linear.
fn scuffed_normal(n: vec3f, px: vec3f, py: vec3f, ux: vec2f, uy: vec2f, slope: vec2f) -> vec3f {
    let a = cross(py,n);
    let b = cross(n,px);
    let u = a*ux.x+b*uy.x;
    let v = a*ux.y+b*uy.y;
    let scale = inverseSqrt(max(1e-17, max(dot(u,u),dot(v,v))));
    return normalize(n+(u*slope.x+v*slope.y)*scale);
}

// Approximate the hangar windows and overhead work lights in reflections.
// The cone widens with surface roughness and distance to the emitter.
fn shop_reflection(p: vec3f, r: vec3f, rough: f32) -> vec3f {
    let spread = rough*rough;
    let across = abs(r.x);
    let wall = max(0., 10.8-sign(r.x)*p.x)/max(0.08, across);
    let h = p.y + r.y*wall;
    let w = 0.38 + wall*spread*0.52;
    let strip = 1.-smoothstep(0.65,1.20+w,abs(h-5.85));
    let glazing = smoothstep(0.12,0.56,across)*strip/(1.+0.77*w);
    let ceiling = max(0., 8.7-p.y)/max(0.08,r.y);
    let uv = p.xz+ceiling*r.xz;
    let gap = vec2f(abs(uv.x)-3.4,min(abs(uv.y-1.5),min(abs(uv.y+5.),abs(uv.y+10.5))));
    let width = 0.58+spread*ceiling;
    let lamp = smoothstep(0.09,0.34,r.y)*exp(-dot(gap,gap)/(width*width))/(width*width);
    let shop = mix(vec3f(0.061,0.047,0.04),vec3f(0.14,0.165,0.23),smoothstep(-0.18,0.45,r.y));
    return shop + vec3f(0.89,1.32,1.86)*glazing + vec3f(3.46,2.32,1.05)*lamp;
}

fn foundry(p: vec3f,n: vec3f, v: vec3f, base: vec3f, key: f32, armor: bool) -> vec3f {
    let flicker = 0.97 + 0.056*sin(frame.camera_pos_time.w*7.3) + 0.025*sin(frame.camera_pos_time.w*23.9);
    let lamp = pool(p,n,vec3f(3.4,8.7,1.5)) + pool(p,n,vec3f(-3.4,8.7,1.5))
        + pool(p,n,vec3f(3.4,8.7,-5)) + pool(p,n,vec3f(-3.4,8.7,-5))
        + pool(p,n,vec3f(3.4,8.7,-10.5)) + pool(p,n,vec3f(-3.4,8.7,-10.5));
    let forge = pool(p,n,vec3f(5.5,2.1,-5.5)) + pool(p,n,vec3f(-5.5,2.1,-5.5));
    let deck = 1.0 - smoothstep(2.1,6.0,length(p.xz));
    let ambient = vec3f(0.20,0.23,0.30) * (0.84+0.4*n.y);
    let bounce = vec3f(1.0,0.53,0.23)*lamp*2.6 + vec3f(1,0.25,0.04)*forge*6.7*flicker;
    let key_color = vec3f(1.14,0.91,0.64) * key * (0.12 + 1.29*deck);
    let backlight = max(dot(n,normalize(vec3f(0.38,0.86,-0.61))),0.0);
    var c = base * (ambient + bounce + key_color + vec3f(0.29,0.44,0.64)*backlight);
    if armor {
        let rim = pow(1.0-clamp(dot(n,v),0.0,1.0),3.0);
        c += vec3f(0.46,0.58,0.74)*(backlight*0.20 + 0.043)*rim;
        c += vec3f(1.0,0.61,0.27)*lamp*rim*0.53;
    }
    return c;
}

// Low-frequency light leaking out of windows and from bright fixtures
// scatters in the same wet air as the directional sun. Use fixed samples
// before the first visible surface, never a time-varying screen pattern.
fn fixture_mist(eye:vec3f,dir:vec3f,dist:f32)->vec3f {
    let span=min(dist,22.);
    let dim=FIELD_SIZE;
    let stride=span/8.;
    var light=vec3f(0.);
    for(var i=0;i<8;i++){
        let q=(eye+dir*((f32(i)+0.5)*stride))*frame.volume.w;
        let local=q-frame.volume.xyz;
        let margin=min(local,dim-local);
        let visible=smoothstep(5.,10.,min(margin.x,min(margin.y,margin.z)));
        let field=field_sample(q,dir,2.45);
        let excess=max(field.rgb-vec3f(0.31,0.32,0.34)*field.a,vec3f(0.));
        light+=visible*excess/(1.+luminance(excess)*1.3);
    }
    return light*(0.023*stride);
}

// Interleaved flash and engine slots. Both can light the air on High
// without requiring the voxel field or filtering short pulses over time.
fn pulse_mist(eye:vec3f,dir:vec3f,dist:f32)->vec3f {
    var scattering=vec3f(0.);
    for(var j=0u;j<select(2u,8u,frame.ultra.y>0.5);j++){
        let lamp=frame.lights[j];
        let radius=lamp.origin_radius.w*0.72;
        if radius<=0. {continue;}
        let delta=lamp.origin_radius.xyz-eye;
        let along=dot(delta,dir);
        if along<=0. || along>=dist {continue;}
        let lateral=delta-dir*along;
        let r2=dot(lateral,lateral);
        let radius2=radius*radius;
        if r2>=radius2 {continue;}
        // Clip the two halves of the chord at the eye and the first hit.
        // Integral of (1-u²)² from the midpoint to each normalized end.
        let extent=sqrt(radius2-r2);
        let u=min(vec2f(along,dist-along)/max(extent,0.0001),vec2f(1.));
        let area=u*(vec2f(1.)-u*u*(vec2f(2./3.)-u*u*0.2));
        let edge=1.-r2/radius2;
        let integral=(area.x+area.y)*extent*edge*edge;
        // Soften the core and limit close muzzle glare on the Pilot's hands.
        let falloff=inverseSqrt((1.+radius2)*(1.+2.5*r2));
        let gate=smoothstep(0.14,1.2,along)*smoothstep(0.,0.35,dist-along);
        scattering+=lamp.radiance.rgb*(0.052*integral*falloff*gate);
    }
    return scattering;
}

// Mist has no surface normal or contact shadow. Use a single comparison
// per cascade, sharing the same overlap as the opaque receivers.
fn mist_visibility(p:vec3f, center:vec3f) -> f32 {
    let d = distance(p,center);
    var sun = 1.;
    if d>27. && d<132. {
        let q = frame.shadows[1]*vec4f(p,1.);
        let uv = q.xy*vec2f(0.5,-0.5)+0.5;
        let far = textureSampleCompareLevel(far_depth,shadow_sampler,uv,q.z-0.00046);
        sun = mix(far,1.,smoothstep(104.,132.,d));
    }
    if d>=31. { return sun; }
    let q = frame.shadows[0]*vec4f(p,1.);
    let uv = q.xy*vec2f(0.5,-0.5)+0.5;
    let near = textureSampleCompareLevel(near_depth,shadow_sampler,uv,q.z-0.00016);
    return mix(near,sun,smoothstep(27.,31.,d));
}

// RGB is accumulated in-scattering and alpha is remaining transmission.
// The field ends at the far shadow fade, with clear air at slice zero.
fn integrated_air(pixel:vec2f,dist:f32) -> vec4f {
    let slices = f32(textureDimensions(air_grid).z);
    let u = sqrt(saturate(dist/frame.mist.z));
    let z = (u*(slices-1.)+0.5)/slices;
    return textureSampleLevel(air_grid,air_sampler,vec3f(pixel*frame.mist.xy,z),0.);
}

fn atmosphere(p:vec3f,ray_length:f32,dir:vec3f,pixel:vec2f,c:vec3f) -> vec3f {
    // The main pass already integrates the air between the eye and the
    // puddle. In the mirror, integrate only from the waterline to the hit.
    var eye=frame.camera_pos_time.xyz;
    var dist=ray_length;
    if frame.ultra.z>0.5 {
        let hidden=clamp((frame.weather.y-eye.y)/max(dir.y,0.00001),0.,dist);
        eye+=dir*hidden;
        dist-=hidden;
    }
    if frame.lighting.x > 0.5 {
        return mix(c,vec3f(0.25,0.20,0.18),0.10*smoothstep(5.0,24.0,dist));
    }
    let light_dir = normalize(frame.sun_dir_reflect.xyz);
    let forward = saturate(dot(dir,light_dir));
    let storm = saturate(frame.fog_color.a);
    // Mean density along a segment in exponential height fog. A horizontal
    // ray uses the finite limit at zero vertical separation.
    let heights = 0.29*max(vec2f(eye.y,p.y),vec2f(0.));
    let dh = abs(heights.x-heights.y);
    let density0 = exp(-min(heights.x,heights.y));
    let wet_air = density0*select((1.-exp(-dh))/max(dh,0.001),1.-0.5*dh,dh<0.001);
    var local = vec3f(0.);
    if frame.ultra.y>0.5 && dist>0.5 {
        local = fixture_mist(eye,dir,dist)*(0.68+0.54*wet_air);
    }
    if frame.ultra.y>0.5 || (frame.lighting.y>1.5 && frame.weather.w>0.5) {
        local += pulse_mist(eye,dir,dist)*(0.69+0.6*wet_air);
    }
    if frame.mist.z>0. {
        let air = integrated_air(pixel,dist);
        let beyond = max(0.,dist-frame.mist.z);
        let tail = exp(-beyond*(0.00338+0.0038*wet_air)*(1.+0.73*storm));
        let distant = mix(frame.fog_color.rgb*vec3f(0.82,0.89,0.95),c,tail);
        return air.rgb+air.a*distant+local;
    }
    let density = (0.00338+0.0038*wet_air)*(1.0+0.73*storm);
    let depth = max(dist-6.0,0.0)*density;
    let fog = 1.0-exp(-depth*(0.70+0.44*smoothstep(15.,89.,dist)));
    let sunlight = pow(forward,6.0);
    let mist = mix(frame.fog_color.rgb*vec3f(0.813,0.873,0.94),frame.fog_color.rgb*vec3f(1.18,1.068,0.901),sunlight);
    var result = mix(c,mist,min(fog,0.94))+local;
    if frame.lighting.y > 1.5 && frame.weather.w > 0.5 && dist > 4.0 && storm < 1. {
        let jitter = fract(52.982 * fract(dot(pixel,vec2f(0.06711,0.005837))));
        if frame.lighting.y>2.5 {
            // Concentrate samples near the viewer. Keep the phase fixed
            // across frames, including when a wave bends the reflected ray.
            let span = min(dist,132.);
            let center = shadow_eye();
            var exposed = 0.;
            var weight = 0.;
            for (var i=0; i<12; i++) {
                let u = (f32(i)+jitter)/12.;
                let s = span*u*(0.5+0.5*u);
                let q = eye+dir*s;
                let air = 0.00338+0.0038*exp(-0.29*max(0.,q.y));
                let w = (0.5+u)*air*exp(-density*s);
                exposed += w*mist_visibility(q,center);
                weight += w;
            }
            // Henyey-Greenstein phase relative to its forward peak.
            let g = 0.53;
            let phase = pow((1.-g)*(1.-g)/(1.+g*g-2.*g*dot(dir,light_dir)),1.5);
            let sun = mix(exposed/weight,1.,smoothstep(132.,240.,dist));
            let scatter = (1.-storm)*fog*(1.-0.78*fog);
            result -= mist*(0.20*scatter*(1.-sun));
            result += vec3f(1.,0.82,0.58)*scatter*sun*(0.046+0.49*phase);
        } else {
            let span = min(dist,31.);
            let step = dir*span/6.;
            let ray = frame.shadows[0]*vec4f(step,0);
            var coord = frame.shadows[0]*vec4f(eye,1)+ray*jitter;
            var exposed = 0.0;
            for (var i=0; i<6; i++) {
                if frame.ultra.z>0.5 {
                    // A reflected segment can start outside the near map.
                    exposed += mist_visibility(eye+step*(f32(i)+jitter),shadow_eye());
                } else {
                    let uv = coord.xy*vec2f(0.5,-0.5)+0.5;
                    exposed += textureSampleCompareLevel(near_depth,shadow_sampler,uv,coord.z-0.00022);
                }
                coord += ray;
            }
            let inscatter = (exposed/6.0)*(0.062+sunlight*0.89)*(1.0-storm)*(1.-0.62*fog);
            result += vec3f(0.98,0.74,0.41)*(0.00335*max(0.0,span-4.0))*inscatter;
        }
    }
    return result;
}

@fragment
fn fs_surface(in: SurfaceOut) -> @location(0) vec4f {
    let p = in.world_pos;
    let geom = normalize(in.world_normal);
    var n = geom;
    let l = normalize(frame.sun_dir_reflect.xyz);
    let eye = frame.camera_pos_time.xyz - p;
    let dist = max(length(eye),0.0001);
    let v = eye/dist;
    // Fracture vertices preserve the projection from the intact surface.
    let attached = in.material>=64u;
    let mat = in.material & 63u;
    let t = frame.camera_pos_time.w;
    let indoors = frame.lighting.x > 0.5;
    let lineup = mat>=30u && mat<38u;
    let enamel = mat==38u || mat==39u;
    let armor = mat == 11u || mat == 12u || lineup || enamel;
    let gear = mat >= 15u && mat <= 18u;
    let metal = armor || mat==15u || mat==16u || mat==24u;
    let ground = !attached && (mat==2u || mat==7u || mat==6u);
    let tangent = tangent_for(n);
    let up = normalize(cross(n,tangent));
    let uv = select(vec2f(dot(p,tangent),-dot(p,up)), in.uv, attached);
    let pos_x = dpdx(p);
    let pos_y = dpdy(p);
    let dx = dpdx(in.uv);
    let dy = dpdy(in.uv);
    let footprint = max(length(pos_x),length(pos_y));
    let nx = dpdx(geom);
    let ny = dpdy(geom);
    var variance = dot(nx,nx)+dot(ny,ny);
    if frame.ultra.z>0.5 && (p.y < frame.weather.y+0.008 || mat==9u) {discard;}
    // The chase camera can pass through the collapsing roof. Thin only
    // loose debris close to the lens, with a stationary coverage pattern
    // so a resting plank never flickers as time advances.
    if attached && dist < 2.85 {
        let cell = floor(in.clip_pos.xy);
        let threshold = fract(52.982 * fract(dot(cell, vec2f(0.06711056, 0.00583715))));
        if smoothstep(1.42, 2.85, dist) <= threshold { discard; }
    }
    let rain_detail = 1.-smoothstep(0.009,0.043,footprint);
    var albedo = in.base_color.rgb;
    if attached { albedo = min(albedo,vec3f(1.0)); }
    var wet = 0.0;
    var puddle = 0.0;
    var roughness = 0.73;
    var spec = 0.034;
    let natural = mat >= 1u && mat <= 7u;
    if attached && mat == 0u {
        // Loose bricks carry the local coordinates of their broken faces.
        let pores = noise(uv*vec2f(31.,24.));
        let grain = noise(uv*83.);
        let area = max(length(dx),length(dy));
        let detail = 1.-smoothstep(0.004,0.022,area);
        albedo *= 1.+(pores-0.5)*0.39*(1.-smoothstep(0.01,0.045,area));
        albedo += vec3f(0.048,0.037,0.026)*smoothstep(0.72,0.88,grain)*detail;
        roughness = 0.88;
    } else if mat == 44u {
        // Course height and offset are in metres in the unbroken wall.
        let row = floor(in.uv.y/0.143);
        let grid = vec2f(in.uv.x / 0.318 + 0.5 * (row - floor(row*0.5)*2.),in.uv.y/0.143);
        let co = min(fract(grid), 1.-fract(grid)) * vec2f(0.318,0.143);
        let d = min(co.x,co.y) + (noise(in.uv * 49.)-0.5)*0.009;
        let blur = max(0.003, min(0.019,0.65*(length(dx)+length(dy))));
        let red = albedo*(0.69+0.53*noise(floor(grid)*13.9));
        let bond = smoothstep(0.007-blur,0.007+blur,d);
        albedo = mix(vec3f(0.26,0.226,0.191),red,bond);
        let resolution = 1.-smoothstep(0.006,0.026,max(length(dx),length(dy)));
        // Fade the recessed mortar joints into the mean color when their
        // width falls below a pixel instead of letting the grid shimmer.
        let pores = noise(in.uv*62.);
        albedo *= 0.955+0.57*(pores-0.5)*resolution;
        let recessed = 1.-smoothstep(0.002,0.013,abs(d-0.007));
        albedo *= 1.-recessed*resolution*0.36;
        albedo = mix(albedo,albedo*0.26+vec3f(0.198,0.091,0.059)*0.74,smoothstep(0.025,0.098,blur*5.2));
        roughness = 0.88;
    } else if mat == 45u || mat == 46u {
        let st = in.uv+vec2f(0.,(noise(in.uv*vec2f(2.6,9.3))-0.5)*0.011);
        let grain = noise(st*vec2f(5.,58.)) + 0.42*noise(st*vec2f(13.,115.));
        let resolution = 1.-smoothstep(0.005,0.028,max(length(dx),length(dy)));
        let splinter = noise(st*vec2f(1.15,21.));
        albedo *= 0.96+0.76*(grain-0.71)*resolution + (splinter-0.5)*0.23;
        if mat==46u {
            let slate = vec3f(0.079,0.085,0.091)*(0.69+0.36*grain);
            let gap = min(abs(st.y-0.104),abs(st.y-0.042));
            let seam = smoothstep(0.003,0.014,gap);
            albedo=mix(slate,albedo,smoothstep(0.039,0.049,st.y))*(0.39+0.61*seam);
        }
        roughness=0.81;
    } else if mat == 8u {
        let intensity = select(3.63,5.5,indoors || dist<1.6);
        return vec4f(albedo*intensity*(1.0+0.025*cos(5.9*t+p.z)),1);
    } else if mat == 14u {
        return vec4f(albedo*vec3f(0.80,0.95,1.1),1);
    } else if mat == 23u {
        let r = reflect(-v,n);
        var glass = albedo*0.44+sky_light(r,0.24)*0.094;
        if !attached && abs(geom.y)<0.05 && dot(in.uv,in.uv)>0.000001 {
            glass = sash(p,geom,v,in.uv,albedo,dist,footprint);
        }
        return vec4f(atmosphere(p,dist,-v,in.clip_pos.xy,glass),1.);
    } else if max(max(albedo.r,albedo.g),albedo.b)>1.01 && !armor {
        return vec4f(albedo,1);
    } else if mat==10u {
        let coord = in.uv;
        let fine = 1.-smoothstep(0.017,0.093,max(length(dx),length(dy)));
        let coverage = leaf_mask(coord,max(length(dx),length(dy)));
        if coverage<0. { discard; }
        let holes = coverage+0.402+0.05*fine;
        albedo *= (0.45+holes*0.67)*(noise(coord*5.9)*0.69+0.67);
        n = normalize(geom+vec3f(0.0,0.38,0.));
        roughness = 0.9;
        spec = 0.015;
    } else if natural || mat==22u || mat==24u {
        let index = select(select(mat-1u,2u,mat==22u),7u,mat==24u);
        let profile = tile_profile(index);
        // A longer stone runs across the carriageway in a tighter bond.
        let scale = select(vec2f(1./profile.x),vec2f(1./3.95,1./2.34),mat==2u);
        let ddx = select(vec2f(dot(pos_x,tangent),-dot(pos_x,up)),dx,attached)*scale;
        let ddy = select(vec2f(dot(pos_y,tangent),-dot(pos_y,up)),dy,attached)*scale;
        var tc = uv*scale;
        let photographed = index < 5u;
        let street = !indoors && ground && geom.y > 0.72;
        var waterline = 0.;
        if street { waterline = basin(p.xz); }
        if photographed && frame.lighting.w>0.5 && !indoors && !attached && dist<14. {
            let facing = max(dot(geom,v),0.);
            let fade = (1.-smoothstep(6.,14.,dist))*smoothstep(0.065,0.29,facing)
                        *(1.-smoothstep(0.016,0.058,footprint));
            if fade>0.005 {
                let offset = vec2f(-dot(v,tangent),dot(v,up))/max(facing,0.23);
                let exposed = 1.-smoothstep(0.56,0.76,waterline);
                tc = relief_uv(tc,ddx,ddy,index,profile,offset*scale*(fade*profile.w*exposed),fade);
            }
        }
        let source = textureSampleGrad(tiles,metal_sampler,tc,i32(index),ddx,ddy);
        let paint = source.rgb;
        let packed = textureSampleGrad(tile_normals,metal_sampler,tc,i32(index),ddx,ddy);
        var bump = packed.rgb*2.-1.;
        var relief_height = 0.52;
        var occlusion = 1.;
        if photographed {
            relief_height = tile_height(profile,packed.a);
            occlusion = packed.b;
            bump.z = sqrt(max(0.01,1.-dot(bump.xy,bump.xy)));
            roughness = source.a;
        }
        // Reconstruct the original material axes on a tumbling face. Choosing
        // a new world projection every quarter turn flips the normal map.
        var relief = (tangent*bump.x+up*bump.y)*0.87;
        if attached {
            let axis = (pos_x*dy.y - pos_y*dx.y)*sign(dx.x*dy.y-dx.y*dy.x);
            let flat = axis - geom*dot(geom,axis);
            let local = flat*inverseSqrt(max(dot(flat,flat),1e-20));
            relief = (local*bump.x + cross(geom,local)*bump.y)*0.48;
        }
        n = normalize(geom*max(bump.z,0.48) + relief);
        let var_light = 0.80+0.31*noise(select(p.xz*0.42+p.y,uv*0.42,attached));
        let gray = luminance(paint);
        switch mat {
            case 1u: { albedo = paint * vec3f(1.03,0.85,0.76) * mix(vec3f(1),albedo*4.0,0.23); }
            case 2u: { albedo = mix(paint,vec3f(gray),0.77)*mix(vec3f(0.78),albedo*3.5,0.47); }
            case 3u,22u: {
                // Lime paint obscures the dark grain on clapboards and trim.
                let white = smoothstep(0.26,0.58,luminance(albedo));
                albedo *= mix(clamp(0.17+gray*6.1,0.15,1.8),clamp(0.82+gray*2.2,0.7,1.32),white);
                if mat==22u {
                    let course = fract(uv.y*5.8);
                    let siding = mix(0.5,course,1.-smoothstep(0.041,0.17,footprint));
                    albedo *= 0.73+0.37*siding;
                }
            }
            case 4u: { albedo *= mix(vec3f(gray),paint,0.21)*3.45; }
            case 5u: { albedo = mix(paint,vec3f(gray),0.61)*vec3f(0.66,0.74,0.86); }
            case 6u: {
                let soil = textureSampleGrad(tiles,metal_sampler,tc*1.6,6,ddx*1.6,ddy*1.6).rgb;
                let erosion = 0.55*noise(p.xz*0.32) + 0.26*noise(p.xz*1.37) + 0.19*noise(p.xz*12.0);
                albedo *= (0.18+gray*2.9)*(0.74 + soil.g*1.7);
                albedo = mix(albedo,soil*vec3f(0.59,0.61,0.51),smoothstep(0.47,0.75,erosion));
            }
            case 7u: { albedo = paint * vec3f(0.94,1.04,1.16); }
            default: { albedo *= 0.25+1.18*gray; roughness = 0.47; spec = 0.09; }
        }
        albedo *= var_light;
        if photographed {
            let joint = (1.-smoothstep(0.16,0.59,relief_height));
            // A layer of sediment accumulates where the mortar stays damp.
            albedo *= max(0.22,occlusion*occlusion)*(1.-0.39*joint);
        }
        if street {
            let soil = mat==6u;
            let depth = (waterline-0.54)*1.81 + (0.54-relief_height)*0.60;
            let width = 0.031 + min(0.155,footprint*2.2);
            let flood = smoothstep(-width,0.045+width,depth);
            let damp = exp(-max(-depth,0.)*8.);
            puddle = flood * select(1.0,0.025,soil);
            wet = saturate(0.31+0.38*waterline+0.30*damp+0.17*flood)*select(1.,0.15,soil);
            roughness = mix(mix(0.72,0.26,wet),0.115,puddle);
            spec = mix(0.043,0.0204,puddle);
            if mat==2u {
                // The high stones catch the sky. Keep tiny changes of facet
                // between individual setts even under a thin surface film.
                let facing = saturate(dot(v,geom));
                let grooved = (1.-occlusion)*0.72+0.36*(1.-relief_height);
                n = normalize(geom + relief*1.54);
                albedo *= (0.83+0.40*relief_height)*(1.-grooved*(1.-0.54*facing));
                wet = max(0.27,wet-0.21*smoothstep(0.38,0.77,relief_height)*(1.-puddle));
            }
            if puddle>0.01 {
                let ripple = rain_slope(p.xz,t,dist)*rain_detail - impact_slope(p.xz,footprint,true);
                // Thin films retain the slope of each stone. Only deeper
                // pools resolve a clear image of the windows above them.
                let thin = frame.ultra.x*(1.-smoothstep(0.02,0.26,depth))*puddle;
                roughness += 0.15*thin;
                n = normalize(mix(n,geom,puddle*0.982-0.24*thin)+ripple*puddle);
                albedo *= exp(-vec3f(0.62,0.45,0.31)*clamp(depth,0.,0.45));
            }
            albedo *= mix(vec3f(1.),vec3f(0.39)+0.42*sqrt(max(albedo,vec3f(0.))),wet);
            variance += (1.-puddle)*min(0.022,footprint*0.35)*dot(bump.xy,bump.xy);
        } else if !indoors && !metal && !attached {
            let base = 1.-smoothstep(0.01,1.36,p.y+noise(uv*2.1)*0.28);
            let runoff = noise(uv*vec2f(4.9,0.41)+0.12*noise(uv*3.6));
            let rain_face = saturate(dot(geom,normalize(vec3f(-0.22,1.,-0.13)))+0.25);
            let film = saturate(base*0.74+rain_face*(0.21+0.41*runoff));
            albedo *= (1.-film*0.52)*(0.92+0.13*runoff);
            roughness = mix(roughness,0.32,film);
            if mat==4u && frame.weather.x < -1. {
                // Dark wet stone well above the swell, with a glossier tide line.
                let height = p.y-frame.weather.x+0.64*runoff;
                let tide = 1.-smoothstep(0.31,2.23,height);
                albedo *= 1.-0.34*tide;
                roughness = mix(roughness,0.19,tide);
                spec = mix(spec,0.029,tide);
            }
            if mat==5u { spec=0.062; }
        }
    } else if mat == 25u {
        let stitched = dot(in.uv,in.uv) > 0.0;
        let cloth = select(p.xz + vec2f(0.31,0.76)*p.y,in.uv,stitched);
        let strands = sin(cloth*389.56);
        let footprint = select(max(length(pos_x),length(pos_y)),max(length(dx),length(dy)),stitched);
        let weave = strands.x*strands.y*(1.0-smoothstep(0.003,0.009,footprint));
        let stain = 0.76*noise(cloth*vec2f(2.9,1.5))+
            0.24*mix(0.54,noise(cloth*36.0),1.-smoothstep(0.008,0.038,footprint));
        albedo *= select(0.79,0.43,stitched)+select(0.37,0.72,stitched)*stain+0.18*weave;
        roughness = 0.91;
        spec = 0.015;
    } else if mat == 26u {
        albedo *= textureSampleGrad(field_coat,metal_sampler,in.uv,dx,dy).rgb*1.45;
        roughness = 0.79;
        spec = 0.019;
    } else if mat==27u {
        albedo *= textureSampleGrad(flight_suit,metal_sampler,in.uv,dx,dy).rgb*1.15;
        roughness=0.69;
        spec=0.023;
    } else if lineup {
        let paint = textureSampleGrad(chassis,metal_sampler,in.uv,i32(mat-30u),dx,dy).rgb;
        let clean = mat>=34u;
        let mask = in.base_color;
        let cyan = smoothstep(0.09,0.34,min(paint.b,paint.g)-paint.r);
        let amber = smoothstep(0.13,0.56,paint.r-paint.b)*smoothstep(0.03,0.38,paint.g);
        let red = smoothstep(0.14,0.47,paint.r-max(paint.b,paint.g));
        let lamp = select(amber,cyan,clean)*mask.g;
        let eye_light = select(cyan,red,clean)*mask.r;
        if lamp+eye_light>0.23 {
            if frame.lighting.z>0.5 {
                return vec4f(optics(paint,in.optic,lamp,eye_light,clean,footprint,dot(v,n)),1.);
            }
            return vec4f(paint*(1.0+3.1*lamp+2.5*eye_light),1);
        }
        albedo = paint*select(vec3f(1.39,1.45,1.52),vec3f(1.16,1.18,1.22),clean)*clamp(mask.b,0.34,1.0);
        let grain=textureSampleGrad(tiles,metal_sampler,in.uv*8.,7,dx*8.,dy*8.).rgb;
        let wear=luminance(grain)-0.35;
        albedo*=1.+wear*select(0.52,0.13,clean);
        roughness=select(0.49,0.32,clean)+wear*0.15;
        spec=select(0.085,0.112,clean);
    } else if enamel {
        roughness = select(0.49,0.32,mat==39u);
        spec = 0.065;
    } else if armor || gear {
        if mat == 11u {
            albedo *= textureSampleGrad(militia,metal_sampler,in.uv,dx,dy).rgb * vec3f(1.26,1.37,1.40);
        } else if mat == 12u {
            albedo *= textureSampleGrad(crown,metal_sampler,in.uv,dx,dy).rgb;
        }
        let wear_scale = select(1.5,8.0,armor);
        let grit = textureSampleGrad(tiles,metal_sampler,in.uv*wear_scale,7,dx*wear_scale,dy*wear_scale).rgb;
        let gray = luminance(grit);
        let worn = smoothstep(0.24,0.65,grit.r-grit.b);
        if metal {
            let patina = select(0.84,0.22,mat==12u);
            albedo *= 1.0+patina*(1.08*gray-0.62);
            albedo = mix(albedo,vec3f(0.17,0.082,0.041),worn*patina*0.56);
            roughness = 0.29+0.23*(1.0-gray);
            spec = select(0.097,0.25,mat==16u);
        } else if mat==17u {
            let wood = textureSampleGrad(tiles,metal_sampler,in.uv*1.6,2,dx*1.6,dy*1.6).rgb;
            albedo *= (wood*vec3f(3.4,5.0,6.2)+0.09)*(0.57+gray*0.62);
            roughness = 0.54;
        } else {
            albedo *= 0.35+gray*0.75;
        }
    }
    // Livery UVs come from the artist atlas. Panels use metres measured in
    // their own socket. Keep chips glued to the rigid part through a swing.
    var reflect_tint = vec3f(1.);
    var cavity = 1.0;
    var coat = 0.0;
    let detailed = frame.lighting.z>0.5 && !attached && (lineup || enamel || mat==15u || mat==16u);
    if detailed {
        let clean = (lineup && mat>=34u) || mat==39u;
        let bend = select(0.0,in.base_color.a*2.-1.,lineup);
        let lip = smoothstep(0.14,0.64,bend);
        let recess = smoothstep(0.12,0.61,-bend);
        let hardware = mat==15u || mat==16u;
        let brass = mat==16u;
        let value = luminance(albedo);
        let joint = select(1.-smoothstep(0.022,0.116,value),1.,hardware);
        let enamel_strength = (1.-joint)*select(0.38,0.93,clean);
        cavity = 1.-recess*select(0.53,0.39,clean);
        let close = (1.-smoothstep(14.,31.,dist))*(1.-smoothstep(0.020,0.087,footprint));
        var bare = joint*0.54;
        var oxide = 0.;
        var variation = 0.;
        if close>0. {
            let repeat = select(0.83,6.85,lineup);
            let q = in.uv*repeat;
            let mark = textureSampleGrad(tile_normals,metal_sampler,q,8,dx*repeat,dy*repeat);
            variation = (mark.a-0.5)*close;
            let scars = smoothstep(0.045,0.73,mark.b);
            // Raised edges polish first. Exposed steel interrupts primer,
            // then the rough oxide dries around the boundary on Gen-II.
            let broken = variation + lip*0.255 + scars*0.43;
            let chip = smoothstep(0.265,0.361,broken)*close;
            let wear = chip*select(0.94,0.19,clean)*(1.-joint);
            oxide = select(smoothstep(0.165,0.295,broken)*(1.-chip*0.94),0.,clean || hardware)
                    * close * (0.46+0.54*lip);
            let polish = saturate(scars*0.63+lip*0.28)*close;
            bare = saturate(bare+wear+polish*select(0.45,0.16,clean));
            albedo *= 1.+variation*select(0.68,0.17,clean);
            albedo = mix(albedo,vec3f(0.164,0.066,0.027),oxide*0.87);
            albedo = mix(albedo,vec3f(0.117,0.128,0.146),wear);
            let slope = (mark.rg*2.-1.)*select(0.50,0.21,clean)*close;
            n = scuffed_normal(geom,pos_x,pos_y,dx,dy,slope);
            variance += (mark.b*(1.-mark.b))*0.022*close;
        }
        coat = enamel_strength*(1.-bare)*(1.-oxide);
        let paint_roughness = select(0.505,0.331,clean);
        roughness = clamp(mix(paint_roughness,select(0.315,0.264,brass),bare)
                    + 0.27*oxide+variation*0.39+recess*0.16,0.235,0.83);
        spec = mix(0.047,select(0.34,0.53,brass),bare)*(1.-0.74*oxide);
        albedo *= (1.-bare*0.32)*cavity;
        if brass {
            reflect_tint = vec3f(1.0,0.638,0.23);
        }
    }
    // Rain darkens porous cloth more than painted metal. Anchor the
    // droplets in panel UVs to keep them on the armor during a turn.
    if frame.ultra.x>0.5 && frame.weather.z>1.5 && !indoors && !attached {
        let rain=smoothstep(-0.42,0.76,dot(geom,vec3f(-0.15,0.985,-0.071)));
        if detailed {
            let film=(0.29+0.66*rain)*(1.-smoothstep(18.,39.,dist));
            let fade=1.-smoothstep(0.005,0.026,footprint);
            let scale=select(19.,143.,lineup);
            let grid=in.uv*scale;
            let cell=floor(grid);
            let seed=hash(cell+0.241);
            let drop=fract(grid)-0.5+(vec2f(hash(cell+1.32),hash(cell-4.56))-0.5)*0.6;
            let radius=0.038+0.132*seed*seed;
            let blur=clamp(max(length(dx),length(dy))*scale*0.58,0.024,0.35);
            let bead=(1.-smoothstep(radius-blur,radius+blur,length(drop)))*
                     (1.-smoothstep(0.10,0.29,blur))*fade;
            let slope=(drop/radius)*(bead*film*0.59);
            n=scuffed_normal(n,pos_x,pos_y,dx,dy,slope);
            let water=film*(0.57+0.38*bead);
            roughness=mix(roughness,max(0.145,roughness*0.49),water);
            albedo*=1.-water*0.115;
            coat=mix(coat,1.,water*0.76);
            // Widen the lobe as a droplet shrinks below the pixel footprint.
            variance+=bead*blur*0.088;
        } else if mat==26u || mat==27u || mat==17u {
            let damp=0.32+0.50*rain;
            albedo*=mix(vec3f(1.),0.45+0.55*sqrt(clamp(albedo,vec3f(0.),vec3f(1.))),damp);
            roughness=mix(roughness,0.38,damp);
            spec=mix(spec,0.022,damp);
            wet=damp*0.65;
        }
    }
    var foam = 0.0;
    if mat==9u {
        let sea = p.y < -1.0;
        let creek = !sea && p.y < 0.0;
        let q = in.uv;
        let swell_data = water_motion(q,t,sea);
        let advect = p.xz * select(1.0,0.37,sea) + vec2f(-0.24,select(0.89,-0.8,sea))*t;
        // Shear the surface current into slower eddies toward the banks.
        // Advect the short waves with the current to avoid stationary grain.
        let wind = advect + vec2f(0.29*noise(advect*1.5),0.42*noise(advect*0.81+4.3));
        // Fade the short wavelengths before they become subpixel highlights.
        let span = max(length(pos_x),length(pos_y))*select(1.0,0.37,sea);
        let attenuation = 1.-smoothstep(0.021,0.155,span);
        let ripple = (noise(wind*vec2f(2.3,8.7)) - 0.5)*attenuation;
        let chop = (noise(wind.yx*vec2f(5.1,2.64)+vec2f(-0.56*t,0.7*t)) - 0.5)*attenuation;
        let crosswave = swell(wind,t,vec2f(6.35,12.4),3.14,0.0041)
                      + swell(wind,t,vec2f(-4.1,18.3),2.45,0.0026);
        var slope = vec3f(swell_data.y,0,swell_data.z);
        slope += vec3f(crosswave.y,0,crosswave.z)*attenuation;
        slope += vec3f(ripple+0.43*chop,0,chop*1.38)*select(0.102,0.213,sea);
        if frame.weather.z>1.5 && dist<28. {
            let fine = noise(wind*vec2f(13.,21.)+vec2f(0.33,-0.71)*t)-0.5;
            let capillary = noise(wind.yx*vec2f(17.,14.)+vec2f(-0.21,0.43)*t)-0.5;
            slope += vec3f(fine,0,capillary)*rain_detail*0.085*(1.-smoothstep(0.012,0.067,span));
        }
        if !sea && !creek { slope *= 0.24; }
        var trail = vec3f(0.);
        if sea || creek {
            // Refract the front across the short waves already on the surface.
            trail = impact_slope(p.xz+vec2f(ripple,chop)*0.136,footprint,false);
        }
        n = normalize(geom-slope+rain_slope(p.xz,t,dist)*0.65*rain_detail-trail);
        wet = 1.0;
        spec = 0.0204;
        roughness = mix(select(0.146,0.184,sea),0.32,1.0-attenuation);
        let streaks = noise(advect*vec2f(0.69,0.31))*0.78 + 0.22*noise(wind*2.2);
        let bubbles = noise(advect*vec2f(8.3,16.2)+0.41*chop);
        let breakers = mix(0.5,bubbles,1.-smoothstep(0.013,0.082,span));
        if sea {
            let shore = min(max(abs(p.x),abs(p.z))-48.0,(abs(p.x)+abs(p.z))*0.7071-46.0);
            let surf = 1.0-smoothstep(0.0,7.8,abs(shore)+3.2*chop);
            let crest = smoothstep(0.28,0.61,swell_data.x+ripple*0.30);
            let wash = smoothstep(0.38,0.66,streaks + chop*0.38+0.29*(breakers-0.5));
            foam = saturate((0.46*crest+0.78*surf+0.72*smoothstep(0.08,0.25,length(trail)))*wash);
            albedo = mix(vec3f(0.009,0.024,0.039),vec3f(0.043,0.118,0.135),saturate(0.14+0.41*swell_data.x+surf*0.54+0.39*streaks));
        } else if creek {
            // The slower water over the gravel banks is shallower and warmer.
            let bank = smoothstep(2.68,5.54,abs(q.x)+ripple*0.63);
            let refracted = p.xz*0.62 + n.xz*(0.38-0.22*bank);
            let gravel = textureSampleGrad(tiles,metal_sampler,refracted,6,pos_x.xz*0.62,pos_y.xz*0.62).rgb;
            let sediment = mix(vec3f(0.014,0.028,0.034),vec3f(0.085,0.112,0.089),streaks);
            let caustic = smoothstep(0.76,1.01,0.42+4.3*crosswave.z+chop*0.44)*attenuation;
            albedo = mix(sediment,gravel*vec3f(0.79,0.78,0.55)*(0.86+caustic*0.67),bank*0.91);
            let eddy = smoothstep(0.54,0.86,streaks + 0.39*chop);
            let wake = smoothstep(0.044,0.334,length(trail));
            let froth = 0.18+0.82*smoothstep(0.34,0.81,breakers+0.56*chop);
            foam = saturate(eddy*(0.063+0.72*bank)*smoothstep(0.20,0.73,breakers+0.29*ripple)+wake*0.31*froth);
        }
        albedo = mix(albedo,vec3f(0.647,0.748,0.771),foam);
        roughness = mix(roughness,0.65,foam);
    }
    // Dust scatters light across the sharp edges of rubble. Keep the hard
    // glints and mirror reflections for clean metal and wet streets.
    if attached {
        roughness = max(roughness,0.81);
        spec = min(spec,0.023);
        albedo *= 0.54/max(0.54,max(albedo.r,max(albedo.g,albedo.b)));
    }
    let visible = visibility(p,geom,dist);
    let light = select(visible,0.17+0.67*visible,attached);
    let ndl = clamp(dot(n,l),0.0,1.0);
    let facing = clamp(dot(n,v),0.0,1.0);
    let cover = noise((p.xz-p.y*l.xz/l.y)*0.032 + t*vec2f(0.021,0.009));
    let sunbreak = select(0.69+0.44*smoothstep(0.16,0.82,cover),1.0,indoors);
    let key = light*ndl*sunbreak;
    var hemi = mix(vec3f(0.246,0.202,0.168),vec3f(0.516,0.633,0.806),0.5*n.y+0.5);
    if !indoors {
        hemi = mix(hemi,cloud_irradiance(n,t),0.91);
        // Broad street bounce warms shadowed masonry without tinting the sky.
        let bounce = (1.-smoothstep(0.2,7.5,max(p.y,0.)))*(1.-saturate(n.y));
        hemi += vec3f(0.075,0.044,0.026)*bounce;
    }
    var transfer=vec4f(0.);
    if frame.ultra.y>0.5 && dist<32. && mat!=9u {
        let normal=normalize(mix(geom,n,0.14));
        transfer=diffuse_transfer(p,normal)*(1.-smoothstep(21.,32.,dist));
        // In the occupied fraction of the hemisphere, see the lit wall
        // instead of adding it to the existing unoccluded sky estimate.
        hemi=hemi*(1.-transfer.a*0.84)+transfer.rgb*0.84;
    }
    let day = 1.0 - clamp(frame.fog_color.a,0.0,1.0)*0.55;
    var c = albedo * (hemi*(0.72+0.28*light) + vec3f(1.18,0.921,0.642)*key);
    if frame.lighting.w>0.5 && !indoors && !attached && (natural || mat==22u || mat==25u) {
        let sun = vec3f(1.18,0.921,0.642)*(light*sunbreak);
        c = porous_light(albedo,roughness,ndl,facing,dot(l,v),hemi*(0.72+0.28*light),sun);
    }
    if armor && !indoors {
        // Broad skylight grazing the shoulders separates silhouettes in shade.
        let edge = pow(1.-facing,3.) * saturate(n.y*0.57+0.62);
        c += edge * vec3f(0.065,0.086,0.119) * (0.58+0.42*light);
    }
    if indoors {
        c = foundry(p,n,v,albedo,key,armor);
        let ambient=vec3f(0.20,0.23,0.30)*(0.84+0.4*n.y);
        c+=albedo*(transfer.rgb-ambient*transfer.a)*0.78;
    } else if mat == 10u || mat == 13u {
        let transmit = light*(0.21+0.59*pow(saturate(dot(-v,l)),3.0));
        let sky_wrap = 0.23+0.20*max(0.,-dot(geom,l));
        c += albedo * vec3f(1.34,1.20,0.69) * (transmit+sky_wrap);
    }
    // Cook-Torrance specular lobe, GGX distribution and Schlick visibility.
    let h = normalize(l+v);
    let ndh = max(dot(n,h),0.0);
    // Prefilter the GGX lobe where a pixel spans rapidly changing normals.
    let base = roughness+min(0.125,footprint*0.45)*(1.0-roughness);
    let a2 = clamp(pow(base,4.0)+min(0.12,variance*0.315),0.0011,1.);
    let filtered = sqrt(sqrt(a2));
    let d = a2 / (3.14159*pow(ndh*ndh*(a2-1.0)+1.0,2.0));
    let k = (filtered+1.0)*(filtered+1.0)*0.125;
    let g = 0.25 / (mix(facing,1.0,k)*mix(ndl,1.0,k));
    let fresnel = spec + (1.0-spec)*pow(1.0-facing,5.0);
    let f0 = spec + (1.0-spec)*pow(1.0-clamp(dot(v,h),0.0,1.0),5.0);
    let key_tint = select(vec3f(0.69,0.63,0.56),vec3f(1,0.83,0.59),indoors);
    let direct_specular = key_tint*min(d*g*f0,select(4.2,0.08,attached))*key;
    if (metal && !attached) || wet>0.0 {
        let r = reflect(-v,n);
        var environment = mix(vec3f(0.04,0.035,0.028),vec3f(0.41,0.53,0.67),smoothstep(-0.04,0.65,r.y));
        if !indoors {
            environment = mix(environment,sky_light(r,filtered),0.82);
        }
        if mat==9u {
            let surface = mirror_radiance(p,r,dist,filtered,environment,true,footprint);
            // The diffuse term stands in for light scattered up through the
            // water column. Preserve the real Schlick response at grazing angles.
            let shore = select(1.0,1.0-smoothstep(4.42,5.64,abs(in.uv.x)),p.y<0.0 && p.y>-1.0);
            let mask = shore*(1.0-foam*0.89)*saturate(fresnel + 0.197*(1.0-facing));
            let refraction = vec3f(0.006,0.033,0.035)*(1.-facing)*light*(1.-foam);
            c = mix(c+refraction,surface,mask);
            let glint = pow(saturate(dot(r,l)),mix(387.,44.,filtered));
            c += glint*key*vec3f(1.65,1.213,0.825)*(1.-foam);
        } else if ground && wet>0.17 {
            let surface = mirror_radiance(p,r,dist,filtered,environment,false,footprint);
            let film = (0.31+0.68*puddle)*wet;
            let glaze=frame.ultra.x*(0.16*wet+0.14*puddle)*(1.-facing*0.66);
            // Keep a readable sheen on damp crowns between the wider pools.
            c = mix(c,surface,saturate((fresnel+0.12*(1.0-facing)+0.085*puddle)*film+glaze));
        } else if metal {
            if indoors && detailed { environment = shop_reflection(p,r,filtered); }
            environment=glossy_transfer(p,geom,r,filtered,environment);
            if detailed {
                let fill = select(0.49+0.51*light,0.91,indoors)*cavity;
                let reflectance = mix(reflect_tint,vec3f(1),pow(1.-facing,5.));
                c += environment*reflectance*fresnel*fill*(1.-filtered*0.67);
                // A thin dielectric varnish over the colored base. Broaden
                // the lobe when a bevel becomes smaller than a pixel.
                let film = coat*(0.04+0.96*pow(1.-facing,5.));
                let alpha = max(0.0032,a2*0.37);
                let shine = alpha / (3.14159*pow(ndh*ndh*(alpha-1.)+1.,2.));
                let sheen = key_tint*key*min(2.15,shine*g*0.04);
                c = c*(1.-film*0.64)+film*environment*fill*0.86+coat*sheen;
            } else {
                c += environment*fresnel*0.54*(0.38+0.62*light);
            }
        } else if frame.ultra.x>0.5 && wet>0.22 && !attached {
            let reflection=glossy_transfer(p,geom,r,filtered,environment);
            c=mix(c,reflection,wet*wet*(1.-filtered)*min(0.32,fresnel+0.036));
        }
    }
    c += direct_specular*reflect_tint*cavity;
    if !indoors { c *= day; }
    // Broad contact shade under a seven-metre body. Evaluate on the floor
    // only, leaving airborne Frames clear of the ground and bridge decks.
    if !attached && (ground || mat==3u || mat==4u) && geom.y>0.65 {
        var shade=0.0;
        var contact=0.0;
        for (var i=0u;i<8u;i++){
            let body=frame.contacts[i];
            if body.w==0.0 { break; }
            let diff=(p-body.xyz)*vec3f(0.30,0.63,0.30);
            if dot(diff,diff)>2.25 { continue; }
            shade=max(shade,1.0-saturate(dot(diff,diff)));
            let j = i*4u;
            contact=max(contact,sole_shade(p,frame.soles[j],frame.soles[j+1u]));
            contact=max(contact,sole_shade(p,frame.soles[j+2u],frame.soles[j+3u]));
        }
        c*=(1.0-0.29*shade*shade)*(1.-0.65*contact);
    }
    if !indoors && frame.lighting.y>0.5 && dist<55.0 {
        let falloff = (1.0-smoothstep(36.,55.,dist));
        let view_ray = reflect(-v,n);
        for (var i=0u; i<12u; i++) {
            let sconce = frame.sconces[i];
            if sconce.w==0. { break; }
            let d = sconce.xyz-p;
            let d2 = dot(d,d);
            if d2<sconce.w*sconce.w {
                let dir = d*inverseSqrt(max(d2,0.0001));
                let cutoff = 1.-d2/(sconce.w*sconce.w);
                let incidence = max(0.,dot(n,dir));
                let shine = pow(saturate(dot(view_ray,dir)),mix(110.,8.,roughness));
                let warmth = vec3f(1.94,0.82,0.24)*falloff*cutoff*cutoff/(0.63+d2);
                c += warmth*(albedo*(0.09+incidence)+shine*incidence*spec*8.);
            }
        }
        for (var i=0u; i<8u; i++) {
            let lamp = frame.lamps[i];
            if lamp.w == 0.0 { break; }
            let delta = lamp.xyz - p;
            let d2 = dot(delta,delta);
            if frame.lighting.y>1.5 {
                // Integrate the visible part of a small halo along the camera
                // segment. Stop at the surface, even for very bright lamps.
                let s = dot(delta,v);
                if s>0. && s<dist {
                    let transverse = delta-v*s;
                    let halo = saturate(1.-dot(transverse,transverse)*0.19);
                    let gate = smoothstep(0.,1.85,min(s,dist-s));
                    c += vec3f(0.043,0.022,0.006)*gate*halo*halo*halo*falloff;
                }
            }
            if d2 < lamp.w*lamp.w {
                let f = delta*inverseSqrt(max(d2,0.0001));
                let d = 1.0 - d2/(lamp.w*lamp.w);
                let beam = max(0.0,dot(n,f))*d*d/(1.+d2);
                let alignment = saturate(dot(view_ray,f));
                let shine = pow(alignment,mix(118.,7.,roughness));
                let color = vec3f(8.5,4.32,1.44)*falloff;
                let glow = 0.12*pow(alignment,6.);
                let gloss = (shine+glow)*spec*(9.+29.*wet);
                c += color*beam*(albedo+gloss);
            }
        }
    }
    // Keep persistent fires independent of the transient combat light slots.
    if frame.lighting.y>1.5 {
        for(var i=0u;i<10u;i++) {
            let fire = frame.fires[i];
            if fire.w<=0. { break; }
            let delta = fire.xyz-p;
            let r2 = dot(delta,delta);
            let d2 = r2/(fire.w*fire.w);
            if d2<60. {
                let f = delta*inverseSqrt(max(r2,0.0001));
                let edge = 1.-d2/60.;
                let diffuse = albedo*(0.08+saturate(dot(n,f)));
                let sheen = pow(saturate(dot(reflect(-v,n),f)),18.)*spec*(1.+5.*wet);
                c += vec3f(9.4,2.76,0.41)*(edge*edge/(1.+d2))*(diffuse+sheen);
            }
        }
    }
    // Light spill from a nearby muzzle flash or engine, with a smooth cutoff.
    for (var j=0u;j<select(2u,8u,frame.ultra.y>0.5);j++) {
        let pulse=frame.lights[j];
        let radius=pulse.origin_radius.w;
        let delta=pulse.origin_radius.xyz-p;
        let d2=dot(delta,delta);
        if d2<radius*radius {
            let f=delta*inverseSqrt(max(d2,0.0001));
            let q=1.0-d2/(radius*radius);
            let glossy=pow(max(dot(reflect(-v,n),f),0.0),18.)*spec;
            c+=(albedo*(0.10+max(dot(n,f),0.0))+glossy)*pulse.radiance.rgb*q*q/(1.+d2*1.2);
        }
    }
    return vec4f(atmosphere(p,dist,-v,in.clip_pos.xy,c),1.0);
}

@fragment
fn fs_particle(in: SurfaceOut) -> @location(0) vec4f {
    if frame.ultra.z>0.5 && (in.world_pos.y<frame.weather.y+0.008 || (in.material>=48u && in.material<=50u)) {discard;}
    let offset = in.uv*2.0-1.0;
    let r2 = dot(offset,offset);
    if in.material==51u {
        // The chipped edge follows the surface. Sample world space so that
        // adjacent hits have different rims and stay still during a pan.
        let p = in.world_pos;
        let q = p.xy+vec2f(0.71,-0.84)*p.z;
        let grit = noise(q*97.)*0.63+noise(q*261.)*0.37;
        let r = sqrt(r2)+0.46*(grit-0.5);
        let edge = 1.-smoothstep(0.49,0.81,r);
        let chip = smoothstep(0.16,0.53,r)*(0.24+0.76*grit);
        return vec4f(mix(vec3f(0.009,0.006,0.004),in.base_color.rgb,chip),in.base_color.a*edge);
    }
    if in.material==47u {
        var far_beam = 1.;
        if frame.mist.z>0. {
            let d = distance(in.world_pos,frame.camera_pos_time.xyz);
            far_beam = smoothstep(frame.mist.z-12.,frame.mist.z,d);
            if far_beam==0. { discard; }
        }
        let s = in.uv.x;
        let d = offset.y/(0.19+0.80*s);
        let fade = (1.-smoothstep(0.,1.,s))*exp(-4.2*d*d);
        let p = in.world_pos;
        let haze = 0.79+0.34*noise(0.31*p.xz+p.y*0.72-0.55*frame.camera_pos_time.w);
        return vec4f(in.base_color.rgb,in.base_color.a*fade*haze*far_beam);
    }
    if in.material==48u {
        let rim = 1.-smoothstep(0.05,1.,abs(offset.x));
        let drop = smoothstep(0.,0.11,in.uv.y)*(1.-smoothstep(0.18,1.,in.uv.y));
        return vec4f(in.base_color.rgb,in.base_color.a*rim*drop);
    }
    if in.material==49u || in.material==50u {
        // A short exposure feathers the tail while retaining a glint at
        // the leading edge. A broken rim marks the strike on wet paving.
        let p=in.world_pos;
        var weight=0.;
        if in.material==49u {
            let width=1.-smoothstep(0.02,0.98,abs(offset.x));
            let head=1.-smoothstep(0.83,1.,in.uv.y);
            weight=width*head*(0.28+0.72*smoothstep(0.,0.79,in.uv.y))*smoothstep(0.,0.16,in.uv.y);
        } else {
            let breakup=noise(p.xz*61.);
            let rim=abs(sqrt(r2)-0.72-0.12*(breakup-0.5));
            weight=(1.-smoothstep(0.04,0.21,rim))*(0.18+0.82*breakup);
        }
        if weight<0.012 {discard;}
        let eye=frame.camera_pos_time.xyz-p;
        let dist=max(length(eye),0.001);
        let phase=pow(saturate(-dot(eye/dist,normalize(frame.sun_dir_reflect.xyz))),4.);
        let sunlight=visibility(p,vec3f(0.,1.,0.),dist);
        var tint=vec3f(0.48,0.55,0.64)+vec3f(0.73,0.66,0.55)*sunlight*(0.39+phase);
        // Highlights follow the same active fixtures and flashes as the
        // opaque pass, including when a light falls with a broken wall.
        for(var i=0u;i<8u;i++){
            let lamp=frame.lamps[i];
            if lamp.w==0. {break;}
            let delta=lamp.xyz-p;
            let d2=dot(delta,delta);
            let reach=saturate(1.-d2/(lamp.w*lamp.w));
            tint+=vec3f(5.3,2.64,0.77)*(reach*reach/(0.83+d2));
        }
        for(var i=0u;i<12u;i++){
            let lamp=frame.sconces[i];
            if lamp.w==0. {break;}
            let delta=lamp.xyz-p;
            let d2=dot(delta,delta);
            let reach=saturate(1.-d2/(lamp.w*lamp.w));
            tint+=vec3f(2.8,1.23,0.38)*(reach*reach/(0.74+d2));
        }
        for(var i=0u;i<8u;i++){
            let pulse=frame.lights[i];
            let delta=pulse.origin_radius.xyz-p;
            let d2=dot(delta,delta);
            let reach=saturate(1.-d2/max(0.001,pulse.origin_radius.w*pulse.origin_radius.w));
            tint+=pulse.radiance.rgb*(0.52*reach*reach/(1.+d2));
        }
        return vec4f(in.base_color.rgb*min(tint,vec3f(4.)),in.base_color.a*weight);
    }
    if in.material==43u {
        // Stationary compression cells with hot gas flowing through them.
        // Keep the inexpensive smooth cone on Medium.
        let s = 1.-in.uv.y;
        var axis = offset.x;
        var shock = 0.;
        if frame.weather.z>1.5 {
            let flow = noise(vec2f(axis*3.8,s*11.-frame.camera_pos_time.w*16.))-0.5;
            axis += flow*0.29*s;
            shock = cos(22.*s+4.8*s*s)*0.5+0.5;
        }
        let radius = 0.51-0.33*s+0.11*shock;
        let d = axis/radius;
        let hot = exp(-3.7*d*d)*(1.-smoothstep(0.09,0.68,s));
        let glow = exp(-1.65*d*d)*(1.-smoothstep(0.07,1.,s));
        let plume = in.base_color.rgb*(1.77+0.72*shock)+vec3f(1.68)*hot;
        let fade = smoothstep(0.18,0.93,distance(frame.camera_pos_time.xyz,in.world_pos));
        return vec4f(plume, in.base_color.a*glow*fade);
    }
    if in.material==40u || in.material==41u || in.material==42u {
        if r2 >= 1.0 { discard; }
        let t = frame.camera_pos_time.w;
        let fog = in.material==41u;
        let flame = in.material==42u;
        // Intersecting plumes sample the same drifting wind field. Modulate
        // local curls with world position to break repeated billboard shapes.
        let p = in.world_pos;
        let drift = vec2f(p.x+0.43*p.z,p.y-0.31*p.z)*0.46 - vec2f(0.18,0.32)*t;
        let axis = offset*vec2f(2.16,1.68)+drift+vec2f(0.0,t*select(0.39,2.7,flame));
        let curl = noise(axis.yx*0.88+drift*0.18);
        let large = noise(axis+0.69*vec2f(curl,-curl));
        let detail = noise(axis*2.74+vec2f(large,t*0.43));
        var billow = 0.61*large+0.39*detail;
        if frame.weather.z > 1.5 {
            // A moving volume ties neighbouring smoke puffs together even
            // when they overlap or the view rotates around a fire.
            if in.material==40u {
                let speed = select(vec3f(1.42,1.81,0.68),vec3f(2.79,1.81,1.61),frame.weather.x < -1.);
                let q = (p-speed*t)*vec3f(0.063,0.072,0.063);
                let body = textureSampleLevel(air_noise,volume_sampler,q,0.).r;
                billow = 0.68*billow+0.32*body;
            } else {
                billow = 0.84*billow+0.16*noise(axis*6.18+detail);
            }
        }
        let radius = saturate(1.0-r2);
        let edge = smoothstep(0.035,0.86, radius+billow*1.13-0.59);
        let eye = frame.camera_pos_time.xyz-p;
        let dist = max(length(eye),0.001);
        let alpha = in.base_color.a*edge*radius*(0.83+0.75*billow)*smoothstep(0.15,1.14,dist);
        if flame {
            // Reserve the near-white tip of the tone curve for the hottest
            // core. Outer tongues retain amber detail in the HDR shoulder.
            let fuel = saturate((in.base_color.g-0.17)*1.67);
            let heat = saturate(0.57*fuel+0.81*billow+0.24*radius-0.36);
            let tongue = smoothstep(0.22,0.67,billow+0.26*radius-0.09+0.19*offset.y);
            let cooling = mix(vec3f(0.69,0.083,0.009),vec3f(1.54,0.512,0.046),heat);
            let core = smoothstep(0.53,1.,heat);
            let radiance = mix(cooling,vec3f(3.68,1.86,0.35),core*core);
            return vec4f(radiance,saturate(alpha*(0.43+0.58*tongue)));
        }
        var light = vec3f(0.81+0.46*detail - 0.17*offset.y);
        if frame.weather.z>1.5 {
            let sun = normalize(frame.sun_dir_reflect.xyz);
            let phase = pow(saturate(-dot(sun,eye/dist)),4.);
            let shadow = visibility(p,vec3f(0.,1.,0.),dist);
            let transmission = (0.19+0.81*phase)*(1.15-0.71*billow);
            light *= vec3f(0.58,0.67,0.79)+vec3f(0.83,0.61,0.39)*shadow*(0.42+transmission);
            for(var j=0u;j<select(2u,8u,frame.ultra.y>0.5);j++){
                let flash = frame.lights[j];
                if flash.origin_radius.w<=0. {continue;}
                let d = p-flash.origin_radius.xyz;
                let attenuation = saturate(1.-dot(d,d)/max(0.001,flash.origin_radius.w*flash.origin_radius.w));
                light += flash.radiance.rgb * (0.19*attenuation*attenuation);
            }
        }
        var rgb = in.base_color.rgb * light;
        if frame.mist.z>0. {
            let air = integrated_air(in.clip_pos.xy,dist);
            rgb = air.rgb+air.a*rgb;
        }
        return vec4f(rgb,alpha*select(1.0,0.62,fog));
    }
    let alpha = select(1.0,pow(max(1.0-r2,0.0),2.2),in.material==20u);
    return vec4f(in.base_color.rgb,in.base_color.a*alpha);
}
