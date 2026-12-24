//! Rigid first-person parts in local millimetres. Bake the faceted profiles once,
//! then pose them in the existing dynamic batch with no extra draw calls.

use std::sync::OnceLock;

use glam::{Quat, Vec3};
use orbital_rebellion_engine::{SceneVertex, WeaponKind, traversal::look_direction};

use super::{DynamicMeshes, ViewmodelState, append_oriented_box, recoil::PilotRecoil};

mod traversal;

pub(crate) type Color = [f32; 4];
pub(crate) const BLUED: Color = [0.046, 0.059, 0.078, 1.0];
pub(crate) const STEEL: Color = [0.145, 0.167, 0.182, 1.0];
pub(crate) const INK: Color = [0.012, 0.015, 0.022, 1.0];
pub(crate) const WALNUT: Color = [0.29, 0.087, 0.035, 1.0];
pub(crate) const GRAIN: Color = [0.16, 0.043, 0.017, 1.0];
pub(crate) const BRASS: Color = [0.77, 0.385, 0.093, 1.0];
pub(crate) const BUFF: Color = [0.90, 0.645, 0.26, 1.0];
pub(crate) const LEATHER: Color = [0.10, 0.054, 0.034, 1.0];
pub(crate) const TEAL: Color = [0.19, 1.85, 1.72, 1.0];

#[derive(Default)]
pub(crate) struct Part {
    pub(crate) vertices: Vec<SceneVertex>,
    pub(crate) indices: Vec<u32>,
}

fn p(x: i32, y: i32, z: i32) -> Vec3 {
    Vec3::new(x as f32, y as f32, z as f32)
}

// Receiver-local contacts in millimetres. The three weapons use the same
// trigger group and post. A longer barrel moves the support hand forward.
struct RifleFit {
    fore_end: Vec3,
    trigger: Vec3,
    sight: Vec3,
    muzzle: Vec3,
}

impl RifleFit {
    fn for_weapon(kind: WeaponKind) -> Self {
        let (hold, end) = match kind {
            WeaponKind::M76MinutemanRifle => (-214, -415),
            WeaponKind::CrownCoilCarbine => (-184, -400),
            WeaponKind::PilotRailMusket => (-228, -493),
        };
        Self {
            fore_end: p(0, -46, hold),
            trigger: TRIGGER,
            sight: p(0, 87, -258),
            muzzle: p(0, 20, end),
        }
    }
}

const RIGHT_WRIST: Vec3 = Vec3::new(43., -103., 74.);
const TRIGGER: Vec3 = Vec3::new(0., -64., 22.);
const FORE_END: Vec3 = Vec3::new(0., -46., -214.);
const MAGAZINE_BASE: Vec3 = Vec3::new(0., -118., -80.);

impl Part {
    // Project along the barrel and diagonally across its section so grain
    // follows the moving parts. Coordinates are metres in part space.
    pub(crate) fn finish(mut self, glove: bool) -> Self {
        for vertex in &mut self.vertices {
            let [x, y, z] = vertex.position;
            let c = vertex.color;
            vertex.uv = [0.001 * z, 0.001 * (y + x * 0.51)];
            vertex.material_id = if c.iter().take(3).any(|v| *v > 1.) {
                8
            } else if c == BRASS || c == BUFF {
                16
            } else if c == LEATHER || (glove && c != BLUED && c != STEEL) {
                18
            } else if c == WALNUT || c == GRAIN {
                17
            } else {
                15
            };
        }
        self
    }

    fn place(&self, out: &mut DynamicMeshes, origin: Vec3, rotation: Quat, scale: f32) {
        self.place_on_buffers(
            &mut out.outlined_verts,
            &mut out.outlined_indices,
            origin,
            rotation,
            scale,
        );
    }

    pub(crate) fn place_on_buffers(
        &self,
        vertices: &mut Vec<SceneVertex>,
        indices: &mut Vec<u32>,
        origin: Vec3,
        rotation: Quat,
        scale: f32,
    ) {
        let offset = vertices.len() as u32;
        let basis = glam::Mat3::from_quat(rotation);
        vertices.extend(self.vertices.iter().map(|v| SceneVertex {
            position: (origin + basis * Vec3::from_array(v.position) * scale).to_array(),
            normal: (basis * Vec3::from_array(v.normal)).to_array(),
            outline_normal: (basis * Vec3::from_array(v.outline_normal)).to_array(),
            ..*v
        }));
        indices.extend(self.indices.iter().map(|i| offset + i));
    }

