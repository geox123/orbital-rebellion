// All intermediate textures hold linear radiance. The surface conversion
// happens here, once, before the display-referred HUD is drawn.
@group(0) @binding(0) var source_image: texture_2d<f32>;
@group(0) @binding(1) var glow_image: texture_2d<f32>;
@group(0) @binding(2) var linear_sampler: sampler;

struct Options {
    bloom: u32,
    antialiasing: u32,
    grading: u32,
    indoors: u32,
    ambient_occlusion: u32,
};
@group(0) @binding(3) var<uniform> options: Options;
@group(0) @binding(4) var scene_depth: texture_depth_2d;
@group(0) @binding(5) var ambient_image: texture_2d<f32>;

struct ScreenVertex {
    @builtin(position) position: vec4f,
    @location(0) uv: vec2f,
};

@vertex
fn fullscreen(@builtin(vertex_index) vertex: u32) -> ScreenVertex {
    let uv = vec2f(f32((vertex << 1u) & 2u), f32(vertex & 2u));
    return ScreenVertex(vec4f(uv * vec2f(2.0, -2.0) + vec2f(-1.0, 1.0), 0.0, 1.0), uv);
}

fn read_rgb(uv: vec2f) -> vec3f {
    return textureSampleLevel(source_image, linear_sampler, uv, 0.0).rgb;
}

fn pixel_size() -> vec2f {
    return vec2f(1.0) / vec2f(textureDimensions(source_image));
}

// Stable screen-space noise avoids crawling during camera movement.
fn noise_at(pixel: vec2f) -> f32 {
    return fract(52.982 * fract(dot(pixel,vec2f(0.06711056, 0.00583715))));
}

// DirectX depth range, near/far and vertical field of view from view_proj_matrix.
fn distance_at(pixel: vec2i) -> f32 {
    let last = vec2i(textureDimensions(scene_depth)) - vec2i(1);
    let d = textureLoad(scene_depth, clamp(pixel, vec2i(0), last), 0);
    return 0.1 / ((1.0 - d) + d * 0.00025);
}

fn point_at(pixel: vec2i, center: vec2f, focal: f32) -> vec3f {
    let distance = distance_at(pixel);
    return vec3f((vec2f(pixel) - center) * (distance / focal), distance);
}

// Measure the highest blocker along one screen direction. Short steps carry
// the contact shadow and a smooth distance falloff limits its extent.
fn horizon(pixel: vec2i, p: vec3f, normal: vec3f, center: vec2f, focal: f32,
           axis: vec2f, reach: f32, radius: f32) -> f32 {
    var peak = 0.0;
    var sum = 0.0;
    for (var k = 0; k < 3; k++) {
        let span = (f32(k)+0.60) / 3.0;
        let offset = vec2i(round(axis * (1.0 + reach*span*span)));
        let delta = point_at(pixel+offset,center,focal) - p;
        let d2 = max(dot(delta,delta),0.000001);
        let elevation = max(dot(normal,delta)*inverseSqrt(d2)-0.055,0.0);
        let obstruction = elevation * saturate(1.0-d2/(radius*radius));
        peak = max(peak,obstruction);
        sum += obstruction;
    }
    // Reduce the weight of isolated thin blockers such as railings.
    return 0.64*peak + 0.12*sum;
}

