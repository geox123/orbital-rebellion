//! Tactical Frame equipment in local millimetres. The same cached assemblies
//! travel with a severed arm, a Field Graft or a dropped weapon.

use std::sync::OnceLock;

use glam::{Quat, Vec3, vec3};
use orbital_rebellion_engine::{
    ArmPoseSnapshot, ArmSide, Faction, FrameCombatSnapshot, FrameModelKind, FrameRigDimensions,
    FrameRole, FrameWeaponKind, LimbSocket, SceneVertex,
};

use super::armor::panel;
use crate::combat_visuals::viewmodel::{BLUED, BRASS, BUFF, Color, INK, Part, STEEL, WALNUT};

const NAVY: Color = [0.036, 0.078, 0.15, 1.0];
const IVORY: Color = [0.72, 0.73, 0.72, 1.0];
const CRIMSON: Color = [0.47, 0.027, 0.036, 1.0];
const CYAN: Color = [0.065, 0.76, 1.35, 1.0];
const AMBER: Color = [1.25, 0.30, 0.045, 1.0];

// Handle frames use +Y along the grip, -Z out through the fingers. The
// socket under the heel of the hand is also the end of the lower arm.
const RIGHT_WRIST: Vec3 = vec3(0.165, -0.068, 0.244);
const LEFT_WRIST: Vec3 = vec3(-0.165, -0.068, 0.244);
// In weapon space the palm (-X) sits below the fore-end (-Y),
// the index (+Y) leads toward the muzzle (-Z), and the thumb stays left.
const SUPPORT_PALM: Quat = Quat::from_xyzw(-0.5, -0.5, 0.5, 0.5);
// The flared cuff needs more room beside a fore-end than a pistol grip.
const SUPPORT_WRIST: Vec3 = vec3(-0.224, -0.109, 0.38);
const TRIGGER: Vec3 = vec3(0., -0.349, 0.054);
pub(super) const WEAPON_WRIST: Vec3 = vec3(
    TRIGGER.x + RIGHT_WRIST.x,
    TRIGGER.y + RIGHT_WRIST.y,
    TRIGGER.z + RIGHT_WRIST.z,
);
// Pull the supporting elbow in on a short handguard. A long barrel
// balances farther forward. Both contacts stay clear of the magazine.
fn support_socket(kind: Option<FrameWeaponKind>) -> Vec3 {
    let reach = match kind {
        Some(FrameWeaponKind::RangerScatterCarbine | FrameWeaponKind::SpectrePulseCarbine) => 0.89,
        Some(FrameWeaponKind::LonghunterHeavyRailgun | FrameWeaponKind::ArbalestLinearCannon) => {
            1.15
        }
        _ => 1.025,
    };
    vec3(0., 0., -reach)
}

pub(super) struct Wrist {
    pub pose: ArmPoseSnapshot,
    pub grip: f32,
    pub root: Quat,
    pub kind: FrameModelKind,
    pub right: bool,
}

#[derive(Clone, Copy)]
pub(super) enum ArmGear {
    Free,
    Weapon(FrameWeaponKind),
    Shield {
        raised: bool,
    },
    Support {
        rotation: Quat,
        buckler: bool,
    },
    Draw {
        rotation: Quat,
        close: f32,
        buckler: bool,
    },
}

pub(crate) fn is_hammer(kind: FrameWeaponKind) -> bool {
    matches!(
        kind,
        FrameWeaponKind::FoundryBreachCannon | FrameWeaponKind::AegisSiegeProjector
    )
}

// The hand is centered between the two stops on the wrapped haft. In
// hand space +Y runs from little finger to index and +Z back to the cuff.
const HAMMER_GRIP: Vec3 = vec3(0., -0.173, 0.355);
pub(super) const HAMMER_WRIST: Vec3 = vec3(0.023, -0.058, 0.307);

pub(super) fn tool_wrist(right: bool) -> Vec3 {
    if right {
        HAMMER_WRIST
    } else {
        HAMMER_WRIST.with_x(-HAMMER_WRIST.x)
    }
}

fn hammer_palm(rot: Quat) -> Quat {
    rot * Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)
}

pub(crate) fn hammer_center(arm: ArmPoseSnapshot) -> (Vec3, Quat) {
    let head = arm.aim_dir.normalize_or(Vec3::NEG_Z);
    let heel = arm.elbow - arm.wrist;
    let out = head
        .cross(heel)
        .try_normalize()
        .unwrap_or_else(|| super::orient_along(head) * Vec3::X);
    let rot = Quat::from_mat3(&glam::Mat3::from_cols(out, out.cross(head), -head));
    (arm.wrist - hammer_palm(rot) * HAMMER_WRIST, rot)
}

/// The same socket drives the mesh and the third-person muzzle flash.
pub(crate) fn weapon_mount(arm: ArmPoseSnapshot, kind: FrameWeaponKind) -> (Vec3, Quat) {
    if is_hammer(kind) {
        let (center, rot) = hammer_center(arm);
        (center - rot * HAMMER_GRIP, rot)
    } else {
        let rot = super::orient_along(arm.aim_dir);
        (arm.wrist - rot * WEAPON_WRIST, rot)
    }
}

fn shield_handle(heavy: bool) -> Vec3 {
    vec3(0., if heavy { 0.412 } else { 0. }, -0.113)
}

pub(crate) fn shouldered(c: &FrameCombatSnapshot) -> bool {
    !c.shield_raised
        && !c.limb(LimbSocket::LeftArm).severed
        && !c.limb(LimbSocket::RightArm).severed
        && matches!(
            c.primary_weapon,
            Some(
                FrameWeaponKind::FrameRailMusket
                    | FrameWeaponKind::RangerScatterCarbine
                    | FrameWeaponKind::SpectrePulseCarbine
                    | FrameWeaponKind::LonghunterHeavyRailgun
                    | FrameWeaponKind::CrownHeavyAutocannon
                    | FrameWeaponKind::ArbalestLinearCannon
            )
        )
}

pub(super) fn support_grip(rot: Quat, kind: Option<FrameWeaponKind>) -> (Vec3, Quat) {
    let palm = rot * SUPPORT_PALM;
    (
        rot * (support_socket(kind) - WEAPON_WRIST) + palm * SUPPORT_WRIST,
        palm,
    )
}

/// Both grips move as one rigid assembly. Fit the trigger hand before the
/// elbow solve so the final support hand can always meet the handguard.
pub(crate) fn fit_rifle(c: &mut FrameCombatSnapshot) {
    let left = FrameRigDimensions::for_kind(c.limb(LimbSocket::LeftArm).origin_kind);
    let right = FrameRigDimensions::for_kind(c.limb(LimbSocket::RightArm).origin_kind);
    let off = support_grip(
        super::orient_along(c.right_arm_pose.aim_dir),
        c.primary_weapon,
    )
    .0;
    let support = c.left_arm_pose.shoulder - off;
    let fire = c.right_arm_pose.shoulder;
    let wrist = &mut c.right_arm_pose.wrist;
    for _ in 0..3 {
        for (center, dims, side) in [
            (fire, right, ArmSide::Right),
            (support, left, ArmSide::Left),
        ] {
            let radius = dims.upper_arm_len(side) + dims.forearm_len(side) - 0.083;
            *wrist = center + (*wrist - center).clamp_length_max(radius);
        }
    }
}

