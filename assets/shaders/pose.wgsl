// Shared by the main view, mirror, shadow maps and radiance injection.
// Field uniforms use all four color channels for unquantized skin weights.
fn vertex_tint(in: VertexIn) -> vec4f {
    return select(in.color, vec4f(1.), object.gait.x > 2.5);
}

fn posed(in: VertexIn, v: vec4f) -> vec4f {
    if object.gait.x < 0.5 { return v; }
    if object.gait.x > 2.5 {
        let ids = u32(in.outline_normal.x);
        let base = select(28u, 0u, v.w == 1.);
        var value = vec3f(0.);
        for (var i = 0u; i < 4u; i++) {
            let weight = in.color[i];
            if weight > 0. {
                let joint = (ids >> (5u * i)) & 31u;
                value += (object.joints[base + joint] * v).xyz * weight;
            }
        }
        if v.w == 0. {
            if dot(value, value) < 1e-20 { return vec4f(0., 1., 0., 0.); }
            value = normalize(value);
        }
        return vec4f(value, v.w);
    }
    if object.gait.x > 1.5 {
        return object.joints[u32(in.outline_normal.x)] * v;
    }
    if in.material >= 30u && in.material <= 37u {
        let w = in.outline_normal;
        let total = w.x + w.y + w.z;
        if total == 0.0 { return v; }
        let first = select(0u, 3u, in.position.x > 0.0);
        return v * (1.0-total) + (object.joints[first] * v) * w.x
            + (object.joints[first+1u] * v) * w.y + (object.joints[first+2u] * v) * w.z;
    }
    if in.position.y > 4.08 { return v; }
    let side = select(0u, 3u, in.position.x > 0.0);
    let y = in.position.y * select(1.0, 1.11, in.material == 12u);
    let thigh = object.joints[side] * v;
    let shin = object.joints[side+1u] * v;
    let foot = object.joints[side+2u] * v;
    let lower = mix(foot, shin, smoothstep(0.52, 0.91, y));
    let leg = mix(lower, thigh, smoothstep(2.08, 2.61, y));
    let hip = smoothstep(3.28, 3.98, y);
    return mix(v, leg, (1.0-hip) * smoothstep(0.14, 0.39, abs(in.position.x)));
}