@fragment
fn occlusion(vertex: ScreenVertex) -> @location(0) vec2f {
    let resolution = vec2f(textureDimensions(scene_depth));
    // Register half-size samples to exact scene pixels even for odd sizes.
    let pixel = vec2i(vertex.position.xy)*2;
    let center = (resolution - vec2f(1.0)) * 0.5;
    let focal = resolution.y * 0.688191;
    let p = point_at(pixel, center, focal);
    if p.z >= 70.0 {
        return vec2f(1.0, p.z);
    }
    let east = point_at(pixel + vec2i(1,0), center, focal) - p;
    let west = p - point_at(pixel - vec2i(1,0), center, focal);
    let south = point_at(pixel + vec2i(0,1), center, focal) - p;
    let north = p - point_at(pixel - vec2i(0,1), center, focal);
    let dx = select(east, west, abs(west.z) < abs(east.z));
    let dy = select(south, north, abs(north.z) < abs(south.z));
    let normal = normalize(cross(dy, dx));

    // Three paired directions. Vary the first within one sector, using a
    // fixed screen-space sequence because the renderer has no history.
    let radius = min(1.15, p.z*0.16);
    let reach = min(80.0,radius*focal/p.z);
    let angle = 1.047198*noise_at(vertex.position.xy);
    var arm = vec2f(cos(angle),sin(angle));
    var sum = 0.0;
    for (var i = 0; i < 3; i++) {
        sum += horizon(pixel,p,normal,center,focal, arm,reach,radius);
        sum += horizon(pixel,p,normal,center,focal,-arm,reach,radius);
        arm = 0.5*arm + 0.8660254*vec2f(-arm.y,arm.x);
    }
    let shadow = min(0.50,sum*0.19)*(1.0-smoothstep(36.0,70.0,p.z));
    return vec2f(1.0-shadow,p.z);
}

// Bilateral reconstruction with a separable quadratic spline. Even scene
// pixels use three taps per axis and odd pixels lie between two taps.
fn visibility(uv: vec2f) -> f32 {
    let scene = vec2i(uv*vec2f(textureDimensions(scene_depth)));
    let z = distance_at(scene);
    if z >= 70.0 {
        return 1.0;
    }
    let size = vec2i(textureDimensions(ambient_image));
    let base = scene/vec2i(2);
    let fraction = vec2f(scene%vec2i(2))*0.5;
    var accum = vec2f(0.009);
    for(var i = 0; i < 9; i++) {
        let offset = vec2i(i%3,i/3)-vec2i(1);
        let pixel = clamp(base+offset,vec2i(0),size-vec2i(1));
        let tap = textureLoad(ambient_image,pixel,0).rg;
        let dz = (tap.g-z)/(0.013*z+0.009);
        let d = abs(vec2f(offset)-fraction);
        let tent = select(0.5*(1.5-d)*(1.5-d),0.75-d*d,d<vec2f(0.5));
        let edge = 1.0/(1.0+dz*dz);
        let weight = tent.x*tent.y*edge*edge;
        accum += vec2f(tap.r,1.0)*weight;
    }
    return accum.x/accum.y;
}

// A soft knee preserves the hue of amber lamps and the Lantern Core as
// their highlights move across a pixel boundary.
fn bright(rgb: vec3f) -> vec3f {
    let intensity = max(rgb.r, max(rgb.g, rgb.b));
    let knee = clamp(intensity - 0.66, 0.0, 0.68);
    let energy = max(intensity - 1.0, knee * knee / 1.36);
    return rgb * (energy / max(intensity, 0.0001));
}

@fragment
fn extract(vertex: ScreenVertex) -> @location(0) vec4f {
    let uv = vertex.uv;
    let d = pixel_size() * 0.5;
    let e = vec2f(d.x, -d.y);
    // Compress isolated glints before downsampling. A lamp covering the
    // whole footprint still contributes its full radiance to the bloom.
    let a = bright(read_rgb(uv - d));
    let b = bright(read_rgb(uv + d));
    let c = bright(read_rgb(uv - e));
    let f = bright(read_rgb(uv + e));
    let energy = vec4f(max(a.r,max(a.g,a.b)),max(b.r,max(b.g,b.b)),
                       max(c.r,max(c.g,c.b)),max(f.r,max(f.g,f.b)));
    let w = 1.0 / (1.0 + energy*0.26);
    let sum = a*w.x + b*w.y + c*w.z + f*w.w;
    return vec4f(sum/dot(w,vec4f(1.0)),1.0);
}