// Only the left chain moves to meet a supporting grip. In particular, the
// firing hand, barrel and the simulated shot stay fixed through recoil.
pub(super) fn seat_support_hand(mut combat: FrameCombatSnapshot) -> (FrameCombatSnapshot, ArmGear) {
    let left = combat.limb(LimbSocket::LeftArm);
    let other = if combat.has_offhand_shield {
        ArmGear::Shield {
            raised: combat.shield_raised,
        }
    } else {
        ArmGear::Free
    };
    if !shouldered(&combat) || combat.downed || combat.active_graft.is_some() {
        return (combat, other);
    }
    let rot = super::orient_along(combat.right_arm_pose.aim_dir);
    let (offset, grip_rot) = support_grip(rot, combat.primary_weapon);
    let root = combat.tilt_rotation();
    let pose = &mut combat.left_arm_pose;
    let target = combat.right_arm_pose.wrist + offset;
    let reach = target - pose.shoulder;
    let distance = reach.length();
    let dims = FrameRigDimensions::for_kind(left.origin_kind);
    let upper = dims.upper_arm_len(ArmSide::Left);
    let lower = dims.forearm_len(ArmSide::Left);
    if distance > upper + lower - 0.001 || distance < (upper - lower).abs() + 0.01 {
        return (combat, other);
    }
    let axis = reach / distance;
    let pole = (root * vec3(-1., -0.46, 0.21))
        .reject_from_normalized(axis)
        .normalize_or(Vec3::NEG_X);
    let along = (upper * upper - lower * lower + distance * distance) / (2. * distance);
    pose.elbow =
        pose.shoulder + axis * along + pole * (upper * upper - along * along).max(0.).sqrt();
    pose.wrist = target;
    (
        combat,
        ArmGear::Support {
            rotation: grip_rot,
            buckler: combat.has_offhand_shield,
        },
    )
}

pub(super) fn append_arm_gear(
    verts: &mut Vec<SceneVertex>,
    indices: &mut Vec<u32>,
    socket: Wrist,
    gear: ArmGear,
) {
    let Wrist {
        kind,
        pose,
        root,
        right,
        grip,
    } = socket;
    let crown = kind.faction() == Faction::OrbitalCrown;
    let axis = (pose.wrist - pose.elbow).normalize_or(-Vec3::Y);
    let fore_rot = root * Quat::from_rotation_arc(-Vec3::Y, root.inverse() * axis);
    if crate::chassis::available(kind) {
        static CUFFS: [OnceLock<Part>; 2] = [const { OnceLock::new() }; 2];
        CUFFS[crown as usize]
            .get_or_init(|| wrist_cuff(crown))
            .place_on_buffers(verts, indices, pose.wrist, fore_rot, 0.001);
    } else {
        static SLEEVES: [OnceLock<Part>; 2] = [const { OnceLock::new() }; 2];
        let sleeve = SLEEVES[crown as usize].get_or_init(|| forearm(crown));
        sleeve.place_on_buffers(
            verts,
            indices,
            pose.elbow,
            fore_rot,
            pose.elbow.distance(pose.wrist) * 0.001,
        );
    }
    let heavy = kind.role() == FrameRole::Breacher;
    // The Assault buckler folds onto the outside of the forearm, freeing
    // the hand for a two-handed carry or a secondary tool.
    if matches!(
        gear,
        ArmGear::Support { buckler: true, .. }
            | ArmGear::Draw { buckler: true, .. }
            | ArmGear::Shield { raised: false }
    ) && !heavy
    {
        static BRACERS: [OnceLock<Part>; 2] = [const { OnceLock::new() }; 2];
        let up = -axis;
        let out = (root * Vec3::NEG_X)
            .reject_from_normalized(axis)
            .normalize_or(root * Vec3::NEG_Z);
        let basis = glam::Mat3::from_cols(up.cross(out), up, out);
        BRACERS[crown as usize]
            .get_or_init(|| bracer(crown))
            .place_on_buffers(
                verts,
                indices,
                pose.elbow.lerp(pose.wrist, 0.56),
                Quat::from_mat3(&basis),
                0.001,
            );
    }
    let (rotation, shape) = match gear {
        ArmGear::Weapon(wpn) => {
            let (origin, rot) = weapon_mount(pose, wpn);
            append_frame_weapon(verts, indices, wpn, origin, rot);
            if is_hammer(wpn) {
                (hammer_palm(rot), Grasp::Hammer)
            } else {
                (rot, Grasp::Closed)
            }
        }
        ArmGear::Shield { raised: false } if !heavy => (super::orient_along(axis), Grasp::Relaxed),
        ArmGear::Shield { raised } => {
            let rot = if raised {
                super::orient_along(pose.aim_dir)
            } else {
                root * Quat::from_rotation_y(0.64) * Quat::from_rotation_x(-0.12)
            };
            let anchor = pose.wrist - rot * (shield_handle(heavy) + LEFT_WRIST);
            append_shield(verts, indices, kind, anchor, rot);
            (rot, Grasp::Closed)
        }
        ArmGear::Support { rotation, .. } => (rotation, Grasp::Support),
        ArmGear::Draw { rotation, .. } => (rotation, Grasp::Hammer),
        ArmGear::Free => (super::orient_along(axis), Grasp::Relaxed),
    };
    static HANDS: [OnceLock<Hand>; 16] = [const { OnceLock::new() }; 16];
    let key = (crown as usize * 2 + right as usize) * 4 + shape as usize;
    let origin = pose.wrist - rotation * shape.wrist(right);
    let hand = HANDS[key].get_or_init(|| hand(crown, right, shape));
    hand.palm
        .place_on_buffers(verts, indices, origin, rotation, 0.001);
    let mut pivot = origin;
    let mut q = rotation;
    for (i, link) in hand.links.iter().enumerate() {
        if link.first {
            pivot = origin;
            q = rotation;
        }
        // Apply each hinge in the parent link's frame. A moving fingertip
        // never pulls its neighbors out of the knuckle or shifts the stock.
        let around = pivot + q * link.base;
        let angle = if let ArmGear::Draw { close, .. } = gear {
            // Uncurl around the knuckle before the wrist leaves either grip.
            let release = if i < 12 {
                [-0.58, -0.86, -0.83][i % 3]
            } else {
                0.27
            };
            release * (1. - close) * if right { 1. } else { -1. }
        } else if matches!(shape, Grasp::Relaxed) {
            link.angle * grip
        } else {
            link.angle * (grip - 1.)
        };
        q *= Quat::from_rotation_y(angle);
        pivot = around - q * link.base;
        link.part.place_on_buffers(verts, indices, pivot, q, 0.001);
    }
}

fn p(x: i32, y: i32, z: i32) -> Vec3 {
    Vec3::new(x as f32, y as f32, z as f32)
}

fn axial(part: &mut Part, from: i32, to: i32, radius: f32, color: Color) {
    part.rod(p(0, 0, from), p(0, 0, to), radius, color);
}

fn wrist_cuff(crown: bool) -> Part {
    let mut cuff = Part::default();
    let y = |mm| p(0, mm, 0);
    // Seat the jagged end of the imported forearm inside a flared
    // coupler. Leave the narrower bearing free to turn below it.
    cuff.taper(y(283), y(-40), 166., 115., INK);
    cuff.taper(y(128), y(10), 233., 216., if crown { IVORY } else { STEEL });
    cuff.taper(y(12), y(-27), 218., 168., BLUED);
    cuff.rod(y(54), y(28), 225., if crown { CRIMSON } else { BRASS });
    cuff.rod(y(22), y(9), 222., STEEL);
    cuff.finish(false)
}