    pub(crate) fn block(&mut self, pos: Vec3, half: Vec3, color: Color) {
        append_oriented_box(
            &mut self.vertices,
            &mut self.indices,
            pos,
            Quat::IDENTITY,
            half,
            color,
        );
    }

    pub(crate) fn rod(&mut self, from: Vec3, to: Vec3, radius: f32, color: Color) {
        self.taper(from, to, radius, radius, color);
    }

    pub(crate) fn taper(&mut self, from: Vec3, to: Vec3, r0: f32, r1: f32, color: Color) {
        let axis = (to - from).normalize();
        let rotation = Quat::from_rotation_arc(Vec3::Z, axis);
        // Separate cap normals keep lathed metal edges hard against the curved surface.
        let base = self.vertices.len() as u32;
        let sides = 16;
        for i in 0..sides {
            let (y, x) = (std::f32::consts::TAU * i as f32 / sides as f32).sin_cos();
            let n = rotation * Vec3::new(x, y, 0.0);
            let side = (n * from.distance(to) + axis * (r0 - r1)).normalize();
            for (point, radius, cap) in [(from, r0, -axis), (to, r1, axis)] {
                let position = (point + n * radius).to_array();
                let outline_normal = (n + cap).normalize().to_array();
                for normal in [side, cap] {
                    self.vertices.push(SceneVertex {
                        position,
                        normal: normal.to_array(),
                        color,
                        outline_normal,
                        uv: [0.0; 2],
                        material_id: 0,
                    });
                }
            }
            let a = base + 4 * i;
            let b = base + 4 * ((i + 1) % sides);
            self.indices
                .extend_from_slice(&[a, b, b + 2, a, b + 2, a + 2]);
            if i > 0 && i + 1 < sides {
                self.indices
                    .extend_from_slice(&[base + 1, b + 1, a + 1, base + 3, a + 3, b + 3]);
            }
        }
    }

