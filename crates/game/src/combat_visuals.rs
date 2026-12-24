mod ballistics;
mod discharge;
pub(crate) mod infantry;
pub(crate) mod viewmodel;

pub use infantry::{RemotePilotPose, append_infantry_bots, append_remote_pilots};

use glam::{Quat, Vec3};
use orbital_rebellion_engine::{
    DroppedWeaponSnapshot, DummySnapshot, FrameCombatSnapshot, LimbSocket, SceneVertex,
    TracerSnapshot, TraversalState, WeaponKind, WeaponSpec, WeaponState, traversal::MantleMotion,
};

use crate::renderer::CameraView;

// WeaponFired and TracerSnapshot copy the same two Vec3 values on the firing tick.
// Keep that association while the tracer lives, even through fast turns and dashes.
#[derive(PartialEq)]
struct FrameShot {
    frame_id: u32,
    origin: Vec3,
    end: Vec3,
}

impl FrameShot {
    fn matches(&self, tracer: &TracerSnapshot) -> bool {
        self.origin == tracer.start && self.end == tracer.end
    }
}

#[derive(Default)]
pub struct DynamicMeshes {
    impacts: ballistics::Impacts,
    pub(crate) storm_detail: bool,
    wakes: Vec<discharge::Wake>,
    frame_shots: Vec<FrameShot>,
    pub lights: [crate::renderer::PulseBank; 2],
    formation: infantry::Formation,
    infantry_muzzles: Vec<Option<Vec3>>,
    motion: viewmodel::Motion,
    eye: Vec3,
    delta: f32,
    pub particle_verts: Vec<SceneVertex>,
    pub particle_indices: Vec<u32>,
    pub world_start: u32,
    pub outlined_verts: Vec<SceneVertex>,
    pub outlined_indices: Vec<u32>,
    pub tracer_verts: Vec<SceneVertex>,
    pub tracer_indices: Vec<u32>,
}

impl DynamicMeshes {
    pub fn for_scene(scene: &orbital_rebellion_engine::SectorScene) -> Self {
        let mut meshes = Self::default();
        meshes.set_surfaces(scene);
        meshes
    }

    pub fn clear_contacts(&mut self) {
        self.frame_shots.clear();
        self.impacts.clear_bursts();
        self.wakes.clear();
        self.motion = viewmodel::Motion::default();
    }

    pub fn set_surfaces(&mut self, scene: &orbital_rebellion_engine::SectorScene) {
        self.frame_shots.clear();
        self.impacts = ballistics::Impacts::new(scene);
        self.wakes.clear();
    }

    /// Apply the impulse to the render copy only. Ease back to the IK pose
    /// before the tracer expires, even when frames are dropped.
    pub fn recoil(&self, frame: &mut FrameCombatSnapshot, tracers: &[TracerSnapshot]) {
        if self.frame_shots.is_empty() || frame.downed || frame.limb(LimbSocket::RightArm).severed {
            return;
        }
        let strength = tracers
            .iter()
            .filter(|t| {
                self.frame_shots
                    .iter()
                    .any(|s| s.frame_id == frame.frame_id && s.matches(t))
            })
            .map(|t| {
                let age = (t.age / t.lifetime.max(0.001)).clamp(0., 1.);
                (age * 6.5).min(1.) * (1. - age).powi(2)
            })
            .fold(0.0_f32, f32::max);
        let arm = &mut frame.right_arm_pose;
        let kick = (frame.ground_normal * 0.17 - arm.aim_dir * 0.37) * strength;
        arm.wrist += kick;
        arm.elbow += kick * 0.64;
    }

    pub fn frame_shot(&mut self, frame_id: u32, origin: Vec3, end: Vec3) {
        self.impacts.record(origin, end);
        let shot = FrameShot {
            frame_id,
            origin,
            end,
        };
        // Consecutive automatic shots may share the exact same stationary ray.
        if !self.frame_shots.contains(&shot) {
            self.frame_shots.push(shot);
        }
    }