fn bracer(crown: bool) -> Part {
    let mut part = Part::default();
    // The hidden hinges extend into the radius of the armored sleeve.
    panel(&mut part, p(0, 0, 186), p(165, 286, 98), 47., BLUED);
    panel(&mut part, p(0, 0, 296), p(236, 361, 87), 58., STEEL);
    panel(
        &mut part,
        p(0, 0, 378),
        p(208, 343, 37),
        28.,
        if crown { IVORY } else { NAVY },
    );
    for y in [-242, 242] {
        part.block(
            p(0, y, 416),
            p(132, 17, 5),
            if crown { CRIMSON } else { BRASS },
        );
    }
    axial(&mut part, 405, 447, 124., BLUED);
    axial(&mut part, 444, 461, 91., BRASS);
    axial(&mut part, 460, 471, 74., STEEL);
    part.finish(false)
}

fn forearm(crown: bool) -> Part {
    let mut part = Part::default();
    let coat = if crown { IVORY } else { NAVY };
    let along = |y: i32| p(0, -y, 0);
    part.taper(along(0), along(998), 192., 129., BLUED);
    part.rod(along(8), along(326), 207., STEEL);
    panel(&mut part, along(548), p(224, 311, 222), 78., coat);
    for y in [138, 199, 828, 912] {
        part.rod(
            along(y),
            along(y + 33),
            if y < 300 { 225. } else { 182. },
            INK,
        );
    }
    part.rod(
        along(842),
        along(909),
        194.,
        if crown { CRIMSON } else { BRASS },
    );
    part.taper(along(937), along(1000), 166., 134., STEEL);
    for s in [-1, 1] {
        panel(
            &mut part,
            p(0, -553, 222 * s),
            p(126, 212, 26),
            18.,
            if crown { IVORY } else { [0.53, 0.44, 0.32, 1.] },
        );
        for x in [-88, 88] {
            for y in [-413, -678] {
                part.rod(p(x, y, s * 243), p(x, y, s * 254), 18., BLUED);
            }
        }
    }
    part.finish(false)
}

#[derive(Clone, Copy)]
enum Grasp {
    Closed,
    Support,
    Relaxed,
    Hammer,
}

impl Grasp {
    fn wrist(self, right: bool) -> Vec3 {
        match self {
            Self::Hammer => tool_wrist(right),
            Self::Support => SUPPORT_WRIST,
            _ if right => RIGHT_WRIST,
            _ => LEFT_WRIST,
        }
    }
}

struct Link {
    part: Part,
    base: Vec3,
    first: bool,
    angle: f32,
}

struct Hand {
    palm: Part,
    links: Vec<Link>,
}

// The web of the thumb seats against the forward stop. The knuckle
// line slopes back toward the little finger, so the haft crosses the
// palm diagonally even though the wrap itself is a straight cylinder.
fn hammer_hand(crown: bool) -> Hand {
    let mut palm = Part::default();
    let mut links = Vec::with_capacity(15);
    let coat = if crown { IVORY } else { NAVY };
    let trim = if crown { CRIMSON } else { BRASS };
    let wrist = HAMMER_WRIST * 1000.;
    palm.rod(wrist - Vec3::X * 98., wrist + Vec3::X * 98., 115., BLUED);
    for (width, r, color) in [(116., 79., STEEL), (125., 56., INK), (131., 32., BRASS)] {
        palm.rod(wrist - Vec3::X * width, wrist + Vec3::X * width, r, color);
    }
    palm.taper(wrist, p(103, -8, 151), 94., 107., BLUED);
    panel(&mut palm, p(137, -4, 121), p(61, 155, 93), 30., STEEL);
    panel(&mut palm, p(157, 0, 32), p(47, 161, 100), 23., INK);
    panel(&mut palm, p(192, 0, 92), p(33, 152, 105), 22., coat);
    panel(&mut palm, p(222, 0, 130), p(7, 125, 7), 3., trim);
    for y in [-112, 112] {
        palm.rod(p(220, y, 27), p(228, y, 27), 14., BLUED);
        palm.rod(p(226, y, 27), p(230, y, 27), 8., STEEL);
    }

    // Bevel each shell along its own segment. Keep the hinge bores
    // exposed between shells and the softer pads against the wrap.
    let mut digit = |points: [Vec3; 4], width: f32, thumb: bool| {
        for (j, pair) in points.windows(2).enumerate() {
            let [a, b] = [pair[0], pair[1]];
            let mut link = Part::default();
            let r = width - 2. * j as f32;
            let pin = Vec3::Y * (width - 2.);
            link.rod(a - pin, a + pin, width + 1., INK);
            link.rod(a - pin * 1.04, a + pin * 1.04, r * 0.63, STEEL);
            link.taper(a, b, r, r - 3., BLUED);
            let axis = b - a;
            let mut shell = Part::default();
            let outer = if j == 0 || thumb { coat } else { EDGE_GRAY };
            let length = (axis.length() * 0.5 - 13.).max(21.);
            panel(&mut shell, Vec3::ZERO, vec3(r + 3., r, length), 11., outer);
            if j == 2 {
                panel(
                    &mut shell,
                    Vec3::Z * length,
                    vec3(r, r - 1., 20.),
                    10.,
                    STEEL,
                );
            }
            shell.place_on_buffers(
                &mut link.vertices,
                &mut link.indices,
                a.lerp(b, 0.5),
                Quat::from_rotation_arc(Vec3::Z, axis.normalize()),
                1.,
            );
            links.push(Link {
                part: link.finish(false),
                base: a * 0.001,
                first: j == 0,
                angle: if thumb {
                    -0.014
                } else {
                    [0.013, 0.021, 0.039][j]
                },
            });
        }
    };
    for (y, setback, tip, width) in [
        (126, 3, 2, 39.),
        (40, -9, 13, 40.),
        (-46, 13, 7, 38.),
        (-126, 38, -24, 34.),
    ] {
        let root = p(156, y, -57 + setback);
        panel(
            &mut palm,
            root + p(29, 0, 12),
            vec3(39., width, 53.),
            16.,
            coat,
        );
        digit(
            [
                root,
                p(82 + setback / 3, y - 6, -142),
                p(-83, y - 10, -140),
                p(-154, y - 6, tip),
            ],
            width,
            false,
        );
    }
    // Oppose the index and middle fingers from the other side, over
    // their tips. The thumb cannot share the fingers' curl radius.
    digit(
        [
            p(69, 80, 167),
            p(-83, 116, 156),
            p(-196, 107, 81),
            p(-218, 45, -88),
        ],
        49.,
        true,
    );
    Hand {
        palm: palm.finish(false),
        links,
    }
}