    fn weapon(kind: WeaponKind) -> Self {
        let mut gun = Part::default();
        let fit = RifleFit::for_weapon(kind);
        let crown = kind == WeaponKind::CrownCoilCarbine;
        let rail = kind == WeaponKind::PilotRailMusket;
        let stock = if crown {
            [0.83, 0.79, 0.72, 1.0]
        } else {
            WALNUT
        };
        let accent = if crown {
            [0.68, 0.022, 0.034, 1.0]
        } else {
            BRASS
        };
        let light = if crown { [1.7, 0.12, 0.055, 1.0] } else { TEAL };

        // Receiver, ejection port, stepped bolt and shoulder stock.
        gun.block(p(0, -14, 1), p(36, 33, 155), BLUED);
        gun.block(p(0, -48, 72), p(29, 45, 24), LEATHER);
        gun.rod(fit.trigger + p(0, 19, 6), fit.trigger, 5., STEEL);
        gun.block(p(0, -82, 20), p(8, 3, 31), BLUED);
        gun.block(p(0, -64, -9), p(8, 19, 3), BLUED);
        gun.rod(p(0, 20, -141), p(0, 20, 170), 33.0, BLUED);
        gun.rod(p(0, 20, -80), p(0, 20, 112), 34.0, INK);
        gun.rod(p(0, 20, -72), p(0, 20, 104), 35.0, BRASS);
        for z in [-70, -59, -12, 49, 100] {
            gun.rod(p(0, 20, z - 3), p(0, 20, z + 3), 36.0, BUFF);
        }
        for z in [-87, 3, 121] {
            gun.rod(p(0, 20, z - 11), p(0, 20, z + 11), 38.0, STEEL);
            gun.rod(p(0, 20, z - 6), p(0, 20, z + 6), 39.0, BLUED);
        }
        gun.taper(p(0, -2, 138), p(0, -8, 245), 40.0, 51.0, stock);
        gun.block(p(0, -35, 202), p(38, 32, 46), stock);
        gun.rod(p(0, -3, 146), p(0, -3, 155), 44.0, accent);
        gun.block(p(0, -20, 249), p(46, 62, 6), INK);

        // Fore-end with inset pins, brass sideplate, box lock and knurled charging handle.
        gun.block(p(0, -17, -165), p(39, 25, 113), stock);
        gun.block(p(0, -42, -165), p(34, 4, 111), GRAIN);
        gun.block(p(0, -15, 0), p(38, 23, 53), stock);
        for sign in [-1, 1] {
            for (y, z, len) in [
                (-26, -144, 78),
                (-19, -200, 45),
                (-14, -124, 56),
                (-4, -192, 63),
            ] {
                gun.block(
                    p(sign * 39, y, z),
                    p(1, 1, len),
                    if crown { accent } else { GRAIN },
                );
            }
            for z in [-246, -68, 36, 126] {
                gun.rod(p(sign * 36, -13, z), p(sign * 42, -13, z), 8.0, BRASS);
                gun.rod(p(sign * 42, -13, z), p(sign * 44, -13, z), 4.3, INK);
            }
            gun.block(p(sign * 39, -21, -6), p(2, 4, 23), BRASS);
            gun.rod(p(sign * 40, -21, -5), p(sign * 45, -21, -5), 9.0, BUFF);
            gun.rod(p(sign * 45, -21, -5), p(sign * 46, -21, -5), 5.0, accent);
        }
        gun.block(p(-39, 18, -70), p(2, 8, 47), INK);
        gun.block(p(-41, 27, -70), p(2, 1, 47), STEEL);

        // Slotted heat shield. Each variant keeps a recognizable muzzle silhouette.
        gun.rod(p(0, 20, -285), p(0, 20, -116), 29.0, STEEL);
        for z in [-256, -220, -184, -148] {
            gun.block(p(0, 24, z), p(29, 8, 12), INK);
        }
        gun.rod(p(0, 20, -297), p(0, 20, -273), 33.0, BLUED);
        if rail {
            gun.rod(p(0, 20, -487), p(0, 20, -287), 11.0, light);
            for x in [-21, 21] {
                gun.block(p(x, 20, -390), p(8, 20, 103), BLUED);
                gun.block(p(x, 41, -390), p(5, 2, 98), BRASS);
            }
            for z in [-475, -405, -335] {
                gun.rod(p(0, 20, z - 6), p(0, 20, z + 6), 36.0, BRASS);
                gun.rod(p(0, 20, z - 2), p(0, 20, z + 2), 37.0, light);
            }
        } else if crown {
            gun.rod(p(0, 20, -370), p(0, 20, -285), 19.0, light);
            for z in (-366..-292).step_by(12) {
                gun.rod(p(0, 20, z), p(0, 20, z + 7), 27.0, BRASS);
            }
            gun.rod(p(0, 20, -400), p(0, 20, -365), 32.0, stock);
            gun.rod(p(0, 20, -391), p(0, 20, -383), 34.0, accent);
        } else {
            gun.rod(p(0, 20, -410), p(0, 20, -290), 18.0, STEEL);
            gun.rod(p(0, 20, -344), p(0, 20, -338), 22.0, BRASS);
            gun.rod(p(0, 20, -415), p(0, 20, -370), 23.0, BLUED);
            for z in [-408, -396, -384] {
                gun.rod(p(0, 20, z), p(0, 20, z + 6), 25.0, INK);
            }
        }

        // Index rail, open reflex hood and sight post.
        gun.block(p(0, 57, -93), p(19, 6, 162), BLUED);
        for z in (-245..66).step_by(14) {
            gun.block(p(0, 65, z), p(20, 3, 4), STEEL);
        }
        gun.block(p(0, 74, 22), p(35, 10, 28), INK);
        gun.block(p(0, 82, 22), p(33, 6, 26), STEEL);
        for x in [-29, 29] {
            gun.block(p(x, 105, 22), p(5, 25, 17), BLUED);
            gun.rod(p(x, 127, 5), p(x, 127, 39), 6.0, STEEL);
            gun.rod(p(x, 75, 48), p(x, 75, 52), 4.0, BRASS);
        }
        gun.block(p(0, 128, 22), p(29, 4, 17), BLUED);
        gun.block(p(0, 132, 22), p(22, 1, 15), STEEL);
        for x in [-28, 28] {
            gun.block(p(x, 104, 39), p(1, 13, 1), STEEL);
            gun.rod(p(x, 127, 39), p(x, 127, 41), 3.4, INK);
            gun.rod(p(x, 127, 41), p(x, 127, 43), 1.6, BRASS);
        }
        gun.block(p(0, 78, 49), p(15, 4, 2), INK);
        gun.block(p(0, 78, 52), p(11, 2, 1), light);
        gun.block(p(0, 65, -258), p(16, 11, 7), BLUED);
        for x in [-13, 13] {
            gun.block(p(x, 83, -258), p(3, 12, 7), STEEL);
        }
        gun.block(fit.sight, p(2, 13, 3), light);
        // Retaining collar, butt plate ferrule, screw heads and safety lever.
        gun.rod(p(0, 20, 75), p(0, 20, 81), 37.0, STEEL);
        gun.rod(p(0, -4, 162), p(0, -4, 166), 44.5, GRAIN);
        gun.rod(p(0, -6, 209), p(0, -6, 217), 51., accent);
        for z in [113, 133] {
            gun.rod(p(-33, 11, z), p(-41, 11, z), 7.2, STEEL);
            gun.rod(p(-40, 11, z), p(-42, 11, z), 4.0, INK);
            gun.block(p(-42, 11, z), p(1, 1, 3), BUFF);
        }
        gun.rod(p(-35, -5, 91), p(-43, -5, 91), 11., INK);
        gun.rod(p(-43, -5, 91), p(-46, -5, 91), 7.6, BRASS);
        gun.rod(p(-45, -5, 91), p(-45, -14, 66), 3.7, STEEL);
        gun.finish(false)
    }