// Dual-filter bloom. Sample between texels for a smooth, low-cost
// reduction down to 1/32 size, then spread light across each finer level.
@fragment
fn downsample(vertex: ScreenVertex) -> @location(0) vec4f {
    let uv = vertex.uv;
    let d = pixel_size();
    let e = vec2f(d.x, -d.y);
    let corners = read_rgb(uv - d) + read_rgb(uv + d) + read_rgb(uv - e) + read_rgb(uv + e);
    return vec4f(read_rgb(uv) * 0.5 + corners * 0.125, 1.0);
}

@fragment
fn upsample(vertex: ScreenVertex) -> @location(0) vec4f {
    let uv = vertex.uv;
    let d = pixel_size() * 0.65;
    let e = vec2f(d.x, -d.y);
    let x = vec2f(2.0*d.x, 0.0);
    let y = vec2f(0.0, 2.0*d.y);
    let corners = read_rgb(uv - d) + read_rgb(uv + d) + read_rgb(uv - e) + read_rgb(uv + e);
    let sides = read_rgb(uv - x) + read_rgb(uv + x) + read_rgb(uv - y) + read_rgb(uv + y);
    // Additive blending with the existing finer level retains sharp highlights.
    return vec4f((corners * 2.0 + sides) * (0.88 / 12.0), 1.0);
}

fn luma(rgb: vec3f) -> f32 {
    return dot(rgb, vec3f(0.2126, 0.7152, 0.0722));
}

fn edge_value(rgb: vec3f) -> f32 {
    // Perceptual contrast for edge detection only. The filter itself
    // operates in linear light without losing HDR intensity.
    return sqrt(saturate(luma(rgb)));
}

fn edge_filter(uv: vec2f, center: vec3f) -> vec3f {
    let d = pixel_size();
    let e = vec2f(d.x, -d.y);
    let nw = edge_value(read_rgb(uv - d));
    let ne = edge_value(read_rgb(uv + e));
    let sw = edge_value(read_rgb(uv - e));
    let se = edge_value(read_rgb(uv + d));
    let middle = edge_value(center);
    let lo = min(middle, min(min(nw, ne), min(sw, se)));
    let hi = max(middle, max(max(nw, ne), max(sw, se)));
    if hi - lo < max(0.035, hi * 0.125) {
        // Restore midtone texture contrast using the same four taps. Fade
        // out in deep shadow and near clipping to avoid noise and halos.
        let mean = (nw + ne + sw + se) * 0.25;
        let gain = 0.54 * smoothstep(0.05,0.22,lo) * (1.0-smoothstep(0.64,0.96,hi));
        return center * (1.0 + gain*clamp((middle-mean)/max(middle,0.01),-0.11,0.11));
    }

    // FXAA samples along the local contour. Reject the longer span when
    // it would pull a new luminance extreme across a fine edge.
    let direction = vec2f((sw + se) - (nw + ne), (nw + sw) - (ne + se));
    let bias = max(0.01, (nw + ne + sw + se) / 32.0);
    let slope = direction / (min(abs(direction.x), abs(direction.y)) + bias);
    let span = clamp(slope, vec2f(-6.0), vec2f(6.0)) * d;
    let near_rgb = (read_rgb(uv - span / 6.0) + read_rgb(uv + span / 6.0)) * 0.5;
    let far_rgb = (read_rgb(uv - span * 0.5) + read_rgb(uv + span * 0.5)) * 0.5;
    let wide = (near_rgb + far_rgb) * 0.5;
    let check = edge_value(wide);
    let filtered = select(wide, near_rgb, check < lo || check > hi);
    return mix(center, filtered, 0.82);
}

fn filmic(rgb: vec3f) -> vec3f {
    // Keep diffuse paint close to its authored value. Above 0.54 a
    // slope-continuous shoulder rolls sunlit enamel and sparks into white.
    let x = max(rgb, vec3f(0.0));
    let excess = max(x - vec3f(0.54), vec3f(0.0));
    return min(x, vec3f(0.54)) + excess / (1.0 + excess / 0.46);
}