fn hand(crown: bool, right: bool, shape: Grasp) -> Hand {
    if matches!(shape, Grasp::Hammer) {
        let mut hand = hammer_hand(crown);
        if !right {
            // Mirror the glove once in the mesh cache. Keep +Y toward the
            // head of the axe, including on a grafted Militia arm.
            let reflect = |part: &mut Part| {
                for v in &mut part.vertices {
                    v.position[0] *= -1.;
                    v.normal[0] *= -1.;
                    v.outline_normal[0] *= -1.;
                }
                for tri in part.indices.as_chunks_mut::<3>().0 {
                    tri.swap(1, 2);
                }
            };
            reflect(&mut hand.palm);
            for link in &mut hand.links {
                reflect(&mut link.part);
                link.base.x *= -1.;
                link.angle *= -1.;
            }
        }
        return hand;
    }
    let mut part = Part::default();
    let mut links = Vec::with_capacity(14);
    let sign = if right { 1 } else { -1 };
    let at = |x, y, z| p(x * sign, y, z);
    let coat = if crown { IVORY } else { NAVY };
    let wrist = shape.wrist(right) * 1000.;
    let radius = match shape {
        Grasp::Support => 151,
        _ => 81,
    };
    // Wrist bearing, back of the palm and a metacarpal armor plate.
    part.rod(wrist - Vec3::X * 98., wrist + Vec3::X * 98., 113., BLUED);
    part.rod(wrist - Vec3::X * 118., wrist + Vec3::X * 118., 75., STEEL);
    part.rod(wrist - Vec3::X * 124., wrist + Vec3::X * 124., 39., INK);
    if matches!(shape, Grasp::Support) {
        // Join the back of the plate without passing through the handguard.
        part.taper(wrist, at(230, 0, 123), 93., 61., STEEL);
    } else {
        part.taper(wrist, at(radius + 50, 0, 38), 93., 113., STEEL);
    }
    panel(
        &mut part,
        at(radius + 52, 0, 40),
        p(61, 160, 136),
        42.,
        BLUED,
    );
    panel(
        &mut part,
        at(radius + 105, 1, 50),
        p(30, 144, 124),
        24.,
        coat,
    );
    for y in [-85, 85] {
        part.rod(at(radius + 126, y, 51), at(radius + 146, y, 51), 15., STEEL);
    }
    // One rolling knuckle and three hinged links per finger. The four
    // knuckles stagger across the stock, wrapping the actual grip radius.
    for i in 0..4 {
        let y = 128 - i * 84;
        let reach = radius + 52;
        let knuckle = at(reach, y, -59);
        let (a, b, c) = if matches!(shape, Grasp::Relaxed) {
            let d = if i == 3 { 23 } else { 0 };
            (
                at(reach - 21, y, -186 + d),
                at(58, y, -271 + d),
                at(-26, y, -306 + d),
            )
        } else {
            (
                at(reach * 53 / 100, y, -reach * 91 / 100),
                at(-reach * 50 / 100, y, -reach * 91 / 100),
                at(-reach, y, -23),
            )
        };
        for (j, (start, end)) in [(knuckle, a), (a, b), (b, c)].into_iter().enumerate() {
            let mut link = Part::default();
            link.rod(start, end, 37., if crown { EDGE_GRAY } else { STEEL });
            link.rod(start - Vec3::Y * 37., start + Vec3::Y * 37., 42., INK);
            link.rod(start.lerp(end, 0.14), start.lerp(end, 0.80), 41., EDGE_GRAY);
            if j == 2 {
                link.rod(c.lerp(b, 0.36), c, 40., BLUED);
            }
            let angle = match shape {
                Grasp::Relaxed => [0.37, 0.46, 0.53][j] * (0.84 + i as f32 * 0.054),
                Grasp::Closed if right && i == 0 => [0.10, 0.21, 0.32][j],
                _ => [0.021, 0.044, 0.087][j],
            };
            links.push(Link {
                part: link.finish(false),
                base: start * 0.001,
                first: j == 0,
                angle: sign as f32 * angle,
            });
        }
        panel(&mut part, knuckle + at(23, 0, 9), p(39, 38, 57), 19., coat);
    }
    // Opposing thumb on the other side of the handle, under the tang.
    let base = at(radius + 10, 55, radius + 46);
    let mid = at(-46, 91, radius + 44);
    let tip = at(-radius - 34, 101, 15);
    for (start, end, first) in [(base, mid, true), (mid, tip, false)] {
        let mut link = Part::default();
        link.rod(
            start,
            end,
            if first { 54. } else { 46. },
            if first { STEEL } else { BLUED },
        );
        link.rod(start.lerp(end, 0.19), start.lerp(end, 0.91), 50., EDGE_GRAY);
        let angle = if matches!(shape, Grasp::Relaxed) {
            -0.19
        } else {
            -0.051
        };
        links.push(Link {
            part: link.finish(false),
            base: start * 0.001,
            first,
            angle: angle * sign as f32,
        });
    }
    Hand {
        palm: part.finish(false),
        links,
    }
}

const EDGE_GRAY: Color = [0.32, 0.344, 0.365, 1.];

