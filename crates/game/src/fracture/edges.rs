//! Broken masonry returns and snapped stringers belong to the standing
//! neighbour. Remove them too if that section subsequently loses support.
use super::{
    BrokenCover, DynamicMeshes, Noise, PIERS, Quat, SPANS, Vec3, WORKSHOP, append_oriented_box,
};
use glam::vec3;

fn block(out: &mut DynamicMeshes, center: Vec3, half: Vec3, rot: Quat, rgb: Vec3) {
    append_oriented_box(
        &mut out.outlined_verts,
        &mut out.outlined_indices,
        center,
        rot,
        half,
        rgb.extend(1.).to_array(),
    );
}

pub(super) fn append(out: &mut DynamicMeshes, broken: &[BrokenCover]) {
    let intact = |name: &str| !broken.iter().any(|b| b.name == name);
    for hit in broken {
        if hit.age < 0.028 {
            continue;
        }
        let mut rng = Noise(79u32.wrapping_add(hit.center.x.to_bits()));
        if let Some(index) = SPANS.iter().position(|k| *k == hit.name) {
            for sign in [-1, 1] {
                let Some(&adjacent) = SPANS.get((index as isize + sign) as usize) else {
                    continue;
                };
                if !intact(adjacent) {
                    continue;
                }
                let dir = sign as f32;
                let x = hit.center.x + dir * hit.half_extents.x;
                // The lower stringers break along the grain. Profile the
                // exposed ridge with short lengths of slate and rafter ends.
                for i in -13..=13 {
                    let z = i as f32 * 0.385;
                    let cant = 0.12 + rng.sample() * 0.54;
                    let pine = vec3(0.285, 0.158, 0.071) * (0.54 + rng.sample() * 0.47);
                    let angle = dir * (0.04 + rng.sample() * 0.27);
                    block(
                        out,
                        vec3(x - dir * cant * 0.44, 0.32, z),
                        vec3(cant * 0.59, 0.079, 0.172),
                        Quat::from_rotation_z(angle),
                        pine,
                    );
                    let drop = 0.32 + rng.sample() * 1.45;
                    block(
                        out,
                        vec3(
                            x - dir * drop * 0.35,
                            6.42 + (5.98 - z.abs()) * 0.61 - drop * 0.18,
                            z,
                        ),
                        vec3(drop * 0.57, 0.064, 0.155),
                        Quat::from_rotation_z(angle * 2.26),
                        pine * 0.71,
                    );
                }
                for z in [-5., 5.] {
                    for i in 0..19 {
                        let l = 0.09 + rng.sample().powi(2) * 0.71;
                        block(
                            out,
                            vec3(x - dir * l * 0.47, 0.73 + i as f32 * 0.27, z),
                            vec3(l * 0.55, 0.11, 0.183),
                            Quat::from_rotation_z(dir * 0.33 * rng.sample()),
                            vec3(0.172, 0.087, 0.039) * (0.67 + rng.sample() * 0.57),
                        );
                    }
                }
            }
        }
        let bay = PIERS.iter().position(|k| *k == hit.name);
        let house = matches!(hit.name.as_str(), "BreachHouseFront" | "BreachHouseBack");
        if bay.is_none() && !house {
            continue;
        }
        for sign in [-1, 1] {
            let neighbour = if house {
                WORKSHOP.get(usize::from(sign > 0))
            } else {
                PIERS.get((bay.unwrap() as isize + sign) as usize)
            };
            let Some(&n) = neighbour else { continue };
            if !intact(n) {
                continue;
            }
            let dir = sign as f32;
            let x = hit.center.x + dir * hit.half_extents.x;
            for row in 0..if house { 23 } else { 52 } {
                let y = 0.085 + row as f32 * 0.151;
                let length = 0.048 + 0.131 * (row % 2) as f32 + rng.sample() * 0.096;
                let tint = vec3(0.276, 0.126, 0.077) * (0.47 + rng.sample() * 0.52);
                let p = vec3(x - dir * length * 0.47, y, hit.center.z);
                block(
                    out,
                    p,
                    vec3(length * 0.57, 0.071, hit.half_extents.z * 0.98),
                    Quat::from_rotation_z(0.16 * (rng.sample() - 0.5)),
                    tint,
                );
            }
            if house {
                for row in 0..16 {
                    let l = 0.12 + rng.sample() * 0.38;
                    let y = 3.52 + row as f32 * 0.186;
                    let p = vec3(x - dir * l * 0.4, y, hit.center.z);
                    block(
                        out,
                        p,
                        vec3(l * 0.55, 0.081, 0.103),
                        Quat::from_rotation_z(dir * 0.45 * rng.sample()),
                        vec3(0.34, 0.237, 0.145),
                    );
                }
            }
        }
    }
}
