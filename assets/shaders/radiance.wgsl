// Six preintegrated views of a world-space light field. Even face indices
// emit towards the positive end of the axis, odd ones towards the negative.
// Guard texels duplicate wrapped X neighbors so trilinear samples never
// read another direction. Y and Z use ordinary sampler repeat.
@group(0) @binding(0) var<storage,read> packed:array<u32>;
@group(0) @binding(1) var source:texture_3d<f32>;
@group(0) @binding(2) var result:texture_storage_3d<rgba16float,write>;
@group(0) @binding(3) var<uniform> bounds:vec4f;

const MASK=vec3u(127u,63u,127u);
const SLAB=160u;
const PAD=16u;

fn cell_index(p:vec3u)->u32{
    return 6u*(p.x+128u*(p.y+64u*p.z));
}

fn unpack_light(bits:u32)->vec3f{
    let rgb=unpack4x8unorm(bits).rgb;
    return select(rgb*rgb*8.,vec3f(0.),bits<=1u);
}

// A finite gather from the freshly injected field. Find the first
// opposing surface along each axial ray. Neighbors behind an opaque
// blocker, or outside the current world-space bounds, cannot contribute.
fn gather(local:vec3u,origin:vec3u,face:u32)->vec3f{
    let axis=face/2u;
    let step=select(1u,0xffffffffu,(face&1u)!=0u);
    var q=local;
    for(var t=1u;t<=7u;t++){
        q[axis]+=step;
        if q[axis]>MASK[axis] {break;}
        let blocker=packed[cell_index((origin+q)&MASK)+(face^1u)];
        if blocker!=0u {
            let falloff=1./(1.+0.11*f32(t*t));
            return unpack_light(blocker)*falloff;
        }
    }
    return vec3f(0.);
}

@compute @workgroup_size(4,4,4)
fn unpack_cells(@builtin(global_invocation_id) p:vec3u) {
    let size=textureDimensions(result);
    if p.x>=SLAB || p.y>=size.y || p.z>=size.z {return;}
    let cell=vec3u((p.x+128u-PAD)&127u,p.yz);
    let first=cell_index(cell);
    let origin=vec3u(vec3i(bounds.xyz))&MASK;
    let local=(cell-origin)&MASK;
    var bits:array<u32,6>;
    var occupied=0u;
    for(var f=0u;f<6u;f++){
        bits[f]=packed[first+f];
        occupied|=bits[f];
    }
    var incoming:array<vec3f,6>;
    if occupied>1u {
        for(var f=0u;f<6u;f++){
            incoming[f]=gather(local,origin,f);
        }
    }
    for(var f=0u;f<6u;f++){
        let value=bits[f];
        var color=unpack_light(value);
        let rho=f32((value>>24u)&15u)/15.;
        if rho>0. {
            // A broad diffuse lobe biased along the receiving normal.
            // Do not include the opposite hemisphere. The remaining
            // energy budget belongs to sky fill and unresolved gaps.
            let a=(f+2u)%6u;
            let b=(f+4u)%6u;
            let oblique=incoming[a]+incoming[a^1u]+incoming[b]+incoming[b^1u];
            let bounced=incoming[f]*0.43+oblique*0.075;
            color+=rho*bounced;
        }
        textureStore(result,p+vec3u(f*SLAB,0,0),vec4f(color,select(0.,1.,value!=0u)));
    }
}

// Composite front-to-back along the viewing axis before averaging
// the four projected columns. Two thin layers no longer mix as if
// a translucent wall were glowing equally on both sides.
@compute @workgroup_size(4,4,4)
fn filter_cells(@builtin(global_invocation_id) p:vec3u) {
    let size=textureDimensions(result);
    if any(p>=size) {return;}
    let face=p.x/(size.x/6u);
    let axis=face/2u;
    let side=1u-(face&1u);
    var sum=vec4f(0.);
    for(var i=0u;i<4u;i++){
        var offset=vec3u(0);
        offset[axis]=side;
        offset[(axis+1u)%3u]=i&1u;
        offset[(axis+2u)%3u]=i>>1u;
        let front=textureLoad(source,p*2u+offset,0);
        offset[axis]=1u-side;
        let back=textureLoad(source,p*2u+offset,0);
        sum+=front+(1.-front.a)*back;
    }
    textureStore(result,p,sum*0.25);
}