fn weapon(kind: FrameWeaponKind) -> Part {
    use FrameWeaponKind::*;
    let mut gun = Part::default();
    let crown = matches!(
        kind,
        CrownHeavyAutocannon | ArbalestLinearCannon | AegisSiegeProjector | SpectrePulseCarbine
    );
    let long = matches!(kind, LonghunterHeavyRailgun | ArbalestLinearCannon);
    let breach = is_hammer(kind);
    let compact = matches!(kind, RangerScatterCarbine | SpectrePulseCarbine);
    let stock = if compact {
        INK
    } else if crown {
        IVORY
    } else {
        WALNUT
    };
    let enamel = if compact {
        STEEL
    } else if crown {
        CRIMSON
    } else {
        NAVY
    };
    let light = if crown { AMBER } else { CYAN };

    if !breach {
        // Keep the shoulder stock above the elbow line when the weapon rests
        // on the hip. Its narrow throat leaves room for the opposing thumb.
        gun.taper(p(0, 2, 120), p(0, 89, 675), 95., 124., stock);
        panel(&mut gun, p(0, 58, 622), p(114, 114, 108), 39., stock);
        gun.block(p(0, 66, 748), p(137, 142, 24), BLUED);
        gun.block(p(0, 66, 717), p(129, 136, 11), BRASS);
        panel(&mut gun, p(0, -37, -310), p(158, 148, 518), 29., BLUED);
        gun.block(p(0, -101, -545), p(165, 85, 277), stock);
        let mag = if compact || crown { 245 } else { 129 };
        panel(
            &mut gun,
            p(0, -148 - mag, -367),
            p(115, mag, 114),
            21.,
            STEEL,
        );
        gun.block(p(0, -148 - 2 * mag, -367), p(122, 20, 116), enamel);
        for sign in [-1, 1] {
            for z in [-415, -367, -319] {
                gun.block(p(114 * sign, -148 - mag, z), p(6, mag - 42, 9), BLUED);
            }
        }
        axial(&mut gun, 186, -665, 151., STEEL);
        axial(&mut gun, 59, -287, 157., BRASS);
        for z in [130, -180, -331, -628] {
            axial(&mut gun, z + 23, z - 23, 170., BLUED);
            axial(&mut gun, z + 9, z - 9, 173., BRASS);
        }
        for side in [-1, 1] {
            gun.block(p(159 * side, -68, -68), p(16, 84, 189), enamel);
            gun.block(p(175 * side, -57, -63), p(8, 24, 88), BRASS);
            gun.block(p(184 * side, -57, -63), p(4, 11, 65), light);
            for z in [76, -203, -740] {
                gun.rod(p(163 * side, -79, z), p(184 * side, -79, z), 23., STEEL);
            }
        }
        // Top rail, scope rings and coated objective lens on long weapons.
        gun.block(p(0, 172, -270), p(68, 27, 344), INK);
        if long {
            for z in [-470, -80] {
                gun.block(p(0, 227, z), p(52, 49, 39), STEEL);
                gun.rod(p(0, 310, z + 21), p(0, 310, z - 21), 101., BRASS);
            }
            gun.rod(p(0, 310, 110), p(0, 310, -651), 86., BLUED);
            gun.taper(p(0, 310, -600), p(0, 310, -832), 86., 125., STEEL);
            gun.rod(p(0, 310, -790), p(0, 310, -855), 127., BLUED);
            gun.rod(p(0, 310, -850), p(0, 310, -859), 92., light);
        } else {
            for z in (0..6).map(|i| i * 94 - 561) {
                gun.block(p(0, 211, z), p(66, 13, 26), STEEL);
            }
        }
    }
    if breach {
        // The siege weapon's opposed striking faces protect a central bore.
        // The open aperture remains the actual projectile origin.
        let grip = HAMMER_GRIP * 1000.;
        let haft = |z| grip.with_z(z);
        gun.rod(
            haft(729.),
            haft(-501.),
            81.,
            if crown { INK } else { WALNUT },
        );
        // Knurled wrap and positive stops on either side of the closed
        // hand. The butt weight follows the same axis as the wrist socket.
        gun.rod(haft(556.), haft(153.), 95., INK);
        for j in 0..9 {
            let z = 538. - j as f32 * 44.;
            gun.rod(
                haft(z),
                haft(z - 21.),
                101.,
                if crown { BLUED } else { WALNUT },
            );
        }
        gun.taper(haft(708.), haft(803.), 92., 145., BLUED);
        gun.rod(
            haft(803.),
            haft(846.),
            143.,
            if crown { BRASS } else { STEEL },
        );
        gun.taper(haft(846.), haft(901.), 141., 88., INK);
        for z in [687., 592., 154., -426.] {
            gun.rod(
                haft(z),
                haft(z - 39.),
                96.,
                if crown { BRASS } else { STEEL },
            );
        }
        gun.taper(haft(-433.), haft(-725.), 95., 114., BLUED);
        gun.rod(haft(-642.), haft(-1533.), 102., STEEL);
        gun.rod(
            haft(-702.),
            haft(-1358.),
            117.,
            if crown { BLUED } else { WALNUT },
        );
        for z in [-739, -1204, -1349] {
            gun.rod(haft(z as f32 + 32.), haft(z as f32 - 32.), 129., INK);
            gun.rod(haft(z as f32 + 9.), haft(z as f32 - 9.), 134., BRASS);
        }
        panel(&mut gun, p(0, 0, -1590), p(223, 419, 204), 66., STEEL);
        for side in [-1, 1] {
            panel(
                &mut gun,
                p(0, side * 501, -1590),
                p(289, 211, 281),
                56.,
                if crown { IVORY } else { BLUED },
            );
            panel(
                &mut gun,
                p(0, side * 705, -1590),
                p(271, 42, 258),
                23.,
                if crown { BRASS } else { STEEL },
            );
            panel(
                &mut gun,
                p(0, side * 665, -1590),
                p(282, 18, 272),
                13.,
                if crown { AMBER } else { INK },
            );
            gun.rod(
                p(-236, side * 135, -1590),
                p(236, side * 135, -1590),
                94.,
                BRASS,
            );
            gun.rod(
                p(-253, side * 135, -1590),
                p(253, side * 135, -1590),
                66.,
                BLUED,
            );
        }
        axial(&mut gun, -1765, -1868, 181., INK);
        axial(&mut gun, -1862, -1894, 167., STEEL);
        axial(&mut gun, -1890, -1899, 133., INK);
        axial(&mut gun, -1897, -1901, 67., light);
    } else if kind == CrownHeavyAutocannon {
        panel(&mut gun, p(0, 0, -1174), p(158, 192, 559), 39., IVORY);
        for s in [-1, 1] {
            gun.block(p(157 * s, 0, -1174), p(7, 78, 472), INK);
            for z in (-1560..-738).step_by(111) {
                gun.block(p(165 * s, 0, z), p(8, 61, 16), STEEL);
            }
            gun.block(p(131 * s, 156, -1187), p(16, 19, 507), BLUED);
        }
        axial(&mut gun, -1645, -2140, 78., STEEL);
        axial(&mut gun, -1945, -2157, 111., INK);
        axial(&mut gun, -2156, -2169, 95., STEEL);
        axial(&mut gun, -2168, -2171, 68., INK);
    } else if compact {
        axial(&mut gun, -643, -1530, 109., STEEL);
        panel(&mut gun, p(0, 0, -938), p(152, 174, 391), 26., BLUED);
        for z in (-1210..-611).step_by(97) {
            gun.block(p(0, 0, z), p(155, 101, 28), INK);
            gun.block(p(0, 184, z), p(63, 17, 21), STEEL);
        }
        axial(&mut gun, -1408, -1600, 112., BLUED);
        axial(&mut gun, -1598, -1604, 70., INK);
    } else if kind == ArbalestLinearCannon {
        axial(&mut gun, -641, -3100, 63., INK);
        for s in [-1, 1] {
            panel(&mut gun, p(s * 99, 0, -1862), p(72, 118, 1260), 21., IVORY);
            gun.block(p(s * 168, 0, -1888), p(6, 48, 1164), INK);
            gun.block(p(s * 176, 0, -1860), p(4, 15, 943), BRASS);
            for z in (-2650..-1188).step_by(123) {
                gun.block(p(s * 180, 0, z), p(3, 16, 17), AMBER);
            }
            gun.block(p(s * 101, 122, -1862), p(54, 9, 1237), BLUED);
        }
    } else if kind == FrameRailMusket {
        axial(&mut gun, -640, -2519, 91., STEEL);
        gun.taper(p(0, -44, -631), p(0, -40, -2177), 135., 94., WALNUT);
        gun.rod(p(0, 63, -661), p(0, 63, -2486), 68., BLUED);
        for z in [-920, -1705, -2120] {
            axial(&mut gun, z + 28, z - 28, 152., BLUED);
            axial(&mut gun, z + 6, z - 6, 154., BRASS);
        }
        axial(&mut gun, -2461, -2551, 103., BLUED);
        axial(&mut gun, -2548, -2555, 70., INK);
    } else {
        // Rail-Musket accelerator. Thin luminous gaps read between separate
        // steel guide rails and a succession of wound copper collars.
        let end = -3070;
        axial(&mut gun, -640, -975, 169., stock);
        axial(&mut gun, -935, end, 73., BLUED);
        for side in [-1, 1] {
            gun.block(
                p(side * 102, 0, (end - 904) / 2),
                p(41, 79, (-end - 900) / 2),
                STEEL,
            );
            gun.block(
                p(side * 128, 81, (end - 918) / 2),
                p(11, 7, (-end - 930) / 2),
                BRASS,
            );
        }
        for z in (-end / 4 + 430..-end - 75).step_by(301) {
            axial(&mut gun, -z + 46, -z - 46, 165., BLUED);
            axial(&mut gun, -z + 32, -z - 32, 171., BRASS);
            axial(&mut gun, -z + 11, -z - 11, 174., BUFF);
            for dz in [74, 103, 132, 161, 190, 219] {
                axial(
                    &mut gun,
                    -z - dz + 6,
                    -z - dz - 6,
                    145.,
                    [0.49, 0.15, 0.038, 1.],
                );
            }
        }
        axial(&mut gun, end + 40, end - 89, 164., STEEL);
        axial(&mut gun, end - 80, end - 140, 153., BLUED);
        axial(&mut gun, end - 134, end - 141, 128., BRASS);
        axial(&mut gun, end - 138, end - 145, 92., INK);
    }
    // The cartridge housing on the carbines and line rifles is lighter
    // than the siege assembly. Keep the bore, wrist and muzzle fixed.
    if !breach {
        for v in &mut gun.vertices {
            v.position[0] *= 0.84;
            v.position[1] *= 0.89;
        }
        let grip = TRIGGER * 1000.;
        if matches!(kind, FrameRailMusket | LonghunterHeavyRailgun) {
            let rail = support_socket(Some(kind)) * 1000.;
            gun.rod(rail + Vec3::Z * 159., rail - Vec3::Z * 159., 147., WALNUT);
            for end in [-1., 1.] {
                let c = rail + Vec3::Z * end * 156.;
                gun.rod(c + Vec3::Z * 12., c - Vec3::Z * 12., 151., BRASS);
            }
        }
        gun.rod(grip + Vec3::Y * 237., grip - Vec3::Y * 216., 81., INK);
        gun.rod(grip - Vec3::Y * 188., grip - Vec3::Y * 228., 97., BRASS);
        // Trigger housing and stop immediately in front of the index link.
        gun.rod(p(0, -141, -87), p(0, -257, -104), 20., STEEL);
        gun.rod(p(0, -134, -180), p(0, -285, -166), 21., BLUED);
        gun.rod(p(0, -285, -166), p(0, -285, 9), 18., BLUED);
    }
    gun.finish(false)
}