    fn bolt() -> Self {
        let mut gun = Part::default();
        gun.rod(p(-21, 18, -105), p(-68, 18, -105), 6.0, BRASS);
        gun.rod(p(-47, 18, -105), p(-72, 18, -105), 12.0, INK);
        gun.rod(p(-70, 18, -105), p(-75, 18, -105), 13.0, BRASS);
        gun.rod(p(-75, 18, -105), p(-77, 18, -105), 7.0, BLUED);
        gun.block(p(-42, 18, -105), p(1, 7, 11), STEEL);
        for x in [-51, -57, -63] {
            gun.rod(p(x, 18, -105), p(x - 2, 18, -105), 12.5, BLUED);
        }
        gun.finish(false)
    }

    fn magazine() -> Self {
        let mut mag = Self::default();
        mag.block(p(0, -57, -80), p(30, 61, 33), INK);
        // A recessed follower between steel feed lips.
        mag.block(p(0, 4, -80), p(19, 2, 27), BLUED);
        for side in [-1, 1] {
            mag.block(p(side * 22, 8, -80), p(5, 7, 29), STEEL);
            mag.block(p(side * 16, 15, -74), p(4, 2, 22), BLUED);
        }
        mag.block(p(0, -89, -80), p(31, 3, 34), STEEL);
        for z in [-100, -80, -60] {
            mag.block(p(0, -74, z), p(32, 27, 3), BLUED);
        }
        mag.finish(false)
    }

    fn cartridge() -> Self {
        let mut round = Self::default();
        round.rod(p(0, 13, -53), p(0, 13, -87), 9., BRASS);
        round.rod(p(0, 13, -51), p(0, 13, -55), 10., BUFF);
        round.taper(p(0, 13, -87), p(0, 13, -92), 9., 6., BUFF);
        round.taper(p(0, 13, -92), p(0, 13, -108), 6., 1., STEEL);
        round.finish(false)
    }

    // A blue wool cuff and two leather straps lead into each glove.
    fn sleeve(&mut self, elbow: Vec3, wrist: Vec3) {
        let dir = (wrist - elbow).normalize();
        let cuff = wrist - dir * 88.0;
        self.taper(elbow, cuff, 77.0, 56.0, [0.035, 0.065, 0.124, 1.0]);
        self.rod(cuff - dir * 28.0, cuff, 61.0, [0.48, 0.323, 0.146, 1.0]);
        self.taper(cuff, wrist, 55.0, 43.0, LEATHER);
        for (d, r) in [(14.0, 56.0), (63.0, 50.0)] {
            let pos = cuff + dir * d;
            self.rod(pos - dir * 10.0, pos + dir * 10.0, r, INK);
            self.rod(pos - dir * 7.0, pos + dir * 7.0, r + 1.0, GRAIN);
        }
        self.rod(cuff + dir * 51.0, cuff + dir * 54.0, 52.0, BRASS);
    }

    fn grip() -> Self {
        let mut hand = Part::default();
        hand.taper(RIGHT_WRIST, p(31, -52, 76), 37., 30., LEATHER);
        // The thumb hooks around the backstrap. Only the index reaches
        // through the trigger guard, with the other fingers below it.
        hand.rod(p(32, -57, 89), p(-23, -55, 106), 16., LEATHER);
        hand.taper(p(-23, -55, 106), p(-41, -51, 57), 16., 12., LEATHER);
        let knuckle = TRIGGER + p(39, 1, -5);
        hand.rod(p(43, -58, 68), knuckle, 11., LEATHER);
        hand.taper(knuckle, TRIGGER + p(-8, 0, -13), 11., 9., LEATHER);
        for i in 0..3 {
            let finger = p(32, -74 - i * 18, 39 + i * 3);
            hand.rod(finger + p(9, 0, 26), finger, 11., LEATHER);
            hand.rod(finger, finger + p(-61, 0, 0), 10., LEATHER);
            hand.taper(
                finger + p(-61, 0, 0),
                finger + p(-69, 3, 32),
                10.,
                8.,
                LEATHER,
            );
        }
        hand.finish(true)
    }

