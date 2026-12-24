//! The right hand always carries the receiver. The left cuff carries a cable
//! winch and can leave the fore-end independently of the magazine animation.

use super::{
    BLUED, BRASS, BUFF, DynamicMeshes, INK, LEATHER, OnceLock, Part, Quat, STEEL, Vec3,
    ViewmodelState, append_oriented_box, p, smooth,
};
use orbital_rebellion_engine::{TraversalState, traversal::MantleMotion};

// Glove landmarks in receiver-local millimetres.
const WRIST: Vec3 = Vec3::new(-57., -101., -188.);
const ELBOW: Vec3 = Vec3::new(-337., -323., 39.);
const GUIDE: Vec3 = Vec3::new(-116., -73., -280.);

pub(super) struct Support {
    pub receiver: Vec3,
    pub rotation: Quat,
    pub camera: Quat,
    pub scale: f32,
}

#[derive(Default, Clone, Copy)]
pub(super) struct Handling {
    slide: f32,
    wall: f32,
    reach: f32,
    open: f32,
    wrist: Vec3,
    palm: Quat,
}

pub(super) fn using_hand(vm: &ViewmodelState<'_>) -> bool {
    matches!(
        vm.traversal,
        TraversalState::Grappling { .. } | TraversalState::Mantling
    )
}

impl Handling {
    pub(super) fn advance(&mut self, vm: &ViewmodelState<'_>, camera: Quat, dt: f32) {
        let response = 1. - (-18. * dt).exp();
        let slide = if vm.traversal == TraversalState::Sliding {
            1.
        } else {
            0.
        };
        let wall = if let TraversalState::WallRunning { wall_normal } = vm.traversal {
            wall_normal.dot(camera * Vec3::X)
        } else {
            0.
        };
        self.slide += (slide - self.slide) * response;
        self.wall += (wall - self.wall) * response;

        // Bring the hand back before the magazine can leave the well.
        // Keep the last target in camera space throughout release so an
        // abrupt kick or turn never drags a world-space hand behind us.
        if vm.weapon.reload_remaining > 0. || vm.core_in_hand && !using_hand(vm) {
            self.reach = (self.reach - dt * 14.).max(0.);
            return;
        }
        let (wrist, palm, open) = match (vm.traversal, vm.mantle) {
            (TraversalState::Grappling { target, .. }, _) => {
                let dir = camera.inverse() * (target - vm.camera.eye).normalize_or(Vec3::NEG_Z);
                let wrist = Vec3::new(-0.21 + dir.x * 0.12, -0.16 + dir.y * 0.12, -0.56);
                let palm = Quat::from_rotation_y(-0.21 - 0.51 * dir.x)
                    * Quat::from_rotation_x(0.05 + 0.47 * dir.y)
                    * Quat::from_rotation_z(-0.36);
                (wrist, palm, 0.)
            }
            (TraversalState::Mantling, Some(ledge)) => ledge_contact(ledge, vm.camera.eye, camera),
            _ => {
                self.reach = (self.reach - dt * 6.5).max(0.);
                return;
            }
        };
        let follow = if self.reach == 0. {
            1.
        } else {
            1. - (-42. * dt).exp()
        };
        self.wrist = self.wrist.lerp(wrist, follow);
        self.palm = self.palm.slerp(palm, follow);
        self.open += (open - self.open) * follow;
        self.reach = (self.reach + dt * 9.).min(1.);
    }

    pub(super) fn carry(self, reload: f32) -> (Vec3, Quat) {
        let free = 1. - reload;
        let slide = self.slide * free;
        let wall = self.wall * free;
        let clear = smooth(self.reach) * free;
        let lower = 0.060 * slide + (0.034 + self.open * 0.033) * clear;
        let offset = Vec3::new(
            0.051 * wall + 0.03 * slide + 0.042 * clear,
            -lower,
            0.029 * slide + 0.022 * wall.abs(),
        );
        let cant = Quat::from_rotation_y(-0.18 * wall)
            * Quat::from_rotation_x(-1.6 * lower)
            * Quat::from_rotation_z(0.29 * slide - 0.21 * wall - 0.16 * clear);
        (offset, cant)
    }