/// A chamfered plate extruded along the shield's normal. Coordinates run
/// counterclockwise on the back, with the armored face towards local -Z.
fn plate(
    part: &mut Part,
    half_width: i32,
    half_height: i32,
    depth: i32,
    thickness: i32,
    color: Color,
) {
    let x = half_width;
    let y = half_height;
    let cut = x / 3;
    let rim = [
        (x - cut, y),
        (-x + cut, y),
        (-x, y - cut),
        (-x, -y + cut * 2),
        (-x + cut, -y),
        (x - cut, -y),
        (x, -y + cut * 2),
        (x, y - cut),
    ];
    let face = |i: usize| p(rim[i].0, rim[i].1, depth);
    let back = |i: usize| face(i) + Vec3::Z * thickness as f32;
    let mut triangle = |a: Vec3, b: Vec3, c: Vec3| {
        let n = (b - a).cross(c - a).normalize().to_array();
        for v in [a, b, c] {
            part.indices.push(part.vertices.len() as u32);
            part.vertices.push(SceneVertex {
                position: v.to_array(),
                normal: n,
                color,
                outline_normal: n,
                uv: [0.0; 2],
                material_id: 0,
            });
        }
    };
    for i in 0..rim.len() {
        let j = (i + 1) % rim.len();
        triangle(face(i), face(j), back(i));
        triangle(back(i), face(j), back(j));
        if i > 0 && j > 0 {
            triangle(face(0), face(j), face(i));
            triangle(back(0), back(i), back(j));
        }
    }
}

fn shield(crown: bool, heavy: bool) -> Part {
    let mut part = Part::default();
    let enamel = if crown { IVORY } else { NAVY };
    let stripe = if crown { CRIMSON } else { BRASS };
    let (w, h) = if heavy { (762, 1740) } else { (376, 552) };
    // A full-depth D handle, with the wrist clear of the back plate.
    let grip = shield_handle(heavy) * 1000.;
    part.rod(grip - Vec3::Y * 262., grip + Vec3::Y * 262., 81., INK);
    for sign in [-1., 1.] {
        let end = grip + Vec3::Y * (sign * 242.);
        part.rod(end, end.with_z(-451.), 57., STEEL);
        part.rod(end.with_z(-340.), end.with_z(-419.), 106., BLUED);
    }
    plate(&mut part, w, h, -533, 130, INK);
    plate(
        &mut part,
        w - 13,
        h - 16,
        -565,
        54,
        if heavy && crown { BRASS } else { STEEL },
    );
    plate(&mut part, w - 44, h - 55, -592, 36, enamel);
    if heavy {
        for s in [-1, 1] {
            panel(
                &mut part,
                p(s * (w - 119), 0, -598),
                p(43, h - 516, 28),
                17.,
                if crown { BRASS } else { STEEL },
            );
            for y in [-h + 630, 0, h - 630] {
                part.rod(
                    p(s * (w - 119), y, -619),
                    p(s * (w - 119), y, -639),
                    31.,
                    INK,
                );
            }
            panel(
                &mut part,
                p(s * 315, -216, -592),
                p(264, 904, 53),
                37.,
                if crown { IVORY } else { [0.23, 0.25, 0.26, 1.] },
            );
            for y in [-873, 459] {
                part.rod(p(s * 368, y, -640), p(s * 368, y, -665), 42., BLUED);
            }
        }
        if crown {
            panel(&mut part, p(0, 48, -650), p(96, 1491, 79), 41., IVORY);
            panel(&mut part, p(0, 1335, -736), p(101, 222, 24), 16., BRASS);
            panel(&mut part, p(0, 234, -736), p(38, 544, 23), 13., BRASS);
            panel(&mut part, p(0, 234, -761), p(21, 516, 10), 7., AMBER);
            panel(&mut part, p(0, -1350, -736), p(101, 219, 28), 17., BRASS);
        } else {
            // Reinforced vision slot and iron feet on the Sapper's pavise.
            panel(&mut part, p(0, 1111, -610), p(429, 199, 83), 45., STEEL);
            panel(&mut part, p(0, 1111, -688), p(364, 132, 24), 19., INK);
            panel(
                &mut part,
                p(0, 1111, -714),
                p(274, 59, 12),
                9.,
                [0.41, 0.51, 0.54, 1.],
            );
            for s in [-1, 1] {
                panel(
                    &mut part,
                    p(s * 328, -1426, -613),
                    p(131, 195, 44),
                    29.,
                    STEEL,
                );
            }
        }
    } else {
        for s in [-1, 1] {
            part.block(p((w - 112) * s, 0, -597), p(17, h * 2 / 3, 10), stripe);
            for y in [-h / 2, 0, h / 2] {
                let x = (w - 112) * s;
                part.rod(p(x, y, -588), p(x, y, -624), 34., STEEL);
            }
            part.block(p(s * (w - 112), 0, -631), p(27, 143, 14), BLUED);
            part.block(
                p(s * (w - 112), 0, -647),
                p(12, 105, 5),
                if crown { AMBER } else { CYAN },
            );
            for y in [-300, 300] {
                part.rod(p(s * (w - 200), y, -402), p(0, 0, -210), 47., BLUED);
            }
        }
        for y in [-h + 260, h - 220] {
            part.block(p(0, y, -596), p(w - 166, 44, 13), stripe);
            part.block(p(0, y, -611), p(w - 243, 13, 5), INK);
        }
        axial(&mut part, -586, -626, 284., INK);
        axial(&mut part, -622, -671, 254., BRASS);
        axial(&mut part, -664, -679, 217., BLUED);
        for i in 0..6 {
            let (s, c) = (i as f32 * std::f32::consts::TAU / 6.0).sin_cos();
            let v = Vec3::new(c, s, 0.0);
            part.rod(
                v * 140.0 - Vec3::Z * 673.0,
                v * 140.0 - Vec3::Z * 701.0,
                28.,
                STEEL,
            );
        }
        axial(&mut part, -672, -699, 91., STEEL);
        axial(&mut part, -698, -711, 55., BUFF);
    }
    let mut part = part.finish(false);
    for vertex in &mut part.vertices {
        let [x, y, z] = vertex.position;
        vertex.uv = [0.001 * (x + z * 0.35), 0.001 * y];
    }
    part
}

