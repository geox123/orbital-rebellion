// The camera projection mirrors about the active ground or water level.
// Surface normals and the sun stay in original world space for shading.
struct PulseLight { origin_radius: vec4f, radiance: vec4f };
struct FrameUniforms {
    view_proj: mat4x4f,
    inv_view_proj: mat4x4f,
    camera_pos_time: vec4f,
    sun_dir_reflect: vec4f,
    fog_color: vec4f,
    lighting: vec4f,
    shadows: array<mat4x4f,2>,
    lights: array<PulseLight,8>,
    contacts: array<vec4f,8>,
    weather: vec4f,
    lamps: array<vec4f,8>,
    soles: array<vec4f,32>,
    sky_sh: array<vec4f,9>,
    sconces: array<vec4f,12>,
};
struct ObjectUniforms {
    model: mat4x4f,
    tint: vec4f,
    legs: array<mat4x4f, 6>,
    gait: vec4f,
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
@group(2) @binding(9) var field_coat: texture_2d<f32>;
@group(2) @binding(10) var flight_suit: texture_2d<f32>;
@group(2) @binding(11) var chassis: texture_2d_array<f32>;

struct VertexIn {
    @location(0) position: vec3f,
    @location(1) normal: vec3f,
    @location(2) color: vec4f,
    @location(3) outline_normal: vec3f,
    @location(4) uv: vec2f,
    @location(5) material: u32,
};
struct ReflectionOut {
    @builtin(position) clip_pos: vec4f,
    @location(0) world_pos: vec3f,
    @location(1) world_normal: vec3f,
    @location(2) color: vec3f,
    @location(3) uv: vec2f,
    @location(4) @interpolate(flat) material: u32,
};

// Keep the feet in contact with their reflections through the stride.
fn posed(in: VertexIn, v: vec4f) -> vec4f {
    if object.gait.x < 0.5 { return v; }
    if in.material >= 30u && in.material <= 37u {
        let w = in.outline_normal;
        let total = w.x + w.y + w.z;
        if total == 0.0 { return v; }
        let first = select(0u, 3u, in.position.x > 0.0);
        return v * (1.0-total) + (object.legs[first] * v) * w.x
            + (object.legs[first+1u] * v) * w.y + (object.legs[first+2u] * v) * w.z;
    }
    if in.position.y > 4.08 { return v; }
    let side = select(0u, 3u, in.position.x > 0.0);
    let y = in.position.y * select(1.0, 1.11, in.material == 12u);
    let thigh = object.legs[side] * v;
    let shin = object.legs[side+1u] * v;
    let foot = object.legs[side+2u] * v;
    let lower = mix(foot, shin, smoothstep(0.52, 0.91, y));
    let leg = mix(lower, thigh, smoothstep(2.08, 2.61, y));
    let hip = smoothstep(3.28, 3.98, y);
    return mix(v, leg, (1.0-hip) * smoothstep(0.14, 0.39, abs(in.position.x)));
}

@vertex
fn vs_reflection(in: VertexIn) -> ReflectionOut {
    var out: ReflectionOut;
    let mat = in.material & 63u;
    // Exclude the reflective surfaces themselves and low ground cover.
    if mat == 2u || mat == 6u || mat == 7u || mat == 9u || mat == 13u {
        out.clip_pos = vec4f(0, 0, 2, 1);
        return out;
    }
    var p = (object.model * posed(in,vec4f(in.position,1))).xyz;
    if mat == 10u {
        let t = frame.camera_pos_time.w;
        let phase = dot(p.xz,vec2f(0.71,0.82));
        let gust = sin(t*1.7+phase)+0.24*sin(t*3.3+p.y*3.0-p.z)
             +0.13*sin(t*5.4+phase*4.8+p.y*7.);
        p += vec3f(1.0, 0.12, 0.38) * gust * 0.067;
    }
    out.world_pos = p;
    out.clip_pos = frame.view_proj * vec4f(p, 1);
    out.world_normal = (object.model * posed(in,vec4f(in.normal, 0))).xyz;
    out.color = in.color.rgb * object.tint.rgb;
    if mat >= 30u && mat < 38u {
        let mask = in.color.b;
        out.color = vec3f(max(mask,0.),max(-mask,0.),1.) * object.tint.rgb;
    }
    out.material = in.material;
    out.uv = in.uv;
    return out;
}

// Evaluate the same sky as the main view on the unperturbed normal.
fn cloud_irradiance(n:vec3f) -> vec3f {
    let angle = frame.camera_pos_time.w*0.0036442475;
    let cs = vec2f(cos(angle),sin(angle));
    let x = dot(n.xz,cs*vec2f(1.,-1.));
    let y = n.y;
    let z = dot(n.zx,cs);
    let value = frame.sky_sh[0]+frame.sky_sh[1]*x+frame.sky_sh[2]*y+frame.sky_sh[3]*z
        +frame.sky_sh[4]*(x*y)+frame.sky_sh[5]*(y*z)+frame.sky_sh[6]*(z*x)
        +frame.sky_sh[7]*(3.*y*y-1.)+frame.sky_sh[8]*(x*x-z*z);
    return max(vec3f(0.02),value.rgb);
}

// Approximate the same shadow field at mirror resolution. The atlas follows
// the real eye, while the distance for haze follows the reflected eye.
fn shadow(p:vec3f, n:vec3f) -> f32 {
    if frame.lighting.y<0.5 { return 1.; }
    let near = (frame.shadows[0]*vec4f(p+n*0.044,1.)).xyz;
    let edge = max(abs(near.x),abs(near.y));
    let flip = vec2f(0.5,-0.5);
    var sun = 1.;
    if frame.lighting.y>1.5 && edge>0.83 {
        let far = (frame.shadows[1]*vec4f(p+n*0.19,1.)).xyz;
        let fade = smoothstep(0.79,0.98,max(abs(far.x),abs(far.y)));
        sun = mix(textureSampleCompareLevel(far_depth,shadow_sampler,far.xy*flip+0.5,far.z-0.00017),1.,fade);
    }
    if edge>=0.98 { return sun; }
    let close = textureSampleCompareLevel(near_depth,shadow_sampler,near.xy*flip+0.5,near.z-0.000053);
    return mix(close,sun,smoothstep(0.83,0.98,edge));
}

@fragment
fn fs_reflection(in: ReflectionOut) -> @location(0) vec4f {
    let p = in.world_pos;
    let n = normalize(in.world_normal);
    let mat = in.material & 63u;
    let attached = in.material>=64u;
    let uv = in.uv;
    let dx = dpdx(uv);
    let dy = dpdy(uv);
    let px = dpdx(p);
    let py = dpdy(p);
    if p.y < frame.sun_dir_reflect.w + 0.008 { discard; }

    let eye = frame.camera_pos_time.xyz-p;
    let dist = max(length(eye),0.001);
    let v = eye/dist;
    let facing = saturate(dot(n,v));
    let l = normalize(frame.sun_dir_reflect.xyz);
    let key = max(dot(n,l),0.);
    var albedo = in.color;
    var glow = vec3f(0.);
    let painted = mat>=30u && mat<=39u;
    if mat==8u { return vec4f(albedo*3.63,1.); }
    if mat==14u { return vec4f(albedo*vec3f(0.8,0.95,1.1),1.); }
    if mat==11u {
        albedo *= textureSampleGrad(militia,metal_sampler,uv,dx,dy).rgb*vec3f(1.26,1.37,1.40);
    } else if mat==12u {
        albedo *= textureSampleGrad(crown,metal_sampler,uv,dx,dy).rgb;
    } else if mat==26u {
        albedo *= textureSampleGrad(field_coat,metal_sampler,uv,dx,dy).rgb*1.45;
    } else if mat==27u {
        albedo *= textureSampleGrad(flight_suit,metal_sampler,uv,dx,dy).rgb*1.15;
    } else if mat>=30u && mat<38u {
        let paint = textureSampleGrad(chassis,metal_sampler,uv,i32(mat-30u),dx,dy).rgb;
        let clean = mat>=34u;
        let cyan = smoothstep(0.09,0.34,min(paint.b,paint.g)-paint.r);
        let amber = smoothstep(0.13,0.56,paint.r-paint.b)*smoothstep(0.03,0.38,paint.g);
        let red = smoothstep(0.14,0.47,paint.r-max(paint.g,paint.b));
        let core = select(amber,cyan,clean)*in.color.g;
        let visor = select(cyan,red,clean)*in.color.r;
        glow = paint*(3.1*core+2.5*visor);
        albedo = paint*select(vec3f(1.39,1.45,1.52),vec3f(1.16,1.18,1.22),clean)*clamp(in.color.b,0.34,1.);
    } else if (mat>=1u && mat<=5u) || mat==22u {
        // One color sample in the same metric projection as the main view.
        // Loose fragments keep the originally projected UVs as they tumble.
        var tangent = vec3f(sign(n.z),0.,0.);
        if abs(n.y)>0.71 { tangent=vec3f(1.,0.,0.); }
        else if abs(n.x)>abs(n.z) { tangent=vec3f(0.,0.,-sign(n.x)); }
        let axes = transpose(mat2x3f(tangent,normalize(cross(tangent,n))));
        let layer = select(mat-1u,2u,mat==22u);
        let period = select(select(2.16,2.75,mat==4u),select(1.82,3.15,mat==5u),mat==1u || mat==5u);
        let coord = select(axes*p,uv,attached)/period;
        let ddx = select(axes*px,dx,attached)/period;
        let ddy = select(axes*py,dy,attached)/period;
        let paint = textureSampleGrad(tiles,metal_sampler,coord,i32(layer),ddx,ddy).rgb;
        let gray = dot(paint,vec3f(0.2126,0.7152,0.0722));
        switch mat {
            case 1u: { albedo=paint*vec3f(1.03,0.85,0.76)*mix(vec3f(1.),albedo*4.,0.23); }
            case 4u: { albedo*=mix(vec3f(gray),paint,0.21)*3.45; }
            case 5u: { albedo=mix(paint,vec3f(gray),0.61)*vec3f(0.66,0.74,0.86); }
            default: { albedo*=mix(clamp(0.17+gray*6.1,0.15,1.8),0.82+gray*2.2,smoothstep(0.26,0.58,albedo.g)); }
        }
        albedo *= 0.8-0.23*(1.-smoothstep(0.,1.36,p.y));
    } else if mat==23u {
        let lit = albedo.r>0.32;
        glow = albedo*select(0.39,0.68,lit)+vec3f(0.28,0.35,0.42)*(0.12+0.76*pow(1.-facing,5.));
        albedo = vec3f(0.);
    }
    let direct = shadow(p,n);
    let ambient = cloud_irradiance(n);
    let storm = saturate(frame.fog_color.a);
    var c = albedo*(ambient*(0.72+0.28*direct)+vec3f(1.04,0.83,0.61)*key*direct);
    if painted || mat==11u || mat==12u || mat==24u {
        let r = reflect(-v,n);
        c += vec3f(0.36,0.43,0.55)*smoothstep(-0.1,0.5,r.y)*(0.06+0.66*pow(1.-facing,5.));
    }
    if mat==10u { c += albedo*vec3f(0.38,0.32,0.19); }
    c = c*(1.-storm*0.55)+glow;
    if dist<55. && frame.lighting.y>0.5 {
        for(var i=0u; i<12u; i++){
            let source = frame.sconces[i];
            if source.w==0. { break; }
            let d = source.xyz-p;
            let d2 = dot(d,d);
            if d2 < source.w*source.w {
                let f = 1.-d2/(source.w*source.w);
                let incidence = saturate(dot(n,d)*inverseSqrt(max(d2,0.001)));
                c += albedo*vec3f(1.94,0.82,0.24)*(0.09+incidence)*f*f/(0.63+d2);
            }
        }
    }
    // The same transient muzzle and booster lights appear in the mirror.
    for(var j=0u;j<2u;j++){
        let pulse=frame.lights[j];
        let d=pulse.origin_radius.xyz-p;
        let d2=dot(d,d);
        let radius=pulse.origin_radius.w;
        if d2<radius*radius {
            let attenuation = 1.-d2/(radius*radius);
            c += albedo*pulse.radiance.rgb*(0.1+saturate(dot(n,d)*inverseSqrt(max(d2,0.0001))))
                 *attenuation*attenuation/(1.+d2*1.2);
        }
    }
    // The main view already integrates the air between the eye and the
    // mirror. Only the segment above the waterline belongs to this pass.
    let above = max(0.,p.y-frame.sun_dir_reflect.w);
    let air = dist*saturate(above/max(0.0001,-eye.y));
    let fog = min(0.91,1.-exp(-max(air-6.,0.)*(0.0046+0.0034*storm)));
    return vec4f(mix(c,frame.fog_color.rgb*vec3f(0.78,0.86,0.96),fog),1.);
}

// Center-weighted dual-filter downsample. Each pass binds only its previous
// mip and filters linear light and coverage together, including sky gaps.
@group(0) @binding(1) var previous: texture_2d<f32>;
@group(0) @binding(2) var linear_clamp: sampler;

@vertex
fn vs_reduce(@builtin(vertex_index) vertex: u32) -> @builtin(position) vec4f {
    let corners = vec2f(f32((vertex << 1u) & 2u),f32(vertex & 2u));
    return vec4f(corners*2.-1.,0.,1.);
}

@fragment
fn fs_reduce(@builtin(position) pixel: vec4f) -> @location(0) vec4f {
    let texel = 1./vec2f(textureDimensions(previous));
    let uv = pixel.xy*2.*texel;
    let side = texel*vec2f(1.,-1.);
    let center = textureSampleLevel(previous,linear_clamp,uv,0.);
    let corners = textureSampleLevel(previous,linear_clamp,uv+texel,0.)
                + textureSampleLevel(previous,linear_clamp,uv-texel,0.)
                + textureSampleLevel(previous,linear_clamp,uv+side,0.)
                + textureSampleLevel(previous,linear_clamp,uv-side,0.);
    return 0.5*center+0.125*corners;
}