    fn lantern() -> Self {
        let mut core = Part::default();
        core.rod(p(0, -120, 0), p(0, 111, 0), 64.0, BLUED);
        for y in [-112, -87, 81, 106] {
            core.rod(p(0, y - 9, 0), p(0, y + 9, 0), 75.0, BRASS);
            core.rod(p(0, y - 2, 0), p(0, y + 2, 0), 76.0, BUFF);
        }
        for x in [-45, 45] {
            core.rod(p(x, 104, 0), p(x, 144, 0), 7.0, BRASS);
        }
        core.rod(p(-51, 144, 0), p(51, 144, 0), 7.0, BRASS);
        for x in [-57, 57] {
            core.rod(p(x, -88, 43), p(x, 95, 43), 7.0, BRASS);
        }
        for (z, radius, color) in [
            (68, 48.0, BRASS),
            (74, 41.0, INK),
            (79, 34.0, BUFF),
            (82, 29.0, STEEL),
            (85, 24.0, TEAL),
            (88, 15.0, [1.25, 2.2, 2.3, 1.0]),
        ] {
            core.rod(p(0, 0, z - 25), p(0, 0, z), radius, color);
        }
        core.sleeve(p(-148, -220, 181), p(-55, -95, 3));
        core.rod(p(-67, -93, 4), p(-82, -18, -6), 38.0, LEATHER);
        core.rod(p(-87, -61, 8), p(-71, -25, 46), 20.0, LEATHER);
        core.rod(p(-71, -25, 46), p(-51, -7, 59), 16.0, LEATHER);
        core.finish(false)
    }
}

// A glove follows its contact exactly. Aim the sleeve back towards the
// Pilot's elbow independently so it doesn't orbit with a canted receiver.
fn sleeve(out: &mut DynamicMeshes, wrist: Vec3, elbow: Vec3, camera: Quat, scale: f32) {
    static ARM: OnceLock<Part> = OnceLock::new();
    let axis = camera.inverse() * (elbow - wrist).normalize_or(camera * Vec3::Z);
    let rotation = camera * Quat::from_rotation_arc(Vec3::Z, axis);
    ARM.get_or_init(|| {
        let mut arm = Part::default();
        arm.sleeve(p(0, 0, 420), Vec3::ZERO);
        arm.finish(true)
    })
    .place(out, wrist, rotation, scale);
}

/// Presentation-only motion. Input and shot direction always use the original
/// camera. The weapon responds with a small lag when turning or landing.
#[derive(Default, Clone, Copy)]
pub(super) struct Motion {
    last_look: Option<(Vec3, f32, f32)>,
    turn: f32,
    tilt: f32,
    speed: f32,
    strafe: f32,
    phase: f32,
    fall: f32,
    landing: f32,
    core_reach: f32,
    recoil: PilotRecoil,
    traversal: traversal::Handling,
}

impl Motion {
    fn advance(&mut self, vm: &ViewmodelState<'_>, camera: Quat) {
        let eye = vm.camera.eye;
        if vm.dt > 0.25
            || self
                .last_look
                .is_some_and(|(pos, _, _)| eye.distance_squared(pos) > 16.)
        {
            *self = Self::default();
        }
        let dt = vm.dt.clamp(0., 0.1);
        self.traversal.advance(vm, camera, dt);
        let yaw = vm.camera.yaw;
        let pitch = vm.camera.pitch;
        if let Some((_, prev_yaw, prev_pitch)) = self.last_look
            && dt > 0.
        {
            // Integrate a constant angular velocity over this draw, taking
            // the short turn through the yaw wrap.
            let (sin, cos) = (yaw - prev_yaw).sin_cos();
            let response = -(-13. * dt).exp_m1();
            let gain = response / (13. * dt);
            self.turn =
                (self.turn * (1. - response) + sin.atan2(cos) * gain * 0.21).clamp(-0.055, 0.055);
            self.tilt = (self.tilt * (1. - response) + (pitch - prev_pitch) * gain * 0.17)
                .clamp(-0.042, 0.042);
        }
        self.last_look = Some((eye, yaw, pitch));
        let walk =
            if vm.grounded && vm.traversal == orbital_rebellion_engine::TraversalState::Grounded {
                vm.velocity.with_y(0.).clamp_length_max(12.)
            } else {
                Vec3::ZERO
            };
        let target = walk.length();
        let right = Quat::from_rotation_y(yaw) * Vec3::X;
        let lateral = (walk.dot(right) / 7.).clamp(-1., 1.);
        let response = -(-14. * dt).exp_m1();
        self.strafe += (lateral - self.strafe) * response;
        let delta = (target - self.speed) * response;
        self.speed += delta;
        // Integrate filtered speed exactly so footfalls keep their phase.
        let distance = target * dt - delta / 14.;
        self.phase = (self.phase + distance * 1.65).rem_euclid(std::f32::consts::TAU);
        self.landing *= (-13. * dt).exp();
        if vm.grounded && self.fall < -1.5 {
            self.landing = (-self.fall * 0.003).min(0.039);
        }
        self.fall = if vm.grounded { 0. } else { vm.velocity.y };
        let reach =
            if vm.core_in_hand && vm.weapon.reload_remaining <= 0. && !traversal::using_hand(vm) {
                1.
            } else {
                -1.
            };
        self.core_reach = (self.core_reach + dt * reach * 3.8).clamp(0., 1.);
    }
}

