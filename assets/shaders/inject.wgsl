// Appended to surface.wgsl so posing, wind, lighting and material bindings
// are shared exactly with the color and depth passes.
@group(3) @binding(3) var<storage,read_write> cells:array<atomic<u32>>;

@vertex
fn vs_inject(in:VertexIn, @builtin(instance_index) axis:u32) -> SurfaceOut {
    var out:SurfaceOut;
    let p=world_point(in);
    let q=p*frame.volume.w-frame.volume.xyz;
    var pixel=q.xz;
    if axis==1u {pixel=q.xy+vec2f(128.,0.);}
    if axis==2u {pixel=q.zy+vec2f(128.,64.);}
    out.clip_pos=vec4f(pixel*vec2f(1./128.,-1./64.)+vec2f(-1.,1.),0.5,1.);
    out.world_pos=p;
    out.world_normal=(object.model*posed(in,vec4f(in.normal,0.))).xyz;
    out.base_color=vertex_tint(in)*object.tint;
    out.uv=in.uv;
    if in.material==10u {
        let q=in.position;
        out.uv=vec2f(q.x-0.57*q.z,q.y+0.48*q.z+0.17*q.x);
    }
    out.material=in.material;
    out.optic=vertex_tint(in).xy;
    return out;
}

fn incident(p:vec3f,n:vec3f,light:vec4f)->f32 {
    let delta=light.xyz-p;
    let d2=dot(delta,delta);
    let edge=saturate(1.-d2/max(light.w*light.w,0.01));
    return (0.13+saturate(dot(delta,n)*inverseSqrt(max(d2,0.01))))*edge*edge/(0.75+d2);
}

@fragment
fn fs_inject(in:SurfaceOut)->@location(0) f32{
    let p=in.world_pos;
    let mat=in.material&63u;
    let rel=p*frame.volume.w-frame.volume.xyz;
    if any(rel<vec3f(0.)) || any(rel>=vec3f(128.,64.,128.)) || mat==9u {discard;}
    if mat==10u && leaf_mask(in.uv,0.5)<0. {discard;}
    let cell=vec3u(vec3i(floor(p*frame.volume.w)))&vec3u(127u,63u,127u);
    let n=normalize(in.world_normal+vec3f(0.,0.00001,0.));
    let indoor=frame.lighting.x>0.5;
    let l=frame.sun_dir_reflect.xyz;
    let dist=length(p-frame.camera_pos_time.xyz);
    let key=saturate(dot(l,n))*visibility(p,n,dist);
    var base=max(in.base_color.rgb,vec3f(0.));
    if mat>=30u && mat<38u {
        base=textureSampleLevel(chassis,metal_sampler,in.uv,i32(mat-30u),4.).rgb*1.18;
    } else if mat==11u {
        base*=textureSampleLevel(militia,metal_sampler,in.uv,4.).rgb;
    } else if mat==12u {
        base*=textureSampleLevel(crown,metal_sampler,in.uv,4.).rgb;
    } else if mat==10u {base*=0.42;}
    let paint=min(base,vec3f(0.84));
    var flux=paint*(0.84*cloud_irradiance(n,frame.camera_pos_time.w)+key*vec3f(1.14,0.90,0.67));
    if indoor {
        flux=foundry(p,n,n,paint,key,false);
    } else {
        for(var i=0u;i<8u;i++){
            let lamp=frame.lamps[i];
            if lamp.w==0. {break;}
            flux+=paint*vec3f(8.5,4.32,1.44)*incident(p,n,lamp);
        }
        for(var i=0u;i<12u;i++){
            let lamp=frame.sconces[i];
            if lamp.w==0. {break;}
            flux+=paint*vec3f(1.94,0.82,0.24)*incident(p,n,lamp);
        }
    }
    for(var i=0u;i<8u;i++){
        let light=frame.lights[i];
        if light.origin_radius.w>0. {
            flux+=paint*light.radiance.rgb*incident(p,n,light.origin_radius);
        }
    }
    if mat==8u {flux=base*4.2;}
    else if mat==23u && base.r>0.32 {flux=vec3f(1.6,0.71,0.24);}
    else if mat<30u && max(base.r,max(base.g,base.b))>1.01 {flux=base;}
    // Only the face seen from each of the six tracing directions emits
    // light. A back face stops transport but cannot outvote the front face
    // of another surface sharing this cell. Atomic choice stays repeatable.
    // A small nozzle can illuminate a whole half-metre cell. Roll off
    // intense emitters together to preserve their orange or blue hue.
    let peak=max(max(flux.r,flux.g),flux.b);
    flux*=1./(1.+0.227*max(0.,peak-0.9));
    let rgb=sqrt(saturate(flux*0.125));
    // Four bits of brightness priority and four of diffuse reflectance
    // travel with the color in a single atomic write. Emitters do not
    // bounce light a second time.
    let emitter=mat==8u || mat==23u || (mat<30u && max(base.r,max(base.g,base.b))>1.01);
    let rho=select(u32(round(15.*luminance(paint))),0u,emitter);
    let rank=1u+u32(round(14.*luminance(rgb)));
    let value=pack4x8unorm(vec4f(rgb,0.)) | (rank<<28u) | (rho<<24u);
    let start=6u*(cell.x+128u*(cell.y+64u*cell.z));
    for(var axis=0u;axis<3u;axis++){
        if abs(n[axis])<0.13 {continue;}
        let pair=start+2u*axis;
        let side=select(0u,1u,n[axis]<0.);
        atomicMax(&cells[pair+side],value);
        atomicMax(&cells[pair+1u-side],1u);
    }
    return 0.;
}
