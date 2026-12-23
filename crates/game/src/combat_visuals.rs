use glam::{Quat, Vec3};
use orbital_rebellion_engine::{
    ChassisPowerState, DroppedWeaponSnapshot, DummySnapshot, Faction, FrameSnapshot,
    InfantryBotSnapshot, SceneVertex, TracerSnapshot, WeaponKind, WeaponSpec, WeaponState,
    traversal::look_direction,
};

use crate::renderer::CameraView;

#[derive(Default)]
pub struct DynamicMeshes {
    pub outlined_verts: Vec<SceneVertex>,
    pub outlined_indices: Vec<u32>,
    pub tracer_verts: Vec<SceneVertex>,
    pub tracer_indices: Vec<u32>,
}

impl DynamicMeshes {
    pub fn clear(&mut self) {
        self.outlined_verts.clear();
        self.outlined_indices.clear();
        self.tracer_verts.clear();
        self.tracer_indices.clear();
    }
}

/// Appends crisp 1.8m Infantry bot silhouettes (knee-height scale next to 7m Tactical Frames).
pub fn append_infantry_bots(out: &mut DynamicMeshes, bots: &[InfantryBotSnapshot]) {
    for bot in bots {
        if !bot.alive {
            continue;
        }
        let rot = Quat::from_rotation_y(bot.yaw);
        let (coat, trim) = match bot.faction {
            Faction::ContinentalMilitia => ([0.18, 0.28, 0.44, 1.0], [0.76, 0.64, 0.42, 1.0]),
            Faction::OrbitalCrown => ([0.88, 0.87, 0.84, 1.0], [0.74, 0.16, 0.18, 1.0]),
        };
        // Torso, head, legs, and short rifle bar.
        append_oriented_box(
            &mut out.outlined_verts,
            &mut out.outlined_indices,
            bot.position + Vec3::Y * 1.02,
            rot,
            Vec3::new(0.24, 0.36, 0.16),
            coat,
        );
        append_oriented_box(
            &mut out.outlined_verts,
            &mut out.outlined_indices,
            bot.position + Vec3::Y * 1.58,
            rot,
            Vec3::new(0.16, 0.18, 0.16),
            trim,
        );
        append_oriented_box(
            &mut out.outlined_verts,
            &mut out.outlined_indices,
            bot.position + Vec3::Y * 0.36,
            rot,
            Vec3::new(0.20, 0.36, 0.14),
            [0.20, 0.20, 0.22, 1.0],
        );
        append_oriented_box(
            &mut out.outlined_verts,
            &mut out.outlined_indices,
            bot.position + rot * Vec3::new(0.24, 1.08, -0.34),
            rot,
            Vec3::new(0.05, 0.06, 0.34),
            [0.16, 0.18, 0.20, 1.0],
        );
    }
}

/// Appends distinct ally capsules for connected remote human Pilots in online skirmish.
pub fn append_remote_pilots(out: &mut DynamicMeshes, poses: &[(Vec3, f32)]) {
    for &(pos, yaw) in poses {
        let rot = Quat::from_rotation_y(yaw);
        append_oriented_box(
            &mut out.outlined_verts,
            &mut out.outlined_indices,
            pos + Vec3::Y * 0.96,
            rot,
            Vec3::new(0.26, 0.40, 0.18),
            [0.24, 0.62, 0.86, 1.0],
        );
        append_oriented_box(
            &mut out.outlined_verts,
            &mut out.outlined_indices,
            pos + Vec3::Y * 1.56,
            rot,
            Vec3::new(0.18, 0.19, 0.18),
            [0.95, 0.80, 0.34, 1.0],
        );
    }
}

/// Appends the colossal vertical golden-blue Rail-Musket pillar beam for the Star-Fort finale.
pub fn append_skyward_rail_beam(
    out: &mut DynamicMeshes,
    beam: orbital_rebellion_engine::SkywardBeamSnapshot,
    time_sec: f32,
) {
    let center = (beam.origin + beam.apex) * 0.5;
    let half_h = (beam.apex.y - beam.origin.y).abs() * 0.5;
    let pulse = 1.0 + (time_sec * 24.0).sin() * 0.14;
    // Outer golden sheath
    append_oriented_box(
        &mut out.tracer_verts,
        &mut out.tracer_indices,
        center,
        Quat::IDENTITY,
        Vec3::new(1.55 * pulse, half_h, 1.55 * pulse),
        [0.98, 0.78, 0.28, 0.85],
    );
    // Inner blazing cyan-white core
    append_oriented_box(
        &mut out.tracer_verts,
        &mut out.tracer_indices,
        center,
        Quat::IDENTITY,
        Vec3::new(0.72 * pulse, half_h, 0.72 * pulse),
        [0.62, 0.92, 1.0, 1.0],
    );
}