pub(super) fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

// All offsets in receiver-local millimetres. The sleeve and closed glove
// travel with the magazine from first contact through final seating.
struct Reload {
    raise: f32,
    seat: f32,
    tilt: Quat,
    magazine: Vec3,
    hand: Vec3,
}

impl Reload {
    fn at(t: f32, fore_end: Vec3) -> Self {
        let enter = smooth((t - 0.065) / 0.19);
        let release = smooth((t - 0.805) / 0.17);
        let grasp = enter - release;
        let clear = (1. - grasp) * grasp * 4.;

        // Pull straight down until clear of the well. The replacement
        // comes up from the left and squares up before entering the well.
        let pull = smooth((t - 0.27) / 0.095) * smooth((0.765 - t) / 0.085);
        let out = smooth((t - 0.35) / 0.14) * smooth((0.69 - t) / 0.15);
        let turn = out * (1. - 2. * smooth((t - 0.445) / 0.13));
        // Dip below the frame for the exchange. The fresh magazine
        // rises from farther left, then swings in under the receiver.
        let dip = smooth((t - 0.424) / 0.076) * smooth((0.616 - t) / 0.076);
        let incoming = out * smooth((t - 0.47) / 0.10);
        let tilt = Quat::from_rotation_z(-0.37 * out) * Quat::from_rotation_x(turn * 0.33);
        let pivot = p(0, -57, -80);
        let seat = smooth((t - 0.728) / 0.038) * smooth((0.82 - t) / 0.054);
        let magazine = pivot - tilt * pivot
            + p(0, -107, 0) * pull
            + p(-128, -6, -46) * out
            + p(-192, -300, 80) * dip
            + p(-124, 105, 0) * incoming
            + p(0, 0, 56) * turn;
        let hand = magazine
            + tilt * (fore_end.lerp(MAGAZINE_BASE, grasp) - FORE_END + p(-47, -54, 0) * clear);
        Self {
            raise: smooth(t / 0.28) * smooth((1. - t) / 0.23),
            seat,
            tilt,
            magazine,
            hand,
        }
    }
}

fn bolt_travel(kick: f32, peak: f32, empty: bool, progress: f32) -> f32 {
    let remaining = kick / peak.max(0.0001);
    let stroke = smooth((1. - remaining) / 0.40);
    let returning = smooth((remaining - 0.17) / 0.43);
    let lock = if empty {
        smooth((0.85 - progress) / 0.075)
    } else {
        0.
    };
    69. * stroke * returning.max(lock)
}

static BOLT: OnceLock<Part> = OnceLock::new();
static MAGAZINE: OnceLock<Part> = OnceLock::new();

fn rifle(kind: WeaponKind) -> &'static Part {
    static M76: OnceLock<Part> = OnceLock::new();
    static CARBINE: OnceLock<Part> = OnceLock::new();
    static RAIL: OnceLock<Part> = OnceLock::new();
    let cache = match kind {
        WeaponKind::M76MinutemanRifle => &M76,
        WeaponKind::CrownCoilCarbine => &CARBINE,
        WeaponKind::PilotRailMusket => &RAIL,
    };
    cache.get_or_init(|| Part::weapon(kind))
}

