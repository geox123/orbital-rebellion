//! Rigid first-person parts in local millimetres. Bake the faceted profiles once,
//! then pose them in the existing dynamic batch with no extra draw calls.

use std::sync::OnceLock;

use glam::{Quat, Vec3};
use orbital_rebellion_engine::{SceneVertex, WeaponKind, traversal::look_direction};

use super::{DynamicMeshes, ViewmodelState, append_oriented_box};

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
        gun.block(p(0, 87, -258), p(2, 13, 3), light);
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
        mag.block(p(0, -89, -80), p(31, 3, 34), STEEL);
        for z in [-100, -80, -60] {
            mag.block(p(0, -74, z), p(32, 27, 3), BLUED);
        }
        mag.finish(false)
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
        hand.sleeve(p(203, -299, 138), p(43, -103, 74));
        hand.rod(p(30, -93, 74), p(26, -52, 76), 37.0, LEATHER);
        for i in 0..4 {
            let finger = p(-30, -52 - i * 18, 72 + i * 2);
            hand.rod(finger, finger + p(8, 0, -24), 10.0, LEATHER);
            hand.rod(finger + p(8, 0, -24), finger + p(50, 0, -24), 11.0, LEATHER);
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

/// Presentation-only motion. Input and shot direction always use the original
/// camera. The weapon responds with a small lag when turning or landing.
#[derive(Default, Clone, Copy)]
pub(super) struct Motion {
    last_look: Option<(f32, f32)>,
    turn: f32,
    tilt: f32,
    speed: f32,
    phase: f32,
    fall: f32,
    landing: f32,
    core_reach: f32,
    traversal: traversal::Handling,
}

impl Motion {
    fn advance(&mut self, vm: &ViewmodelState<'_>, camera: Quat) {
        let dt = vm.dt.clamp(0., 0.1);
        self.traversal.advance(vm, camera, dt);
        let look = (vm.camera.yaw, vm.camera.pitch);
        if let Some((yaw, pitch)) = self.last_look {
            let dy = look.0 - yaw;
            let dx = look.1 - pitch;
            self.turn = (self.turn * (-13. * dt).exp() + dy.sin() * 0.21).clamp(-0.055, 0.055);
            self.tilt = (self.tilt * (-13. * dt).exp() + dx * 0.17).clamp(-0.042, 0.042);
        }
        self.last_look = Some(look);
        let target =
            if vm.grounded && vm.traversal == orbital_rebellion_engine::TraversalState::Grounded {
                vm.move_speed.min(12.)
            } else {
                0.
            };
        self.speed += (target - self.speed) * (1. - (-14. * dt).exp());
        self.phase = (self.phase + dt * self.speed * 1.65) % std::f32::consts::TAU;
        self.landing *= (-13. * dt).exp();
        if vm.grounded && self.fall < -1.5 {
            self.landing = (-self.fall * 0.003).min(0.039);
        }
        self.fall = if vm.grounded { 0. } else { vm.vertical_speed };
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
    fn at(t: f32) -> Self {
        let enter = smooth((t - 0.065) / 0.19);
        let release = smooth((t - 0.805) / 0.17);
        let grasp = enter - release;
        let clear = (1. - grasp) * grasp * 4.;

        // Pull straight down until clear of the well. The replacement
        // comes up from the left and squares up before entering the well.
        let pull = smooth((t - 0.27) / 0.095) * smooth((0.765 - t) / 0.085);
        let out = smooth((t - 0.35) / 0.14) * smooth((0.69 - t) / 0.15);
        let turn = out * (1. - 2. * smooth((t - 0.445) / 0.13));
        let tilt = Quat::from_rotation_z(-0.37 * out) * Quat::from_rotation_x(turn * 0.33);
        let pivot = p(0, -57, -80);
        let seat = smooth((t - 0.728) / 0.038) * smooth((0.82 - t) / 0.054);
        let magazine = pivot - tilt * pivot
            + p(0, -107, 0) * pull
            + p(-201, -268, 37) * out
            + p(0, 0, 110) * turn;
        let hand = magazine + tilt * (p(5, -42, 134) * grasp + p(-47, -54, 0) * clear);
        Self {
            raise: smooth(t / 0.28) * smooth((1. - t) / 0.23),
            seat,
            tilt,
            magazine,
            hand,
        }
    }
}

// The simulation supplies an exponentially decaying kick. Recover its
// normalized age so that the shoulder takes the initial impulse, the barrel
// rises a beat later and the wrist checks that rise on the return stroke.
fn recoil(kind: WeaponKind, kick: f32, peak: f32) -> (f32, f32) {
    if kick <= 0.00001 || peak <= 0. {
        return (0., 0.);
    }
    // The carbine settles early. The rail-musket loads the shoulder
    // for longer before its nose dips. Never change the simulated ray.
    let rate = match kind {
        WeaponKind::CrownCoilCarbine => 1.24,
        WeaponKind::M76MinutemanRifle => 1.,
        WeaponKind::PilotRailMusket => 0.84,
    };
    let age = (peak / kick).ln().max(0.);
    let t = age * rate;
    let impulse = kick * (age - t).exp();
    let rise = impulse * (0.32 + t * (2.57 - 0.91 * t));
    let travel = impulse * (0.56 + 0.79 * t);
    (rise, travel)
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

fn rifle(kind: WeaponKind) -> (&'static Part, i32) {
    static M76: OnceLock<Part> = OnceLock::new();
    static CARBINE: OnceLock<Part> = OnceLock::new();
    static RAIL: OnceLock<Part> = OnceLock::new();
    let (cache, end) = match kind {
        WeaponKind::M76MinutemanRifle => (&M76, -415),
        WeaponKind::CrownCoilCarbine => (&CARBINE, -400),
        WeaponKind::PilotRailMusket => (&RAIL, -493),
    };
    (cache.get_or_init(|| Part::weapon(kind)), end)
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
    rifle(kind).0.place(out, receiver, rot, 0.00115);
    BOLT.get_or_init(Part::bolt)
        .place(out, receiver, rot, 0.00115);
    MAGAZINE
        .get_or_init(Part::magazine)
        .place(out, receiver, rot, 0.00115);
}

pub(super) fn append(out: &mut DynamicMeshes, vm: &ViewmodelState<'_>) -> Vec3 {
    static GRIP: OnceLock<Part> = OnceLock::new();
    static LANTERN: OnceLock<Part> = OnceLock::new();

    let forward = look_direction(vm.camera.yaw, vm.camera.pitch);
    let base_up = Quat::from_axis_angle(forward, vm.camera.roll) * Vec3::Y;
    let right = forward.cross(base_up).normalize_or(Vec3::X);
    let up = right.cross(forward).normalize_or(Vec3::Y);
    let camera = Quat::from_mat3(&glam::Mat3::from_cols(right, up, -forward));

    out.motion.advance(vm, camera);
    let m = out.motion;
    let stride = (m.speed / 9.2).clamp(0., 1.);
    let sway = m.phase.cos() * stride * 0.013 + m.turn * 0.31;
    let bob = m.phase.sin().powi(2) * stride * 0.015
        + (vm.time_sec * 2.35).sin() * 0.0018
        + m.tilt * 0.22
        + m.landing;
    let progress =
        1. - (vm.weapon.reload_remaining / vm.spec.reload_duration.max(0.01)).clamp(0., 1.);
    let reload = Reload::at(progress);
    let (shift, cant) = m.traversal.carry(reload.raise);
    let (rise, travel) = recoil(vm.weapon.kind, vm.weapon.recoil_kick, vm.spec.recoil_kick);

    // Compress the viewmodel toward the camera so the muzzle stays close in tight quarters.
    let depth = 0.73;
    let grip = vm.camera.eye
        + camera
            * (shift
                + Vec3::new(
                    0.211 + sway + 0.022 * m.core_reach - 0.059 * reload.raise,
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
        * Quat::from_rotation_z(-0.048 + reload.raise * 0.62 + m.turn * 0.95 - sway - 0.26 * rise);
    let scale = depth * 0.001;
    let (weapon, end) = rifle(vm.weapon.kind);
    weapon.place(out, grip, angle, scale);
    let bolt = bolt_travel(
        vm.weapon.recoil_kick,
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
    GRIP.get_or_init(Part::grip).place(out, grip, angle, scale);
    let magazine_angle = angle * reload.tilt;
    MAGAZINE.get_or_init(Part::magazine).place(
        out,
        grip + angle * reload.magazine * scale,
        magazine_angle,
        scale,
    );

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
    grip + angle * p(0, 20, end) * scale
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn magazine_and_support_hand_share_one_grasp_until_seated() {
        for i in 0..=100 {
            let r = Reload::at(i as f32 * 0.01);
            if (26..=80).contains(&i) {
                let held = r.tilt.inverse() * (r.hand - r.magazine);
                assert!(held.distance(p(5, -42, 134)) < 0.001);
            }
            if i <= 27 || i >= 77 {
                assert_eq!(r.magazine, Vec3::ZERO);
                assert_eq!(r.tilt, Quat::IDENTITY);
            }
            if i == 0 || i == 100 {
                assert_eq!(r.hand, Vec3::ZERO);
                assert_eq!(r.raise + r.seat, 0.);
            }
        }
    }

    #[test]
    fn bolt_cycles_and_stays_open_until_the_replacement_is_seated() {
        assert_eq!(bolt_travel(0.06, 0.06, false, 0.), 0.);
        assert!(bolt_travel(0.036, 0.06, false, 0.) > 68.);
        assert_eq!(bolt_travel(0., 0.06, false, 0.), 0.);
        assert_eq!(bolt_travel(0., 0.06, true, 0.76), 69.);
        assert_eq!(bolt_travel(0., 0.06, true, 0.86), 0.);
    }

    #[test]
    fn recoil_rises_after_initial_impulse_and_returns_to_zero() {
        for peak in [0.045, 0.06, 0.11] {
            let at = |t: f32| recoil(WeaponKind::M76MinutemanRifle, peak * (-18. * t).exp(), peak);
            let settle = |kind| recoil(kind, peak * (-18_f32 * 0.11).exp(), peak).1;
            assert!(settle(WeaponKind::CrownCoilCarbine) < at(0.11).1);
            assert!(at(0.11).1 < settle(WeaponKind::PilotRailMusket));
            let (rise, travel) = at(0.);
            assert!(travel > 0. && at(0.04).0 > rise);
            assert!(at(0.19).0 < 0. && at(0.19).1 < travel);
            assert_eq!(at(1.), (0., 0.));
        }
    }
}