    pub(super) fn support(self, out: &mut DynamicMeshes, vm: &ViewmodelState<'_>, mount: Support) {
        static GLOVE: OnceLock<Part> = OnceLock::new();
        static ARM: OnceLock<Part> = OnceLock::new();
        static TIPS: OnceLock<Part> = OnceLock::new();
        let Support {
            receiver,
            rotation,
            scale,
            camera,
        } = mount;
        let weight = smooth(self.reach);
        let base = receiver + rotation * WRIST * scale;
        let target = vm.camera.eye + camera * self.wrist * (1000. * scale);
        // The thumb clears the handguard before the cuff comes up.
        let wrist = base.lerp(target, weight)
            + camera * Vec3::new(-0.10, -0.079, 0.01) * (4. * weight * (1. - weight));
        let palm = rotation.slerp(camera * self.palm, weight);
        let origin = wrist - palm * WRIST * scale;
        let axis = (ELBOW - WRIST).normalize();
        let elbow = vm.camera.eye + camera * Vec3::new(-0.25, -0.33, -0.095);
        let lower = (elbow - wrist).normalize_or(camera * Vec3::Z);
        let sleeve = rotation.slerp(
            Quat::from_rotation_arc(rotation * axis, lower) * rotation,
            weight,
        );
        ARM.get_or_init(|| {
            let mut arm = Part::default();
            arm.sleeve(ELBOW - WRIST, Vec3::ZERO);
            arm.finish(true)
        })
        .place(out, wrist, sleeve, scale);
        GLOVE.get_or_init(glove).place(out, origin, palm, scale);

        let tips = TIPS.get_or_init(|| {
            let mut part = Part::default();
            for i in 0..4 {
                let knuckle = p(0, 0, i * 22);
                part.taper(knuckle, knuckle + p(12, 45, 0), 12., 10., LEATHER);
            }
            part.finish(true)
        });
        tips.place(
            out,
            origin + palm * p(36, -59, -247) * scale,
            palm * Quat::from_rotation_z(-2.21 * weight * self.open),
            scale,
        );
        if let TraversalState::Grappling { target, .. } = vm.traversal {
            cable(out, origin + palm * GUIDE * scale, target);
        }
    }
}

fn ledge_contact(ledge: MantleMotion, eye: Vec3, camera: Quat) -> (Vec3, Quat, f32) {
    let forward = (ledge.target - ledge.start)
        .with_y(0.)
        .normalize_or(Vec3::NEG_Z);
    let right = forward.cross(Vec3::Y);
    // The simulation settles the feet 25 cm past the lip. Leave room
    // for the palm, and fold the fingertips over it as the body rises.
    let lip = ledge.target - forward * 0.21 - right * 0.23;
    let t = (ledge.elapsed / ledge.duration.max(0.001)).clamp(0., 1.);
    let rel = camera.inverse() * (lip - eye);
    let wrist = rel.clamp_length_max(0.73).clamp(
        Vec3::new(-0.40, -0.55, -0.68),
        Vec3::new(-0.15, 0.08, -0.35),
    );
    let lift = 0.125 * smooth(1. - t * 2.1);
    let palm = Quat::from_rotation_y(1.51) * Quat::from_rotation_z(0.24 - 0.66 * smooth(t));
    (wrist + Vec3::Y * lift, palm, 1. - 0.36 * smooth(t))
}

fn glove() -> Part {
    let mut hand = Part::default();
    hand.taper(p(-55, -99, -186), p(-48, -43, -213), 44., 39., LEATHER);
    for i in 0..4 {
        let finger = p(-55, -59, -247 + i * 22);
        hand.rod(finger, finger + p(91, 0, 0), 12., LEATHER);
    }
    hand.taper(p(-65, -58, -192), p(-58, -12, -184), 22., 17., LEATHER);
    hand.rod(p(-58, -14, -184), p(-53, 3, -211), 16., LEATHER);
    hand.rod(p(-73, -72, -167), p(-68, -53, -195), 13., LEATHER);
    hand.block(p(-103, -84, -201), p(23, 18, 47), BLUED);
    hand.rod(p(-116, -73, -156), GUIDE, 17., STEEL);
    for z in [-171, -217, -264] {
        hand.rod(p(-116, -73, z), p(-116, -73, z - 10), 19., BRASS);
    }
    hand.rod(p(-116, -73, -277), GUIDE, 13., INK);
    hand.finish(true)
}