/// The simulation swaps the weapon at a persistent pickup position. Keep
/// both rifles on the same low timber rack when the Pilot makes a trade.
pub(super) fn pickup(out: &mut DynamicMeshes, kind: WeaponKind, pos: Vec3) {
    static RACK: OnceLock<Part> = OnceLock::new();
    let rack = RACK.get_or_init(|| {
        let mut r = Part::default();
        for y in [-295, -185, -75] {
            r.block(p(0, y, -74), p(157, 53, 451), WALNUT);
        }
        r.block(p(0, -5, -74), p(163, 18, 457), BLUED);
        for z in [-435, 285] {
            r.block(p(0, -170, z), p(167, 153, 24), BLUED);
            r.block(p(0, -14, z), p(168, 30, 25), STEEL);
            r.block(p(0, -51, z), p(169, 5, 25), BRASS);
        }
        for z in [-212, 98] {
            r.block(p(0, 62, z), p(71, 55, 18), BLUED);
            for x in [-59, 59] {
                r.block(p(x, 135, z), p(12, 31, 18), BRASS);
            }
        }
        r.block(p(0, -72, -74), p(158, 22, 96), INK);
        r.block(p(0, -72, -74), p(160, 6, 74), TEAL);
        r.finish(false)
    });
    let rot = Quat::from_rotation_y(1.39);
    rack.place(out, pos, rot, 0.001);
    let receiver = pos + Vec3::Y * 0.17;
    rifle(kind).place(out, receiver, rot, 0.00115);
    BOLT.get_or_init(Part::bolt)
        .place(out, receiver, rot, 0.00115);
    MAGAZINE
        .get_or_init(Part::magazine)
        .place(out, receiver, rot, 0.00115);
}