    pub fn clear(&mut self) {
        self.lights = Default::default();
        self.particle_verts.clear();
        self.particle_indices.clear();
        self.world_start = 0;
        self.infantry_muzzles.clear();
        self.outlined_verts.clear();
        self.outlined_indices.clear();
        self.tracer_verts.clear();
        self.tracer_indices.clear();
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
    pub frame: Option<&'a FrameCombatSnapshot>,
    pub cockpit: bool,
    pub weapon: WeaponState,
    pub spec: &'a WeaponSpec,
    pub move_speed: f32,
    pub dt: f32,
    pub particles: u32,
    pub vertical_speed: f32,
    pub grounded: bool,
    pub traversal: TraversalState,
    pub mantle: Option<MantleMotion>,
    pub time_sec: f32,
    pub hide_viewmodel: bool,
    pub core_in_hand: bool,
}

pub fn build_combat_visuals(
    out: &mut DynamicMeshes,
    viewmodel: &ViewmodelState<'_>,
    dummies: &[DummySnapshot],
    pickups: &[DroppedWeaponSnapshot],
    tracers: &[TracerSnapshot],
    infantry: &[orbital_rebellion_engine::InfantryBotSnapshot],
) {
    out.clear();
    out.eye = viewmodel.camera.eye;
    out.delta = viewmodel.dt;

    // Only the visual origin of a local shot follows the posed muzzle.
    // Keep the simulation's hit point regardless of how the hands move.
    let muzzle = if viewmodel.hide_viewmodel {
        out.motion = viewmodel::Motion::default();
        None
    } else {
        Some(viewmodel::append(out, viewmodel))
    };

    // Alternate cameras and the shadow pass skip the first-person hands and rifle.
    out.world_start = out.outlined_indices.len() as u32;
    // Hinged courtyard target dummies.
    for dummy in dummies {
        append_target_dummy(&mut out.outlined_verts, &mut out.outlined_indices, dummy);
    }

    for pickup in pickups {
        viewmodel::pickup(out, pickup.kind, pickup.position);
    }

    append_infantry_bots(out, infantry, tracers);
    out.frame_shots
        .retain(|s| tracers.iter().any(|t| s.matches(t)));
    ballistics::advance(out, tracers, viewmodel.particles);
    discharge::advance(out);
    for (index, t) in tracers.iter().enumerate() {
        let mut shot = *t;
        let age = viewmodel.spec.fire_interval - viewmodel.weapon.fire_cooldown;
        let local = shot.weapon == viewmodel.weapon.kind
            && (shot.age - age).abs() < 0.034
            && viewmodel.weapon.fire_cooldown > 0.
            && shot.start.distance_squared(viewmodel.camera.eye) < 1.35;
        let source = if let Some(frame) = viewmodel.frame
            && out
                .frame_shots
                .iter()
                .any(|s| s.frame_id == frame.frame_id && s.matches(t))
            && let Some(kind) = frame.primary_weapon
            && !frame.downed
            && !frame.limb(LimbSocket::RightArm).severed
        {
            if viewmodel.cockpit {
                // Cockpit omits the player's external Frame. Keep the flash just
                // above the console on the right, aiming at the same world hit.
                let cam = viewmodel.camera;
                let rot = Quat::from_rotation_y(cam.yaw)
                    * Quat::from_rotation_x(cam.pitch)
                    * Quat::from_rotation_z(-cam.roll);
                shot.start = cam.eye + rot * Vec3::new(1.12, -0.88, -2.6);
                ShotSource::Cockpit
            } else {
                let (mount, rot) = crate::frame_visuals::weapon_mount(frame.right_arm_pose, kind);
                shot.start = mount + rot * Vec3::NEG_Z * crate::frame_visuals::weapon_barrel(kind);
                ShotSource::Chase
            }
        } else if let Some(pos) = out.infantry_muzzles[index] {
            shot.start = pos;
            ShotSource::World
        } else if local && let Some(pos) = muzzle {
            shot.start = pos;
            ShotSource::Pilot
        } else {
            ShotSource::World
        };
        append_tracer_ribbon(
            &mut out.tracer_verts,
            &mut out.tracer_indices,
            &shot,
            viewmodel.camera.eye,
            source,
        );
        if viewmodel.particles > 0 {
            if out.impacts.matches(t) {
                // The contact already has material-specific fragments.
                // Avoid adding the much brighter armor flash as well.
                shot.hit_target = false;
            }
            if out.storm_detail && matches!(source, ShotSource::Chase) {
                discharge::emit(out, t, &shot);
            }
            append_flashes(out, &shot, viewmodel.particles, source);
        }
    }
}

#[derive(Clone, Copy)]
enum ShotSource {
    World,
    Pilot,
    Chase,
    Cockpit,
}

impl ShotSource {
    fn frame(self) -> bool {
        matches!(self, Self::Chase | Self::Cockpit)
    }
}

fn append_flashes(
    out: &mut DynamicMeshes,
    shot: &TracerSnapshot,
    quality: u32,
    source: ShotSource,
) {
    use crate::atmosphere::quad;
    let dir = (shot.end - shot.start).normalize_or(Vec3::NEG_Z);
    let mut col = match shot.weapon {
        WeaponKind::M76MinutemanRifle => [3.4, 1.72, 0.35, 1.],
        WeaponKind::CrownCoilCarbine => [3., 0.37, 0.16, 1.],
        WeaponKind::PilotRailMusket => [0.45, 1.88, 3., 1.],
    };
    let face = (out.eye - shot.start).normalize_or(Vec3::Z);
    let right = Vec3::Y.cross(face).normalize_or(Vec3::X);
    let up = face.cross(right).normalize_or(Vec3::Y);
    let radius = match source {
        ShotSource::Pilot => 0.064,
        ShotSource::World => 0.22,
        ShotSource::Chase if out.storm_detail => 0.52,
        ShotSource::Chase => 0.69,
        ShotSource::Cockpit => 0.21,
    };
    let duration = if source.frame() { 0.113 } else { 0.064 };
    if shot.age < duration {
        let t = shot.age / duration;
        col[3] = 1. - t;
        let origin = shot.start + dir * radius * 0.45;
        let energy = (1. - t).powi(2) * if source.frame() { 2.1 } else { 0.8 };
        out.lights[0].include(
            out.eye,
            origin,
            (radius * 11.).max(1.9),
            Vec3::new(col[0], col[1], col[2]) * energy,
        );
        if source.frame() {
            // The outer corona swells as the white-hot core collapses. Ejected
            // sparks separate from the barrel with gravity during the flash.
            let size = radius * (1.7 + t);
            let mut halo = col;
            halo[3] *= 0.29;
            quad(out, origin, right * size, up * size, halo, 20);
            for i in 0..quality.min(2) * 6 {
                let angle = shot.end.z + i as f32 * 2.4;
                let (s, c) = angle.sin_cos();
                let outward = right * c + up * s;
                let reach = t * (1.15 + 0.59 * (angle * 4.).sin());
                let pos = origin
                    + (outward * (0.36 + reach) + dir * reach - up * (t * t * 0.23)) * radius;
                quad(
                    out,
                    pos,
                    outward * radius * (0.32 - t * 0.22),
                    face.cross(outward) * radius * 0.028,
                    col,
                    20,
                );
            }
        }
        quad(out, origin, right * radius, up * radius, col, 20);
        for i in 0..3 {
            let angle = i as f32 * 1.047 + shot.age * 5.;
            let (s, c) = angle.sin_cos();
            let a = (right * c + up * s) * radius;
            let b = (up * c - right * s) * radius;
            quad(out, origin, a * 1.32, b * 0.13, col, 20);
        }
        if source.frame() {
            let core = radius * (0.47 - t * 0.29);
            quad(
                out,
                origin,
                right * core,
                up * core,
                [7., 5.9, 4.7, 1. - t * t],
                20,
            );
        }
    }
    if !shot.hit_target || shot.end.distance_squared(out.eye) < 0.65 {
        return;
    }
    let age = (shot.age / shot.lifetime.max(1e-4)).clamp(0., 1.);
    let center = shot.end - dir * 0.07;
    let face = (out.eye - center).normalize_or(Vec3::Z);
    let right = Vec3::Y.cross(face).normalize_or(Vec3::X);
    let up = face.cross(right).normalize_or(Vec3::Y);
    let radius = (1. - age)
        * if source.frame() {
            if out.storm_detail { 0.83 } else { 1.16 }
        } else {
            0.44
        };
    if source.frame() {
        // A rail discharge is blue. Hot fragments of struck armor cool
        // through amber, with their own light reflected on nearby surfaces.
        col = [7.8, 4.7, 1.58, 1.];
        out.lights[0].include(
            out.eye,
            center + face * 0.5,
            4.2,
            Vec3::new(7.4, 3.5, 0.95) * (1. - age).powi(3),
        );
        for i in 0..quality.min(2) * 12 {
            let seed = i as f32 * 2.39996 + shot.end.y;
            let (sin, cos) = seed.sin_cos();
            let speed = 1.6 + 0.75 * (4.3 * seed).cos();
            let axis = (right * cos + up * sin + face * 0.45).normalize_or(right);
            let pos = center + axis * speed * age - Vec3::Y * (0.31 * age * age);
            let streak = axis * (0.036 + 0.14 * speed * (1. - age));
            let hot = [8.1, 4.25 - 3.2 * age, 1.63 * (1. - age), 1. - age];
            quad(out, pos, streak, axis.cross(face) * 0.039, hot, 20);
        }
    }
    col[3] = 1. - age;
    quad(out, center, right * radius, up * radius, col, 20);
    for i in 0..quality.min(2) * 5 {
        let seed = i as f32 * 2.4 + shot.end.x;
        let (s, c) = seed.sin_cos();
        let vel =
            (right * c + up * s) * (0.7 + 0.32 * (seed * 1.77).sin()) + up * 0.42 - dir * 0.25;
        let tip = center + vel * age - Vec3::Y * (0.28 * age * age);
        let width = vel.cross(face).normalize_or(right) * 0.025;
        quad(out, tip, vel * (1. - age) * 0.175, width, col, 20);
    }
}

// The pivot, sandbags and scoring face use the same millimetre part builder as
// the weapon rack. Only the face falls, leaving its timber footing in place.
struct PracticeTarget {
    stand: viewmodel::Part,
    board: viewmodel::Part,
}

impl PracticeTarget {
    const PIVOT: Vec3 = Vec3::new(0., 0.245, 0.);
    const BULL: [f32; 4] = [1.6, 0.79, 0.13, 1.];