pub struct ViewmodelState<'a> {
    pub camera: CameraView,
    pub weapon: WeaponState,
    pub spec: &'a WeaponSpec,
    pub move_speed: f32,
    pub grounded: bool,
    pub time_sec: f32,
    pub hide_viewmodel: bool,
}

pub fn build_combat_visuals(
    out: &mut DynamicMeshes,
    viewmodel: &ViewmodelState<'_>,
    dummies: &[DummySnapshot],
    pickups: &[DroppedWeaponSnapshot],
    tracers: &[TracerSnapshot],
    frames: &[FrameSnapshot],
    skip_frame_id: Option<u32>,
) {
    out.clear();

    // 1. Armored courtyard target dummies.
    for dummy in dummies {
        append_target_dummy(&mut out.outlined_verts, &mut out.outlined_indices, dummy);
    }

    // 2. Dropped field weapon pickups with gentle bob/spin.
    for pickup in pickups {
        let bob = (viewmodel.time_sec * 2.4 + pickup.id as f32).sin() * 0.05;
        let rot = Quat::from_rotation_y(viewmodel.time_sec * 0.8 + pickup.id as f32)
            * Quat::from_rotation_z(-0.22);
        let center = pickup.position + Vec3::Y * (0.28 + bob);
        append_weapon_model(
            &mut out.outlined_verts,
            &mut out.outlined_indices,
            pickup.kind,
            center,
            rot,
            1.15,
        );
    }

    // 2b. Tactical Frame sternum Lantern Core indicator (glowing amber when powered, dark cradle when inert).
    for frame in frames {
        if skip_frame_id == Some(frame.id) {
            continue;
        }
        let rot = Quat::from_rotation_y(frame.yaw);
        let chest_pos = frame.position + rot * Vec3::new(0.0, 4.45, -0.78);
        match frame.power {
            ChassisPowerState::Powered { .. } => {
                let pulse = 0.85 + 0.15 * (viewmodel.time_sec * 5.0).sin();
                append_oriented_box(
                    &mut out.outlined_verts,
                    &mut out.outlined_indices,
                    chest_pos,
                    rot,
                    Vec3::new(0.24, 0.30, 0.20),
                    [0.98 * pulse, 0.72 * pulse, 0.18 * pulse, 1.0],
                );
            }
            ChassisPowerState::Inert => {
                append_oriented_box(
                    &mut out.outlined_verts,
                    &mut out.outlined_indices,
                    chest_pos,
                    rot,
                    Vec3::new(0.22, 0.28, 0.16),
                    [0.10, 0.11, 0.13, 1.0],
                );
            }
        }
    }

    // 3. First-person weapon viewmodel anchored to camera orientation (hidden while piloting a Frame).
    if !viewmodel.hide_viewmodel {
        let forward = look_direction(viewmodel.camera.yaw, viewmodel.camera.pitch);
        let base_up = Quat::from_axis_angle(forward, viewmodel.camera.roll) * Vec3::Y;
        let right = forward.cross(base_up).normalize_or(Vec3::X);
        let up = right.cross(forward).normalize_or(Vec3::Y);

        let bob_amp = if viewmodel.grounded {
            (viewmodel.move_speed / 9.2).clamp(0.0, 1.0) * 0.014
        } else {
            0.0
        };
        let bob_x = (viewmodel.time_sec * 8.5).cos() * bob_amp;
        let bob_y = (viewmodel.time_sec * 17.0).sin().abs() * bob_amp;
        let reload_t = if viewmodel.spec.reload_duration > 0.0 {
            (viewmodel.weapon.reload_remaining / viewmodel.spec.reload_duration).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let reload_dip = (reload_t * std::f32::consts::PI).sin();

        // Offset far enough past near plane (0.1m) so long stocks like PilotRailMusket never clip on recoil.
        let model_pos = viewmodel.camera.eye
            + forward * (0.58 - viewmodel.weapon.recoil_kick)
            + right * (0.24 + bob_x)
            + up * (-0.19 - bob_y - reload_dip * 0.14);

        let cam_basis = glam::Mat3::from_cols(right, up, -forward);
        let cam_rot = Quat::from_mat3(&cam_basis)
            * Quat::from_rotation_x(viewmodel.weapon.recoil_kick * 1.15 - reload_dip * 0.55)
            * Quat::from_rotation_z(reload_dip * 0.25);

        append_weapon_model(
            &mut out.outlined_verts,
            &mut out.outlined_indices,
            viewmodel.weapon.kind,
            model_pos,
            cam_rot,
            1.0,
        );
    }

    // 4. Camera-facing tracer ribbons (unoutlined toon pass).
    for tracer in tracers {
        append_tracer_ribbon(
            &mut out.tracer_verts,
            &mut out.tracer_indices,
            tracer,
            viewmodel.camera.eye,
        );
    }
}

fn append_target_dummy(verts: &mut Vec<SceneVertex>, indices: &mut Vec<u32>, dummy: &DummySnapshot) {
    let flash = dummy.hit_flash > 0.0;
    let armor_col = if flash {
        [0.98, 0.90, 0.72, 1.0]
    } else {
        [0.74, 0.72, 0.68, 1.0]
    };
    let trim_col = if flash {
        [1.0, 0.95, 0.80, 1.0]
    } else {
        [0.54, 0.18, 0.15, 1.0]
    };
    let dark_col = [0.18, 0.19, 0.22, 1.0];
    let base = dummy.position;

    if dummy.destroyed {
        // Collapsed armored debris on the ground + brief glowing ember cubes.
        append_oriented_box(
            verts,
            indices,
            base + Vec3::new(0.0, 0.12, 0.0),
            Quat::IDENTITY,
            Vec3::new(0.32, 0.12, 0.26),
            dark_col,
        );
        append_oriented_box(
            verts,
            indices,
            base + Vec3::new(0.22, 0.16, -0.35),
            Quat::from_rotation_y(0.6) * Quat::from_rotation_x(1.32),
            Vec3::new(0.36, 0.14, 0.24),
            armor_col,
        );
        append_oriented_box(
            verts,
            indices,
            base + Vec3::new(-0.28, 0.14, -0.45),
            Quat::from_rotation_y(-0.8) * Quat::from_rotation_z(0.5),
            Vec3::new(0.16, 0.14, 0.16),
            trim_col,
        );
        if dummy.destroyed_age < 0.85 {
            let spark_h = (0.3 + dummy.destroyed_age * 1.4).min(1.5);
            let s = (1.0 - dummy.destroyed_age / 0.85) * 0.09;
            append_oriented_box(
                verts,
                indices,
                base + Vec3::new(0.18, spark_h, -0.10),
                Quat::from_rotation_y(dummy.destroyed_age * 6.0),
                Vec3::splat(s),
                [1.0, 0.72, 0.22, 1.0],
            );
            append_oriented_box(
                verts,
                indices,
                base + Vec3::new(-0.18, spark_h * 0.8, 0.12),
                Quat::from_rotation_x(dummy.destroyed_age * 5.0),
                Vec3::splat(s * 0.85),
                [1.0, 0.45, 0.14, 1.0],
            );
        }
        return;
    }

    // Health-tinted chest stripe shows damage state clearly from across the courtyard.
    let hp_ratio = (dummy.health / dummy.max_health.max(1.0)).clamp(0.0, 1.0);
    let stripe_col = if flash {
        [1.0, 0.96, 0.85, 1.0]
    } else if hp_ratio > 0.6 {
        [0.86, 0.68, 0.24, 1.0]
    } else if hp_ratio > 0.3 {
        [0.92, 0.42, 0.14, 1.0]
    } else {
        [0.88, 0.16, 0.14, 1.0]
    };

    // Base plinth + central post.
    append_oriented_box(
        verts,
        indices,
        base + Vec3::Y * 0.10,
        Quat::IDENTITY,
        Vec3::new(0.46, 0.10, 0.32),
        dark_col,
    );
    append_oriented_box(
        verts,
        indices,
        base + Vec3::Y * 0.50,
        Quat::IDENTITY,
        Vec3::new(0.11, 0.40, 0.11),
        dark_col,
    );
    // Armored torso plate + pauldrons.
    append_oriented_box(
        verts,
        indices,
        base + Vec3::Y * 1.02,
        Quat::IDENTITY,
        Vec3::new(0.32, 0.38, 0.18),
        armor_col,
    );
    append_oriented_box(
        verts,
        indices,
        base + Vec3::new(0.0, 1.06, 0.19),
        Quat::IDENTITY,
        Vec3::new(0.24, 0.11, 0.03),
        stripe_col,
    );
    append_oriented_box(
        verts,
        indices,
        base + Vec3::new(-0.38, 1.18, 0.0),
        Quat::IDENTITY,
        Vec3::new(0.11, 0.19, 0.17),
        trim_col,
    );
    append_oriented_box(
        verts,
        indices,
        base + Vec3::new(0.38, 1.18, 0.0),
        Quat::IDENTITY,
        Vec3::new(0.11, 0.19, 0.17),
        trim_col,
    );
    // Head target plate.
    append_oriented_box(
        verts,
        indices,
        base + Vec3::Y * 1.62,
        Quat::IDENTITY,
        Vec3::new(0.16, 0.18, 0.16),
        armor_col,
    );
    append_oriented_box(
        verts,
        indices,
        base + Vec3::new(0.0, 1.64, 0.17),
        Quat::IDENTITY,
        Vec3::new(0.12, 0.04, 0.02),
        [0.95, 0.22, 0.18, 1.0],
    );
}

fn append_weapon_model(
    verts: &mut Vec<SceneVertex>,
    indices: &mut Vec<u32>,
    kind: WeaponKind,
    origin: Vec3,
    rot: Quat,
    scale: f32,
) {
    let place = |local: Vec3, half: Vec3, color: [f32; 4]| {
        (origin + rot * (local * scale), half * scale, color)
    };
    let parts: &[(Vec3, Vec3, [f32; 4])] = match kind {
        WeaponKind::M76MinutemanRifle => {
            // Colonial walnut bullpup stock + matte blued steel receiver/barrel + brass rear sight.
            &[
                (Vec3::new(0.0, -0.02, 0.12), Vec3::new(0.032, 0.052, 0.17), [0.40, 0.22, 0.11, 1.0]),
                (Vec3::new(0.0, 0.022, -0.02), Vec3::new(0.028, 0.032, 0.18), [0.19, 0.21, 0.25, 1.0]),
                (Vec3::new(0.0, 0.018, -0.25), Vec3::new(0.015, 0.015, 0.12), [0.14, 0.16, 0.19, 1.0]),
                (Vec3::new(0.0, 0.062, 0.02), Vec3::new(0.016, 0.016, 0.055), [0.76, 0.59, 0.24, 1.0]),
                (Vec3::new(0.0, -0.08, 0.14), Vec3::new(0.018, 0.058, 0.038), [0.22, 0.24, 0.28, 1.0]),
            ]
        }
        WeaponKind::CrownCoilCarbine => {
            // Orbital Crown porcelain-white shroud + satin graphite frame + crimson trim + copper coil.
            &[
                (Vec3::new(0.0, -0.01, 0.09), Vec3::new(0.030, 0.044, 0.14), [0.88, 0.87, 0.84, 1.0]),
                (Vec3::new(0.0, 0.022, -0.04), Vec3::new(0.025, 0.028, 0.16), [0.24, 0.25, 0.28, 1.0]),
                (Vec3::new(0.0, 0.020, -0.20), Vec3::new(0.020, 0.020, 0.08), [0.78, 0.42, 0.18, 1.0]),
                (Vec3::new(0.0, 0.056, -0.02), Vec3::new(0.018, 0.014, 0.07), [0.74, 0.16, 0.18, 1.0]),
                (Vec3::new(0.0, -0.072, 0.08), Vec3::new(0.016, 0.050, 0.032), [0.82, 0.66, 0.28, 1.0]),
            ]
        }
        WeaponKind::PilotRailMusket => {
            // Long walnut stock + twin magnetic steel rails + glowing brass capacitor core.
            &[
                (Vec3::new(0.0, -0.022, 0.16), Vec3::new(0.030, 0.046, 0.18), [0.42, 0.24, 0.12, 1.0]),
                (Vec3::new(-0.020, 0.022, -0.18), Vec3::new(0.009, 0.016, 0.24), [0.20, 0.23, 0.28, 1.0]),
                (Vec3::new(0.020, 0.022, -0.18), Vec3::new(0.009, 0.016, 0.24), [0.20, 0.23, 0.28, 1.0]),
                (Vec3::new(0.0, 0.018, -0.06), Vec3::new(0.014, 0.024, 0.09), [0.88, 0.70, 0.26, 1.0]),
                (Vec3::new(0.0, 0.056, 0.05), Vec3::new(0.014, 0.018, 0.07), [0.76, 0.60, 0.24, 1.0]),
            ]
        }
    };
    for &(local, half, color) in parts {
        let (c, h, col) = place(local, half, color);
        append_oriented_box(verts, indices, c, rot, h, col);
    }
}

fn append_tracer_ribbon(
    verts: &mut Vec<SceneVertex>,
    indices: &mut Vec<u32>,
    tracer: &TracerSnapshot,
    camera_eye: Vec3,
) {
    let dir = tracer.end - tracer.start;
    let len = dir.length();
    if len < 0.05 {
        return;
    }
    let dir_n = dir / len;
    let t = (tracer.age / tracer.lifetime.max(1e-4)).clamp(0.0, 1.0);
    let fade = 1.0 - t;
    let (base_half_w, color) = match tracer.weapon {
        WeaponKind::PilotRailMusket => (0.045, [0.55, 0.88, 1.0, 1.0]),
        WeaponKind::CrownCoilCarbine => (0.018, [1.0, 0.42, 0.36, 1.0]),
        WeaponKind::M76MinutemanRifle => (0.024, [1.0, 0.86, 0.42, 1.0]),
    };
    let half_w = base_half_w * fade;
    let mid = (tracer.start + tracer.end) * 0.5;
    let to_cam = (camera_eye - mid).normalize_or(Vec3::Y);
    let cross = dir_n.cross(to_cam);
    let side_dir = if cross.length_squared() > 1e-4 {
        cross.normalize()
    } else {
        let ref_up = if dir_n.y.abs() > 0.92 {
            Vec3::Z
        } else {
            Vec3::Y
        };
        dir_n.cross(ref_up).normalize_or(Vec3::X)
    };
    let side = side_dir * half_w;
    let n = to_cam.to_array();
    let base = verts.len() as u32;
    let corners = [
        tracer.start - side,
        tracer.start + side,
        tracer.end + side,
        tracer.end - side,
    ];
    for c in corners {
        verts.push(SceneVertex {
            position: c.to_array(),
            normal: n,
            color,
            outline_normal: n,
        });
    }
    indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
}

/// Appends an oriented cel-shaded box with averaged corner outline normals for watertight ink hulls.
pub(crate) fn append_oriented_box(
    verts: &mut Vec<SceneVertex>,
    indices: &mut Vec<u32>,
    center: Vec3,
    rot: Quat,
    half: Vec3,
    color: [f32; 4],
) {
    let faces: [([f32; 3], [[f32; 3]; 4]); 6] = [
        ([1.0, 0.0, 0.0], [[1.0, -1.0, 1.0], [1.0, -1.0, -1.0], [1.0, 1.0, -1.0], [1.0, 1.0, 1.0]]),
        ([-1.0, 0.0, 0.0], [[-1.0, -1.0, -1.0], [-1.0, -1.0, 1.0], [-1.0, 1.0, 1.0], [-1.0, 1.0, -1.0]]),
        ([0.0, 1.0, 0.0], [[-1.0, 1.0, 1.0], [1.0, 1.0, 1.0], [1.0, 1.0, -1.0], [-1.0, 1.0, -1.0]]),
        ([0.0, -1.0, 0.0], [[-1.0, -1.0, -1.0], [1.0, -1.0, -1.0], [1.0, -1.0, 1.0], [-1.0, -1.0, 1.0]]),
        ([0.0, 0.0, 1.0], [[-1.0, -1.0, 1.0], [1.0, -1.0, 1.0], [1.0, 1.0, 1.0], [-1.0, 1.0, 1.0]]),
        ([0.0, 0.0, -1.0], [[1.0, -1.0, -1.0], [-1.0, -1.0, -1.0], [-1.0, 1.0, -1.0], [1.0, 1.0, -1.0]]),
    ];

    for (ln, corners) in faces {
        let wn = (rot * Vec3::from_array(ln)).normalize_or(Vec3::Y).to_array();
        let base = verts.len() as u32;
        for lc in corners {
            let local_p = Vec3::from_array(lc) * half;
            let wp = center + rot * local_p;
            let smooth_n = (rot * Vec3::from_array(lc).normalize()).to_array();
            verts.push(SceneVertex {
                position: wp.to_array(),
                normal: wn,
                color,
                outline_normal: smooth_n,
            });
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
}