fn cable(out: &mut DynamicMeshes, start: Vec3, target: Vec3) {
    let span = target - start;
    let Some(dir) = span.try_normalize() else {
        return;
    };
    let rot = Quat::from_rotation_arc(Vec3::Z, dir);
    let len = span.length();
    // A tensioned steel line and two ferrules at the winch exit.
    for (a, b, radius, color, material) in [
        (0., len, 0.006, STEEL, 15),
        (0., 0.052, 0.011, BRASS, 16),
        (0.07, 0.085, 0.008, BUFF, 16),
    ] {
        if b <= len {
            let first = out.outlined_verts.len();
            append_oriented_box(
                &mut out.outlined_verts,
                &mut out.outlined_indices,
                start + dir * ((a + b) * 0.5),
                rot,
                Vec3::new(radius, radius, (b - a) * 0.5),
                color,
            );
            for v in &mut out.outlined_verts[first..] {
                v.material_id = material;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::combat_visuals::build_combat_visuals;
    use orbital_rebellion_engine::{
        GrappleAnchorKind, TracerSnapshot, WeaponCatalog, WeaponSpec, WeaponState,
    };

    fn pilot(spec: &WeaponSpec) -> ViewmodelState<'_> {
        ViewmodelState {
            camera: crate::renderer::CameraView {
                eye: Vec3::ZERO,
                yaw: 0.,
                pitch: 0.,
                roll: 0.,
            },
            frame: None,
            cockpit: false,
            weapon: WeaponState::from_spec(spec),
            spec,
            move_speed: 0.,
            dt: 1. / 60.,
            particles: 0,
            vertical_speed: 0.,
            grounded: false,
            traversal: TraversalState::Airborne,
            mantle: None,
            time_sec: 0.,
            hide_viewmodel: false,
            core_in_hand: false,
        }
    }

    #[test]
    fn wall_side_and_slide_move_the_muzzle_without_redirecting_the_shot() {
        for spec in &WeaponCatalog::default().weapons {
            let mut vm = pilot(spec);
            vm.weapon.fire_cooldown = spec.fire_interval;
            let shot = TracerSnapshot {
                start: Vec3::NEG_Z * 0.6,
                end: Vec3::NEG_Z * 12.,
                age: 0.,
                lifetime: 0.14,
                weapon: spec.kind,
                hit_target: true,
            };
            let mut out = DynamicMeshes::default();
            let mut pose = DynamicMeshes::default();
            let rest = super::super::append(&mut pose, &vm);
            for state in [
                TraversalState::Sliding,
                TraversalState::WallRunning {
                    wall_normal: Vec3::X,
                },
                TraversalState::WallRunning {
                    wall_normal: Vec3::NEG_X,
                },
            ] {
                vm.traversal = state;
                for _ in 0..12 {
                    pose.motion.advance(&vm, Quat::IDENTITY);
                }
                out.motion = pose.motion;
                pose.clear();
                let muzzle = super::super::append(&mut pose, &vm);
                build_combat_visuals(&mut out, &vm, &[], &[], &[shot], &[]);
                let edge = |i: usize| {
                    (Vec3::from(out.tracer_verts[i].position)
                        + Vec3::from(out.tracer_verts[i + 1].position))
                        * 0.5
                };
                assert!(edge(0).distance(muzzle) < 1e-4 && edge(2).distance(shot.end) < 1e-4);
                if let TraversalState::WallRunning { wall_normal } = state {
                    assert!((muzzle - rest).dot(wall_normal) > 0.055);
                } else {
                    assert!(muzzle.y < rest.y - 0.045);
                }
            }
        }
    }

    #[test]
    fn tether_tracks_the_anchor_then_clears_on_detach_and_reload_owns_the_glove() {
        let catalog = WeaponCatalog::default();
        let mut vm = pilot(&catalog.weapons[0]);
        let target = Vec3::new(-3., 12., -9.);
        vm.traversal = TraversalState::Grappling {
            target,
            kind: GrappleAnchorKind::Chimney,
        };
        let mut out = DynamicMeshes::default();
        for n in 0..10 {
            vm.camera.eye = target * (n as f32 * 0.025);
            vm.camera.yaw = n as f32 * 0.075;
            out.clear();
            super::super::append(&mut out, &vm);
            assert!(
                out.outlined_verts
                    .iter()
                    .any(|v| Vec3::from(v.position).distance(target) < 0.01)
            );
        }
        assert_eq!(out.motion.traversal.reach, 1.);
        vm.weapon.reload_remaining = vm.spec.reload_duration;
        for _ in 0..5 {
            out.motion.advance(&vm, Quat::IDENTITY);
        }
        assert_eq!(out.motion.traversal.reach, 0.);
        vm.traversal = TraversalState::Airborne;
        out.clear();
        super::super::append(&mut out, &vm);
        assert!(
            out.outlined_verts
                .iter()
                .all(|v| Vec3::from(v.position).distance(vm.camera.eye) < 1.5)
        );
    }

    #[test]
    fn ledge_pose_opens_the_fingers_and_releases_at_all_display_rates() {
        let catalog = WeaponCatalog::default();
        let mut vm = pilot(&catalog.weapons[0]);
        for fps in [30, 60, 144] {
            let mut h = Handling::default();
            vm.dt = 1. / fps as f32;
            vm.traversal = TraversalState::Mantling;
            for tick in 0..fps / 4 {
                let motion = MantleMotion {
                    start: Vec3::ZERO,
                    target: Vec3::new(0., 1.35, -1.2),
                    elapsed: tick as f32 * vm.dt,
                    duration: 0.26,
                };
                vm.camera.eye = motion.sample() + Vec3::Y * 1.65;
                vm.mantle = Some(motion);
                h.advance(&vm, Quat::IDENTITY, vm.dt);
            }
            assert_eq!(h.reach, 1.);
            assert!(h.open > 0.5 && h.wrist.x < 0. && h.wrist.z < 0.);
            vm.traversal = TraversalState::Grounded;
            vm.mantle = None;
            for _ in 0..fps / 5 {
                h.advance(&vm, Quat::IDENTITY, vm.dt);
            }
            assert_eq!(h.reach, 0.);
            assert_eq!(h.carry(0.), (Vec3::ZERO, Quat::IDENTITY));
        }
    }
}