    fn new() -> Self {
        use viewmodel::{BLUED, BRASS, GRAIN, INK, Part, STEEL, WALNUT};
        let p = |x: i32, y: i32, z: i32| Vec3::new(x as f32, y as f32, z as f32);
        let canvas = [[0.24, 0.17, 0.083, 1.], [0.36, 0.29, 0.168, 1.]];
        let mut stand = Part::default();
        let mut board = Part::default();
        // Iron shoes bolted through the two ends of the pivot axle.
        stand.rod(p(-363, 245, 0), p(363, 245, 0), 52., STEEL);
        for side in [-1, 1] {
            let x = 300 * side;
            stand.block(p(x, 55, 0), p(70, 55, 288), GRAIN);
            stand.block(p(x, 164, 0), p(46, 125, 60), BLUED);
            stand.rod(p(340 * side, 245, 0), p(365 * side, 245, 0), 32., BRASS);
            // Gathered canvas ends, with a cord around the neck of each bag.
            let z = 169 * side;
            for ((y, shift), sack) in [(88, -22), (230, 22)].into_iter().zip(canvas) {
                stand.rod(p(-320 + shift, y, z), p(320 + shift, y, z), 88., sack);
                for end in [-1, 1] {
                    stand.taper(
                        p(320 * end + shift, y, z),
                        p(420 * end + shift, y + 13, z),
                        88.,
                        23.,
                        sack,
                    );
                    stand.rod(
                        p(410 * end + shift, y + 12, z),
                        p(432 * end + shift, y + 14, z),
                        32.,
                        GRAIN,
                    );
                    stand.taper(
                        p(430 * end + shift, y + 14, z),
                        p(460 * end + shift, y + 24, z),
                        20.,
                        46.,
                        sack,
                    );
                }
            }
            board.block(p(179 * side, 593, 0), p(57, 593, 57), WALNUT);
            board.block(p(179 * side, 74, 0), p(61, 90, 61), BLUED);
            board.block(p(179 * side, 181, 0), p(62, 14, 62), BRASS);
        }
        // Broad painted scoring rings on both faces, with a brass retaining rim.
        let navy = [0.019, 0.046, 0.114, 1.];
        let red = [0.73, 0.038, 0.023, 1.];
        let cream = [0.89, 0.81, 0.67, 1.];
        board.rod(p(0, 1065, -80), p(0, 1065, 80), 487., INK);
        for side in [-1, 1] {
            board.block(p(0, 397, side * 66), p(287, 92, 24), navy);
            for y in [341, 455] {
                board.block(p(0, y, side * 93), p(288, 11, 4), cream);
            }
            board.block(p(0, 397, side * 93), p(288, 27, 4), red);
            for x in [-179, 179] {
                board.rod(p(x, 397, side * 96), p(x, 397, side * 107), 17., BRASS);
            }
            let mut depth = 80;
            for (radius, paint) in [
                (480., BRASS),
                (467., navy),
                (396., cream),
                (328., red),
                (248., cream),
                (181., navy),
                (112., red),
                (60., Self::BULL),
            ] {
                board.rod(
                    p(0, 1065, depth * side),
                    p(0, 1065, (depth + 6) * side),
                    radius,
                    paint,
                );
                depth += 6;
            }
        }
        let mut stand = stand.finish(false);
        for v in &mut stand.vertices {
            if canvas.contains(&v.color) {
                v.material_id = 18;
            }
        }
        Self {
            stand,
            board: board.finish(false),
        }
    }
}

fn append_target_dummy(
    verts: &mut Vec<SceneVertex>,
    indices: &mut Vec<u32>,
    dummy: &DummySnapshot,
) {
    static TARGET: std::sync::OnceLock<PracticeTarget> = std::sync::OnceLock::new();
    let target = TARGET.get_or_init(PracticeTarget::new);
    target
        .stand
        .place_on_buffers(verts, indices, dummy.position, Quat::IDENTITY, 0.001);

    let flash = (dummy.hit_flash / 0.14).clamp(0., 1.);
    let angle = if dummy.destroyed {
        let fall = (dummy.destroyed_age / 0.38).clamp(0., 1.);
        let impact = (dummy.destroyed_age - 0.38).max(0.);
        -1.64 * fall * fall + 0.15 * (impact * 22.).sin().abs() * (-impact * 9.).exp()
    } else {
        -0.056 * (std::f32::consts::PI * flash).sin()
    };
    let start = verts.len();
    target.board.place_on_buffers(
        verts,
        indices,
        dummy.position + PracticeTarget::PIVOT,
        Quat::from_rotation_x(angle),
        0.001,
    );
    let health = dummy.health / dummy.max_health.max(1.);
    if flash > 0. || health <= 0.6 {
        for v in &mut verts[start..] {
            if v.color == PracticeTarget::BULL {
                v.color = if dummy.destroyed {
                    viewmodel::INK
                } else if health <= 0.3 {
                    [2.1, 0.035, 0.018, 1.]
                } else if health <= 0.6 {
                    [2.1, 0.34, 0.018, 1.]
                } else {
                    PracticeTarget::BULL
                };
            }
            v.color[0] += flash * 1.6;
            v.color[1] += flash * 0.73;
            v.color[2] += flash * 0.24;
        }
    }
}

fn append_tracer_ribbon(
    verts: &mut Vec<SceneVertex>,
    indices: &mut Vec<u32>,
    tracer: &TracerSnapshot,
    camera_eye: Vec3,
    source: ShotSource,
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
        WeaponKind::PilotRailMusket => (0.04, [0.55, 1.65, 2.7, 1.0]),
        WeaponKind::CrownCoilCarbine => (0.016, [2.5, 0.47, 0.27, 1.0]),
        WeaponKind::M76MinutemanRifle => (0.018, [2.6, 1.41, 0.34, 1.0]),
    };
    let half_w = base_half_w
        * fade
        * match source {
            ShotSource::Chase => 2.2,
            ShotSource::Cockpit => 0.55,
            _ => 1.,
        };
    // Keep the arc attached to the moving weapon while the core burns,
    // then let its tail retreat toward the actual hit.
    let tail = if source.frame() {
        ((t - 0.55) / 0.45).max(0.)
    } else {
        t
    };
    let start = tracer.start.lerp(tracer.end, tail * tail);
    let mid = (start + tracer.end) * 0.5;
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
        start - side,
        start + side,
        tracer.end + side,
        tracer.end - side,
    ];
    for c in corners {
        verts.push(SceneVertex {
            position: c.to_array(),
            normal: n,
            color,
            outline_normal: n,
            uv: [0.0; 2],
            material_id: 0,
        });
    }
    indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
}