pub(super) fn append(out: &mut DynamicMeshes, vm: &ViewmodelState<'_>) -> Vec3 {
    static GRIP: OnceLock<Part> = OnceLock::new();
    static LANTERN: OnceLock<Part> = OnceLock::new();
    static CARTRIDGE: OnceLock<Part> = OnceLock::new();

    let forward = look_direction(vm.camera.yaw, vm.camera.pitch);
    let base_up = Quat::from_axis_angle(forward, vm.camera.roll) * Vec3::Y;
    let right = forward.cross(base_up).normalize_or(Vec3::X);
    let up = right.cross(forward).normalize_or(Vec3::Y);
    let camera = Quat::from_mat3(&glam::Mat3::from_cols(right, up, -forward));

    out.motion.advance(vm, camera);
    let [travel, rise] = out
        .motion
        .recoil
        .sample(vm.weapon, vm.spec.recoil_kick, vm.tick, vm.subtick)
        .to_array();
    let m = out.motion;
    let stride = (m.speed / 9.2).clamp(0., 1.);
    let sway = m.phase.cos() * stride * 0.013 + m.turn * 0.31;
    let bob = m.phase.sin().powi(2) * stride * 0.015
        + (vm.time_sec * 2.35).sin() * 0.0018
        + m.tilt * 0.22
        + m.landing;
    let progress =
        1. - (vm.weapon.reload_remaining / vm.spec.reload_duration.max(0.01)).clamp(0., 1.);
    let fit = RifleFit::for_weapon(vm.weapon.kind);
    let reload = Reload::at(progress, fit.fore_end);
    let strafe = m.strafe * (1. - reload.raise);
    let (shift, cant) = m.traversal.carry(reload.raise);

    // Compress the viewmodel toward the camera so the muzzle stays close in tight quarters.
    let depth = 0.73;
    let grip = vm.camera.eye
        + camera
            * (shift
                + Vec3::new(
                    0.211 + sway - 0.024 * strafe + 0.022 * m.core_reach - 0.059 * reload.raise,
                    -0.193 - bob - 0.025 * stride + 0.059 * reload.raise + 0.013 * reload.seat,
                    -0.456 + travel - 0.042 * reload.raise,
                ))
            * depth;
    let angle = camera
        * cant
        * Quat::from_rotation_y(0.186 - m.turn + reload.raise * 0.18)
        * Quat::from_rotation_x(
            0.108 + rise - m.tilt - m.landing + 0.15 * reload.raise + 0.022 * reload.seat,
        )
        * Quat::from_rotation_z(
            -0.048 + reload.raise * 0.62 + m.turn * 0.95 - sway - 0.26 * rise
                + 0.084 * strafe
                + m.phase.sin() * stride * 0.022,
        );
    let scale = depth * 0.001;
    rifle(vm.weapon.kind).place(out, grip, angle, scale);
    let bolt = bolt_travel(
        vm.weapon.recoil_kick * (-18. * vm.subtick).exp(),
        vm.spec.recoil_kick,
        vm.weapon.ammo_in_mag == 0,
        if vm.weapon.reload_remaining > 0. {
            progress
        } else {
            0.
        },
    );
    BOLT.get_or_init(Part::bolt)
        .place(out, grip + angle * Vec3::Z * bolt * scale, angle, scale);
    let hand = grip + angle * (fit.trigger - TRIGGER) * scale;
    GRIP.get_or_init(Part::grip).place(out, hand, angle, scale);
    sleeve(
        out,
        hand + angle * RIGHT_WRIST * scale,
        vm.camera.eye + camera * Vec3::new(0.32, -0.34, -0.10),
        camera,
        scale,
    );
    let magazine_angle = angle * reload.tilt;
    let magazine = grip + angle * reload.magazine * scale;
    MAGAZINE
        .get_or_init(Part::magazine)
        .place(out, magazine, magazine_angle, scale);
    if vm.weapon.reload_remaining > 0. && (vm.weapon.ammo_in_mag > 0 || progress >= 0.52) {
        CARTRIDGE
            .get_or_init(Part::cartridge)
            .place(out, magazine, magazine_angle, scale);
    }

    if m.core_reach > 0.5 {
        let lift = smooth((1. - m.core_reach) * 2.);
        let pos = vm.camera.eye
            + camera * Vec3::new(-0.217 + sway, -0.169 - bob - lift * 0.49, -0.48) * depth;
        let tilt =
            camera * Quat::from_rotation_y(0.32) * Quat::from_rotation_z(-0.19 - lift * 0.42);
        LANTERN
            .get_or_init(Part::lantern)
            .place(out, pos, tilt, scale);
    } else {
        let shift = angle * (reload.hand - Vec3::Y * 500. * smooth(m.core_reach * 2.)) * scale;
        let support = traversal::Support {
            receiver: grip + shift,
            rotation: magazine_angle,
            camera,
            scale,
        };
        m.traversal.support(out, vm, support);
    }
    grip + angle * fit.muzzle * scale
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn magazine_and_support_hand_share_one_grasp_until_seated() {
        for spec in &orbital_rebellion_engine::WeaponCatalog::default().weapons {
            let fit = RifleFit::for_weapon(spec.kind);
            for i in 0..=100 {
                let r = Reload::at(i as f32 * 0.01, fit.fore_end);
                if (26..=80).contains(&i) {
                    let held = r.tilt.inverse() * (r.hand - r.magazine);
                    assert!((held + FORE_END).distance(MAGAZINE_BASE) < 0.001);
                }
                if i <= 27 || i >= 77 {
                    assert_eq!(r.magazine, Vec3::ZERO);
                    assert_eq!(r.tilt, Quat::IDENTITY);
                }
                if i == 0 || i == 100 {
                    assert_eq!(r.hand + FORE_END, fit.fore_end);
                    assert_eq!(r.raise + r.seat, 0.);
                }
            }
        }
    }

    #[test]
    fn reload_hides_the_exchange_and_lifts_the_replacement_from_the_left() {
        // At full raise with the Pilot standing still, the lower screen
        // edge is 36 degrees below the camera's forward direction.
        let receiver = p(152, -134, -498);
        let angle = Quat::from_rotation_y(0.366)
            * Quat::from_rotation_x(0.258)
            * Quat::from_rotation_z(0.572);
        let height = |t: f32| {
            let r = Reload::at(t, FORE_END);
            let top = receiver + angle * (r.magazine + r.tilt * p(30, 23, -113));
            top.y - top.z * 36_f32.to_radians().tan()
        };
        assert!(height(0.41) > 0.);
        for tick in 49..=55 {
            assert!(height(tick as f32 * 0.01) < 0.);
        }
        assert!(height(0.61) > 0.);
        let horizontal = |t| (angle * Reload::at(t, FORE_END).magazine).x;
        assert!(horizontal(0.61) < horizontal(0.41) - 75.);
    }

    #[test]
    fn bolt_cycles_and_stays_open_until_the_replacement_is_seated() {
        assert_eq!(bolt_travel(0.06, 0.06, false, 0.), 0.);
        assert!(bolt_travel(0.036, 0.06, false, 0.) > 68.);
        assert_eq!(bolt_travel(0., 0.06, false, 0.), 0.);
        assert_eq!(bolt_travel(0., 0.06, true, 0.76), 69.);
        assert_eq!(bolt_travel(0., 0.06, true, 0.86), 0.);
    }
}