// Keep the visible muzzle tied to each model's foremost point on local -Z.
fn cached_weapon(kind: FrameWeaponKind) -> &'static (Part, f32) {
    static GEAR: [OnceLock<(Part, f32)>; FrameWeaponKind::ALL.len()] =
        [const { OnceLock::new() }; FrameWeaponKind::ALL.len()];
    GEAR[kind as usize].get_or_init(|| {
        let part = weapon(kind);
        let barrel = part
            .vertices
            .iter()
            .map(|v| -v.position[2])
            .fold(0.0, f32::max)
            * 0.001;
        (part, barrel)
    })
}

pub(crate) fn weapon_barrel(kind: FrameWeaponKind) -> f32 {
    cached_weapon(kind).1
}

pub(super) fn append_frame_weapon(
    verts: &mut Vec<SceneVertex>,
    indices: &mut Vec<u32>,
    kind: FrameWeaponKind,
    origin: Vec3,
    rot: Quat,
) {
    cached_weapon(kind)
        .0
        .place_on_buffers(verts, indices, origin, rot, 0.001);
}

pub(super) fn append_shield(
    verts: &mut Vec<SceneVertex>,
    indices: &mut Vec<u32>,
    kind: FrameModelKind,
    anchor: Vec3,
    rot: Quat,
) {
    static SHIELDS: [OnceLock<Part>; 4] = [const { OnceLock::new() }; 4];
    let crown = kind.faction() == Faction::OrbitalCrown;
    let heavy = kind.role() == FrameRole::Breacher;
    let part = SHIELDS[2 * crown as usize + heavy as usize].get_or_init(|| shield(crown, heavy));
    part.place_on_buffers(verts, indices, anchor, rot, 0.001);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn underhand_support_clears_the_fore_end_when_aiming_and_drawing() {
        for kind in FrameModelKind::ROSTER_ALL {
            let combat =
                FrameCombatSnapshot::new(1, kind, vec3(-12., 2., 34.), 1.73, &Default::default());
            if !shouldered(&combat) {
                continue;
            }
            let weapon = combat.primary_weapon.unwrap();
            let cuff = wrist_cuff(kind.faction() == Faction::OrbitalCrown);
            let dims = FrameRigDimensions::for_kind(kind);
            // Project the housing ahead of the magazine onto the line
            // from the bore to the wrist. The entire cuff must clear it.
            let out = (SUPPORT_PALM * SUPPORT_WRIST).with_z(0.).normalize();
            let edge = cached_weapon(weapon)
                .0
                .vertices
                .iter()
                .map(|v| Vec3::from(v.position) * 0.001)
                .filter(|p| p.z < -0.49)
                .map(|p| p.dot(out))
                .fold(0., f32::max);
            let steps = if kind == FrameModelKind::Minuteman {
                10
            } else {
                0
            };
            for pitch in [-0.84, 0., 0.78, 1.2] {
                for step in 0..=steps {
                    let mut c = combat;
                    let aim = c.tilt_rotation() * Quat::from_rotation_x(pitch) * Vec3::NEG_Z;
                    c.right_arm_pose.aim_dir = aim;
                    super::super::brace_weapon(&mut c, 0.);
                    let mut stride = crate::motion::Stride::default();
                    stride.powered = true;
                    stride.lift = step as f32 / 10.;
                    stride.brace(&mut c);
                    assert_eq!(step > 0, stride.belt.is_some());
                    let (gear, (origin, rot)) = if let Some(draw) = stride.belt {
                        (draw.left, draw.supported_rifle.unwrap())
                    } else {
                        assert_eq!(c.right_arm_pose.aim_dir, aim);
                        let (seated, gear) = seat_support_hand(c);
                        c = seated;
                        (gear, weapon_mount(c.right_arm_pose, weapon))
                    };
                    let ArmGear::Support { rotation, .. } = gear else {
                        panic!("Lost support on {kind:?}");
                    };
                    let palm = rot.inverse() * rotation;
                    assert!((palm * Vec3::Y).dot(Vec3::NEG_Z) > 0.999);
                    assert!((palm * Vec3::NEG_X).dot(Vec3::NEG_Y) > 0.999);
                    let arm = c.left_arm_pose;
                    let socket = origin + rot * support_socket(c.primary_weapon);
                    assert!(socket.distance(arm.wrist - rotation * SUPPORT_WRIST) < 0.0001);
                    let upper = dims.upper_arm_len(ArmSide::Left);
                    let lower = dims.forearm_len(ArmSide::Left);
                    assert!((arm.elbow.distance(arm.shoulder) - upper).abs() < 1e-4);
                    assert!((arm.elbow.distance(arm.wrist) - lower).abs() < 1e-4);
                    let root = c.tilt_rotation();
                    let axis = (arm.wrist - arm.elbow).normalize();
                    let fore = root * Quat::from_rotation_arc(-Vec3::Y, root.inverse() * axis);
                    for v in &cuff.vertices {
                        let offset = arm.wrist - socket + fore * (Vec3::from(v.position) * 0.001);
                        let gap = (rot.inverse() * offset).dot(out) - edge;
                        assert!(gap > 0., "{kind:?} {pitch} {step} {gap}");
                    }
                }
            }
        }
    }

    #[test]
    fn hammer_fingers_encircle_the_wrap_with_the_thumb_toward_the_head() {
        for (kind, crown) in [
            (FrameModelKind::IronwallSapper, false),
            (FrameModelKind::Aegis, true),
        ] {
            let mut c = FrameCombatSnapshot::new(1, kind, Vec3::ZERO, 1.27, &Default::default());
            super::super::rest_in_foundry(&mut c, 0.);
            let arm = c.right_arm_pose;
            let (mount, rot) = weapon_mount(arm, c.primary_weapon.unwrap());
            let palm = hammer_palm(rot);
            let center = arm.wrist - palm * HAMMER_WRIST;
            assert!(center.distance(mount + rot * HAMMER_GRIP) < 0.0001);
            assert!((palm * Vec3::Y).dot(arm.aim_dir) > 0.999);
            let hand = hand(crown, true, Grasp::Hammer);
            assert_eq!(hand.links.len(), 15);
            let mut prev = f32::INFINITY;
            for finger in hand.links[..12].as_chunks::<3>().0 {
                let knuckle = finger[0].base;
                let tip = finger[2].base;
                assert!(knuckle.x > 0.10 && tip.x < 0. && tip.z < -0.10);
                assert!(knuckle.y < prev);
                prev = knuckle.y;
                for link in finger {
                    for v in &link.part.vertices {
                        let pos = Vec3::from_array(v.position) * 0.001;
                        let z = HAMMER_GRIP.z - pos.y;
                        assert!((0.153..0.556).contains(&z));
                    }
                }
            }
            let thumb = &hand.links[14];
            assert!(thumb.base.x < -0.17 && thumb.base.y > 0.08);
            assert!(
                thumb
                    .part
                    .vertices
                    .iter()
                    .any(|v| v.position[0] < -200. && v.position[1] < 60. && v.position[2] < -55.)
            );
        }
    }

    #[test]
    fn free_fingers_close_independently_with_the_palm_anchored() {
        let kind = FrameModelKind::RangerCourier;
        let pose =
            FrameCombatSnapshot::new(1, kind, Vec3::ZERO, 0., &Default::default()).left_arm_pose;
        let mesh = |grip| {
            let mut vertices = Vec::new();
            append_arm_gear(
                &mut vertices,
                &mut Vec::new(),
                Wrist {
                    pose,
                    grip,
                    root: Quat::IDENTITY,
                    kind,
                    right: false,
                },
                ArmGear::Free,
            );
            vertices
        };
        let open = mesh(0.);
        let closed = mesh(1.);
        let free = hand(false, false, Grasp::Relaxed);
        let mut index = open.len()
            - free
                .links
                .iter()
                .map(|l| l.part.vertices.len())
                .sum::<usize>();
        assert!(
            open[..index]
                .iter()
                .zip(&closed)
                .all(|(a, b)| a.position == b.position)
        );
        for (i, link) in free.links.iter().enumerate() {
            let range = index..index + link.part.vertices.len();
            let travel = open[range.clone()]
                .iter()
                .zip(&closed[range.clone()])
                .map(|(a, b)| Vec3::from(a.position).distance(Vec3::from(b.position)))
                .fold(0., f32::max);
            assert!(travel > if i < 12 && i % 3 == 2 { 0.12 } else { 0.01 });
            index = range.end;
        }
    }

    #[test]
    fn supporting_arm_meets_the_fore_end_without_stretching_or_steering_the_shot() {
        for kind in [
            FrameModelKind::Minuteman,
            FrameModelKind::LonghunterRifleman,
        ] {
            let mut combat =
                FrameCombatSnapshot::new(1, kind, vec3(-12., 2., 34.), 1.73, &Default::default());
            let dims = FrameRigDimensions::for_kind(kind);
            for i in 0..64 {
                super::super::rest_in_foundry(&mut combat, i as f32 * 0.11);
                let right = combat.right_arm_pose;
                let (seated, gear) = seat_support_hand(combat);
                let ArmGear::Support { rotation, .. } = gear else {
                    panic!("Lost the support grip on {kind:?} at step {i}");
                };
                assert_eq!(right.wrist, seated.right_arm_pose.wrist);
                assert_eq!(right.aim_dir, seated.right_arm_pose.aim_dir);
                let arm = seated.left_arm_pose;
                assert!(
                    (arm.elbow.distance(arm.shoulder) - dims.upper_arm_len(ArmSide::Left)).abs()
                        < 1e-4
                );
                assert!(
                    (arm.wrist.distance(arm.elbow) - dims.forearm_len(ArmSide::Left)).abs() < 1e-4
                );
                let (mount, rot) = weapon_mount(right, combat.primary_weapon.unwrap());
                assert!(
                    (arm.wrist - rotation * SUPPORT_WRIST)
                        .distance(mount + rot * support_socket(combat.primary_weapon))
                        < 1e-4
                );
            }
            combat.shield_raised = true;
            assert!(!matches!(
                seat_support_hand(combat).1,
                ArmGear::Support { .. }
            ));
            combat.shield_raised = false;
            combat.limb_mut(LimbSocket::RightArm).severed = true;
            assert!(!matches!(
                seat_support_hand(combat).1,
                ArmGear::Support { .. }
            ));
        }
    }

    #[test]
    fn wrist_bearing_follows_the_hand_through_every_loadout_and_recoil() {
        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        for kind in FrameModelKind::ROSTER_ALL {
            let mut combat =
                FrameCombatSnapshot::new(1, kind, vec3(1., 0., -7.), -0.8, &Default::default());
            super::super::rest_in_foundry(&mut combat, 0.);
            for action in [false, true] {
                if action {
                    combat.right_arm_pose.aim_dir = vec3(0.41, 0.26, -0.95).normalize();
                    super::super::brace_weapon(&mut combat, 0.5);
                    combat.right_arm_pose.wrist += vec3(0.08, 0.13, 0.19);
                }
                let wpn = FrameWeaponKind::default_for_chassis(kind);
                for (right, gear, shape) in [
                    (
                        true,
                        ArmGear::Weapon(wpn),
                        if is_hammer(wpn) {
                            Grasp::Hammer
                        } else {
                            Grasp::Closed
                        },
                    ),
                    (false, ArmGear::Shield { raised: action }, Grasp::Closed),
                    (false, ArmGear::Free, Grasp::Relaxed),
                ] {
                    let pose = if right {
                        combat.right_arm_pose
                    } else {
                        combat.left_arm_pose
                    };
                    let root = combat.tilt_rotation();
                    vertices.clear();
                    indices.clear();
                    append_arm_gear(
                        &mut vertices,
                        &mut indices,
                        Wrist {
                            pose,
                            root,
                            kind,
                            right,
                            grip: if action { 1. } else { 0. },
                        },
                        gear,
                    );
                    let hand = hand(kind.faction() == Faction::OrbitalCrown, right, shape);
                    let wrist = vertices.len()
                        - hand.palm.vertices.len()
                        - hand
                            .links
                            .iter()
                            .map(|l| l.part.vertices.len())
                            .sum::<usize>();
                    // The first bearing is a capped 16-sided cylinder. Its center
                    // must coincide with the wrist even after the weapon kicks.
                    let center = vertices[wrist..wrist + 64]
                        .iter()
                        .map(|v| Vec3::from_array(v.position))
                        .sum::<Vec3>()
                        / 64.;
                    assert!(center.distance(pose.wrist) < 1e-4);
                    assert!(
                        vertices
                            .iter()
                            .all(|v| Vec3::from_array(v.normal).is_finite())
                    );
                }
            }
        }
    }

    #[test]
    fn all_frame_gear_reuses_local_uvs_and_outward_faces_across_poses() {
        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        let rotation = Quat::from_rotation_x(0.59) * Quat::from_rotation_y(-1.87);
        let origin = Vec3::new(1.7, 3.8, -2.0);
        for kind in FrameWeaponKind::ALL {
            let start = vertices.len();
            append_frame_weapon(
                &mut vertices,
                &mut indices,
                kind,
                Vec3::ZERO,
                Quat::IDENTITY,
            );
            let split = vertices.len();
            append_frame_weapon(&mut vertices, &mut indices, kind, origin, rotation);
            for (a, b) in vertices[start..split].iter().zip(&vertices[split..]) {
                assert_eq!(a.uv, b.uv);
                assert_eq!(a.material_id, b.material_id);
                let expected = origin + rotation * Vec3::from_array(a.position);
                assert!(expected.abs_diff_eq(Vec3::from_array(b.position), 1e-5));
            }
        }
        for kind in FrameModelKind::ROSTER_ALL {
            append_shield(&mut vertices, &mut indices, kind, origin, rotation);
        }
        assert!(vertices.iter().all(|v| v.uv.iter().all(|x| x.is_finite())));
        assert!(indices.len().is_multiple_of(3));
        for triangle in indices.as_chunks::<3>().0 {
            let [a, b, c] = triangle.map(|i| Vec3::from_array(vertices[i as usize].position));
            let face = (b - a).cross(c - a).normalize();
            for i in triangle {
                let n = Vec3::from_array(vertices[*i as usize].normal);
                assert!(face.dot(n) > 0.9);
            }
        }
    }
}