/// Appends an oriented box with independent face normals.
pub(crate) fn append_oriented_box(
    verts: &mut Vec<SceneVertex>,
    indices: &mut Vec<u32>,
    center: Vec3,
    rot: Quat,
    half: Vec3,
    color: [f32; 4],
) {
    // Transform each of the eight corners once, sharing the outline normals
    // between adjacent plates while keeping their lighting normals discrete.
    let basis = glam::Mat3::from_quat(rot);
    let corners: [([f32; 3], [f32; 3]); 8] = std::array::from_fn(|i| {
        let sign = |mask: usize| if i & mask == 0 { -1. } else { 1. };
        let v = Vec3::new(sign(1), sign(2), sign(4));
        (
            (center + basis * (v * half)).to_array(),
            (basis * v * 0.577_350_26).to_array(),
        )
    });
    for (normal, face) in [
        (basis.x_axis, [5, 1, 3, 7]),
        (-basis.x_axis, [0, 4, 6, 2]),
        (basis.y_axis, [6, 7, 3, 2]),
        (-basis.y_axis, [0, 1, 5, 4]),
        (basis.z_axis, [4, 5, 7, 6]),
        (-basis.z_axis, [1, 0, 2, 3]),
    ] {
        let base = verts.len() as u32;
        for index in face {
            let (position, outline_normal) = corners[index];
            verts.push(SceneVertex {
                position,
                normal: normal.to_array(),
                color,
                outline_normal,
                uv: [0.; 2],
                material_id: 0,
            });
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use orbital_rebellion_engine::WeaponCatalog;

    #[test]
    fn rotated_plates_keep_outward_winding_and_outline_normals() {
        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        let center = Vec3::new(5., -2., 4.);
        append_oriented_box(
            &mut vertices,
            &mut indices,
            center,
            Quat::from_rotation_x(0.6),
            Vec3::new(3., 2., 1.),
            [1.; 4],
        );
        for face in indices.as_chunks::<3>().0 {
            let a = vertices[face[0] as usize];
            let point = |i: u32| Vec3::from_array(vertices[i as usize].position);
            let p = point(face[0]);
            let normal = (point(face[1]) - p).cross(point(face[2]) - p).normalize();
            assert!(normal.dot(Vec3::from_array(a.normal)) > 0.999);
            assert!(normal.dot(p - center) > 0.);
            assert!(normal.dot(Vec3::from_array(a.outline_normal)) > 0.5);
        }
    }

    #[test]
    fn practice_target_fits_its_hitbox_and_falls_to_the_ground() {
        let mut dummy = DummySnapshot {
            id: 1,
            name: String::new(),
            position: Vec3::ZERO,
            half_extents: orbital_rebellion_engine::DUMMY_HALF_EXTENTS,
            health: 50.,
            max_health: 50.,
            destroyed: false,
            hit_flash: 0.,
            destroyed_age: 0.,
        };
        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        append_target_dummy(&mut vertices, &mut indices, &dummy);
        for v in &vertices {
            let mut vertex = Vec3::from_array(v.position);
            vertex.y -= dummy.half_extents.y;
            assert!(
                vertex
                    .abs()
                    .cmple(dummy.half_extents + Vec3::splat(1e-5))
                    .all()
            );
        }
        dummy.destroyed = true;
        dummy.destroyed_age = 2.;
        dummy.health = 0.;
        vertices.clear();
        indices.clear();
        append_target_dummy(&mut vertices, &mut indices, &dummy);
        assert!(
            vertices
                .iter()
                .all(|v| (-1e-5..0.36).contains(&v.position[1]))
        );
        assert!(vertices.iter().any(|v| v.position[2] < -1.5));
    }

    #[test]
    fn frame_shots_follow_the_visual_gun_without_retargeting_the_hit() {
        use orbital_rebellion_engine::{FrameModelKind, FrameTuning, FrameWeaponKind};
        let mut frame = FrameCombatSnapshot::new(
            8,
            FrameModelKind::Minuteman,
            Vec3::ZERO,
            0.,
            &FrameTuning::default(),
        );
        frame.primary_weapon = Some(FrameWeaponKind::FrameRailMusket);
        frame.right_arm_pose.elbow = Vec3::new(1., 2., -1.);
        frame.right_arm_pose.wrist = Vec3::new(1., 2., -2.);
        frame.right_arm_pose.aim_dir = Vec3::NEG_Z;
        let catalog = WeaponCatalog::default();
        let spec = &catalog.weapons[0];
        let mut vm = ViewmodelState {
            camera: CameraView {
                eye: Vec3::ZERO,
                yaw: 0.,
                pitch: 0.,
                roll: 0.,
            },
            frame: Some(&frame),
            cockpit: false,
            weapon: WeaponState::from_spec(spec),
            spec,
            move_speed: 0.,
            dt: 1. / 60.,
            particles: 2,
            vertical_speed: 0.,
            grounded: true,
            traversal: TraversalState::Grounded,
            mantle: None,
            time_sec: 0.,
            hide_viewmodel: true,
            core_in_hand: false,
        };
        let shot = TracerSnapshot {
            start: Vec3::new(1.5, 2., -2.),
            end: Vec3::new(0., 0., -65.),
            age: 0.04,
            lifetime: 0.14,
            weapon: WeaponKind::PilotRailMusket,
            hit_target: true,
        };
        let mut meshes = DynamicMeshes::default();
        let edge = |meshes: &DynamicMeshes, i: usize| {
            (Vec3::from_array(meshes.tracer_verts[i].position)
                + Vec3::from_array(meshes.tracer_verts[i + 1].position))
                * 0.5
        };
        // An unrelated world shot of the same kind must keep its own origin.
        build_combat_visuals(&mut meshes, &vm, &[], &[], &[shot], &[]);
        assert!(
            edge(&meshes, 0).distance(
                shot.start
                    .lerp(shot.end, (shot.age / shot.lifetime).powi(2))
            ) < 1e-4
        );
        meshes.frame_shot(frame.frame_id, shot.start, shot.end);
        let mut recoiling = frame;
        meshes.recoil(&mut recoiling, &[shot]);
        assert!(
            recoiling
                .right_arm_pose
                .wrist
                .distance(frame.right_arm_pose.wrist)
                > 0.01
        );
        assert_eq!(
            recoiling.right_arm_pose.aim_dir,
            frame.right_arm_pose.aim_dir
        );
        let mut recovered = frame;
        meshes.recoil(
            &mut recovered,
            &[TracerSnapshot {
                age: shot.lifetime,
                ..shot
            }],
        );
        assert_eq!(recovered.right_arm_pose.wrist, frame.right_arm_pose.wrist);
        build_combat_visuals(&mut meshes, &vm, &[], &[], &[shot], &[]);
        let (anchor, rotation) = crate::frame_visuals::weapon_mount(
            frame.right_arm_pose,
            FrameWeaponKind::FrameRailMusket,
        );
        let barrel = crate::frame_visuals::weapon_barrel(FrameWeaponKind::FrameRailMusket);
        assert!((barrel - 2.555).abs() < 1e-4);
        assert!(edge(&meshes, 0).distance(anchor + rotation * Vec3::NEG_Z * barrel) < 1e-4);
        assert!(edge(&meshes, 2).distance(shot.end) < 1e-4);
        assert!(!meshes.particle_verts.is_empty());
        for kind in [
            FrameWeaponKind::FoundryBreachCannon,
            FrameWeaponKind::AegisSiegeProjector,
        ] {
            let mut hammer = frame;
            hammer.primary_weapon = Some(kind);
            crate::frame_visuals::brace_weapon(&mut hammer, 0.);
            let hammer_vm = ViewmodelState {
                frame: Some(&hammer),
                ..vm
            };
            build_combat_visuals(&mut meshes, &hammer_vm, &[], &[], &[shot], &[]);
            let (center, rot) = crate::frame_visuals::hammer_center(hammer.right_arm_pose);
            let bore = center + rot * Vec3::new(0., 0.173, -2.256);
            assert!(edge(&meshes, 0).distance(bore) < 1e-4);
            assert!(edge(&meshes, 2).distance(shot.end) < 1e-4);
        }
        vm.cockpit = true;
        build_combat_visuals(&mut meshes, &vm, &[], &[], &[shot], &[]);
        let muzzle = edge(&meshes, 0);
        assert!(muzzle.x > 0. && muzzle.y < 0. && muzzle.z < 0.);
        assert!(edge(&meshes, 2).distance(shot.end) < 1e-4);
        build_combat_visuals(&mut meshes, &vm, &[], &[], &[], &[]);
        assert!(meshes.frame_shots.is_empty());
        assert!(meshes.particle_verts.is_empty());
    }

    #[test]
    fn viewmodels_and_sparks_are_finite_and_respect_graphics_settings() {
        let mut out = DynamicMeshes::default();
        let camera = CameraView {
            eye: Vec3::ZERO,
            yaw: 0.,
            pitch: 0.,
            roll: 0.,
        };
        for spec in &WeaponCatalog::default().weapons {
            let mut weapon = WeaponState::from_spec(spec);
            weapon.fire_cooldown = spec.fire_interval;
            weapon.recoil_kick = spec.recoil_kick;
            let shot = TracerSnapshot {
                start: Vec3::NEG_Z * 0.6,
                end: Vec3::NEG_Z * 9.,
                age: 0.,
                lifetime: 0.14,
                weapon: spec.kind,
                hit_target: true,
            };
            let mut vm = ViewmodelState {
                camera,
                frame: None,
                cockpit: false,
                weapon,
                spec,
                move_speed: 0.,
                dt: 1. / 60.,
                particles: 2,
                vertical_speed: 0.,
                grounded: true,
                traversal: TraversalState::Grounded,
                mantle: None,
                time_sec: 0.,
                hide_viewmodel: false,
                core_in_hand: false,
            };
            build_combat_visuals(&mut out, &vm, &[], &[], &[shot], &[]);
            assert!(!out.particle_verts.is_empty());
            assert!(
                out.particle_verts
                    .iter()
                    .all(|v| Vec3::from_array(v.position).is_finite())
            );
            assert!(
                out.outlined_verts
                    .iter()
                    .all(|v| Vec3::from_array(v.position).is_finite()
                        && Vec3::from_array(v.normal).is_finite())
            );
            assert!(
                out.outlined_indices
                    .iter()
                    .all(|i| (*i as usize) < out.outlined_verts.len())
            );
            vm.particles = 0;
            vm.hide_viewmodel = true;
            build_combat_visuals(&mut out, &vm, &[], &[], &[shot], &[]);
            assert!(out.particle_verts.is_empty());
            assert!(out.outlined_verts.is_empty());
            assert!(!out.tracer_indices.is_empty());
        }
    }
}