// Roll off scene luminance before fitting chroma into the output gamut.
// This keeps the hue of wet amber lamps through the shoulder. Very intense
// reflections and muzzle cores approach paper white together.
fn daylight(rgb: vec3f) -> vec3f {
    let color = max(rgb,vec3f(0.));
    let y = max(luma(color),0.00001);
    let excess = max(y-0.405,0.);
    let mapped = min(y,0.405)+excess/(1.+excess/0.595);
    let scaled = color*(mapped/y);
    let peak = max(scaled.r,max(scaled.g,scaled.b));
    let room = (1.-mapped)/max(peak-mapped,0.0001);
    let saturation = min(1.,room)*(1.-0.28*smoothstep(0.65,3.,y));
    return mix(vec3f(mapped),scaled,saturation);
}

fn composite(uv: vec2f) -> vec3f {
    var rgb = read_rgb(uv);
    if options.antialiasing != 0u {
        rgb = edge_filter(uv, rgb);
    }
    if options.ambient_occlusion != 0u {
        rgb *= mix(visibility(uv), 1.0, smoothstep(0.45, 1.4, luma(rgb)));
    }
    if options.bloom != 0u {
        let glow = textureSampleLevel(glow_image, linear_sampler, uv, 0.0).rgb;
        // Warm halation follows HDR sources and stays beneath the HUD.
        rgb += glow * vec3f(1.10,1.0,0.94) * select(0.104,0.137,options.indoors!=0u);
    }
    if options.grading != 0u {
        let gray = max(luma(rgb), 0.0);
        // Split tone: steel shadows and warm neutral highlights. Reduce
        // chroma at extreme exposure so an arc weld rolls toward pale gold.
        let highlights = smoothstep(0.052,0.64,gray);
        let warm = select(vec3f(1.074,1.017,0.946),vec3f(1.09,1.02,0.96),options.indoors!=0u);
        let tint = mix(vec3f(0.897,0.995,1.136),warm,highlights);
        let chroma = 1.081 - 0.34*smoothstep(0.83,4.8,gray);
        rgb = mix(vec3f(gray),rgb,chroma)*tint;
        if options.indoors==0u {
            // Let neutral daylight dominate the wet streets. Retain warmth
            // where an actual lantern or hot exhaust supplies the color.
            let daylight_tint = mix(vec3f(0.971,1.002,1.054),vec3f(1.017,1.002,0.978),highlights);
            rgb = mix(vec3f(gray),rgb/tint,0.90)*daylight_tint;
            let p = uv*2.-1.;
            let lens = 1.-0.165*smoothstep(0.24,1.94,dot(p,p));
            let gain = 0.91+0.41*smoothstep(0.012,0.34,gray);
            let pixel = floor(uv*vec2f(textureDimensions(source_image)));
            let dither = noise_at(pixel)-noise_at(pixel.yx+vec2f(57.7,34.2));
            return daylight((max(rgb,vec3f(0.))*gain+0.0015)*lens
                            +vec3f(dither*0.006*sqrt(saturate(gray))));
        }
        let contrast = 0.795 + 0.325*smoothstep(0.025,0.435,gray);
        rgb = max(rgb,vec3f(0.0))*contrast + vec3f(0.0017,0.0021,0.0029);
        let p = uv * 2.0 - 1.0;
        rgb *= 1.0 - select(0.23,0.29,options.indoors!=0u) * smoothstep(0.21,1.89,dot(p,p));
        let pixel = floor(uv * vec2f(textureDimensions(source_image)));
        let grain = noise_at(pixel) - noise_at(pixel.yx + vec2f(57.7,34.2));
        rgb += vec3f(grain * 0.01 * sqrt(saturate(gray)));
    }
    return filmic(rgb);
}

@fragment
fn resolve(vertex: ScreenVertex) -> @location(0) vec4f {
    return vec4f(composite(vertex.uv), 1.0);
}

@fragment
fn resolve_unorm(vertex: ScreenVertex) -> @location(0) vec4f {
    let x = composite(vertex.uv);
    let encoded = select(1.055 * pow(x, vec3f(1.0/2.4)) - vec3f(0.055), 12.92*x, x <= vec3f(0.0031308));
    return vec4f(encoded, 1.0);
}
