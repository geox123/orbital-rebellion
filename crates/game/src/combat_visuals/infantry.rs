//! Shared visual rig for Infantry and remote Pilots. Only transforms and stride
//! interpolation live here. Hit tests and movement remain in the simulation.
use glam::{Quat, Vec3};
use orbital_rebellion_engine::{
    Faction, InfantryBotSnapshot, PlayerId, PlayerNetState, SceneVertex, TracerSnapshot, WeaponKind,
};
use std::{collections::HashMap, f32::consts::TAU};

use super::{DynamicMeshes, append_oriented_box};

pub(crate) mod field;
mod model;

type Color = [f32; 4];
const FIELD: Color = [0.265, 0.216, 0.142, 1.];
const LEATHER: Color = [0.128, 0.069, 0.035, 1.];
const IVORY: Color = [0.89, 0.86, 0.78, 1.];
const CRIMSON: Color = [0.54, 0.025, 0.038, 1.];

pub struct RemotePilotPose {
    id: PlayerId,
    position: Vec3,
    faction: Faction,
    yaw: f32,
}

impl RemotePilotPose {
    pub fn on_foot(p: &PlayerNetState, position: Vec3) -> Option<Self> {
        (p.deployed && !p.downed && p.active_frame_id.is_none()).then_some(Self {
            id: p.player_id,
            position,
            faction: p.faction,
            yaw: p.yaw,
        })
    }
}

#[derive(Default)]
pub(super) struct Formation {
    infantry: HashMap<u32, Gait>,
    pilots: HashMap<PlayerId, Gait>,
}

// Position in metres while planted, correction in local centimetres while
// swinging. Preserve the twist of a planted foot through small steering changes.
#[derive(Clone, Copy, Default)]
struct Foot {
    anchor: Option<(Vec3, Quat)>,
    correction: Vec3,
    twist: Quat,
}

type Feet = [(Vec3, Quat); 2];

#[derive(Clone, Copy)]
struct Stop {
    from: Feet,
    time: f32,
}

impl Stop {
    fn settle(self) -> Feet {
        // Land the swinging foot first. Keep the support planted until
        // weight has transferred, then take one short balancing step.
        let first = usize::from(self.from[1].0.y > self.from[0].0.y);
        std::array::from_fn(|i| {
            let (start, boot) = self.from[i];
            let (end, flat) = step(0., 0., if i == 0 { 1. } else { -1. }, Vec3::NEG_Z);
            let delay = if i == first { 0. } else { 0.115 };
            let t = super::viewmodel::smooth((self.time - delay) / 0.15);
            let lift = (start - end).with_y(0.).length().min(24.) * t * (1. - t);
            (start.lerp(end, t) + Vec3::Y * lift, boot.slerp(flat, t))
        })
    }
}

#[derive(Clone, Copy)]
struct Gait {
    contacts: [Foot; 2],
    feet: Feet,
    stop: Option<Stop>,
    sample_time: f32,
    last: Vec3,
    phase: f32,
    speed: f32,
    velocity: Vec3,
    breath: f32,
    seed: u32,
    health: Option<f32>,
    hit: f32,
    shot_age: f32,
    shot_direction: Vec3,
}

impl Gait {
    fn new(position: Vec3, seed: u32) -> Self {
        let phase = (seed % 67) as f32 * 2.4 % TAU;
        Self {
            contacts: [Foot::default(); 2],
            feet: [1., -1.].map(|sign| step(0., 0., sign, Vec3::NEG_Z)),
            stop: None,
            sample_time: 0.,
            last: position,
            phase,
            speed: 0.,
            velocity: Vec3::ZERO,
            breath: phase,
            seed,
            health: None,
            hit: 0.,
            shot_age: 2.,
            shot_direction: Vec3::NEG_Z,
        }
    }
    fn advance(&mut self, position: Vec3, dt: f32) {
        let movement = (position - self.last).with_y(0.);
        let delta = movement.length();
        self.last = position;
        self.hit *= (-dt * 9.).exp();
        self.shot_age += dt;
        self.breath = (self.breath + dt * (1.93 + 0.23 * (self.seed % 3) as f32)) % TAU;
        self.sample_time += dt;
        if delta > (dt * 8. + 0.1).clamp(2., 6.) {
            self.sample_time = 0.;
            self.contacts = [Foot::default(); 2];
            self.stop = None;
            self.shot_age = 2.;
            self.speed = 0.;
            self.velocity = Vec3::ZERO;
        } else if dt > 0. {
            // At high refresh rates the renderer sees several copies of a
            // snapshot. Measure velocity over the whole sample interval.
            if delta > 0.0001 {
                self.stop = None;
            } else if let Some(stop) = &mut self.stop {
                stop.time += dt;
            } else if self.sample_time < 0.038 {
                return;
            } else if self.speed > 0.24 {
                self.stop = Some(Stop {
                    from: self.feet,
                    time: dt,
                });
            }
            let elapsed = std::mem::take(&mut self.sample_time);
            let speed = (delta / elapsed).min(24.);
            let blend = 1. - (-elapsed * 15.).exp();
            self.velocity = self
                .velocity
                .lerp(movement.normalize_or_zero() * speed, blend);
            self.speed += (speed - self.speed) * blend;
            let (length, _) = gait_shape((self.speed / 4.8).min(1.));
            self.phase = (self.phase + TAU * delta / length) % TAU;
        }
    }

    fn ready(&self) -> f32 {
        // Infantry fire every 0.85 s. Hold a cheek weld across the volley,
        // then ease the rifle down if there is no subsequent shot.
        super::viewmodel::smooth((1.32 - self.shot_age) / 0.42)
    }

    fn face(&mut self, yaw: f32, dt: f32) -> f32 {
        let aim = Quat::from_rotation_y(-yaw) * self.shot_direction;
        let bearing = (-aim.x).atan2(-aim.z);
        // Pivot the pelvis for large target changes. Leave the remaining
        // angle to the shoulders, with the rifle aligned to the tracer.
        let yaw = yaw + (bearing - bearing.clamp(-0.65, 0.65)) * self.ready();
        if let Some(stop) = self.stop {
            self.feet = stop.settle();
            if stop.time > 0.045 {
                self.contacts = [Foot::default(); 2];
            }
            if stop.time >= 0.28 {
                self.speed = 0.;
                self.velocity = Vec3::ZERO;
                self.stop = None;
            }
            return yaw;
        }
        let facing = Quat::from_rotation_y(yaw);
        let run = (self.speed / 4.8).min(1.);
        let forward = (facing.inverse() * self.velocity).normalize_or(Vec3::NEG_Z);
        let (_, stance) = gait_shape(run);
        for (i, sign) in [1., -1.].into_iter().enumerate() {
            let phase = (self.phase / TAU + i as f32 * 0.5).fract();
            let (ankle, foot) = step(phase, run, sign, forward);
            let plant = &mut self.contacts[i];
            if phase < stance && run > 0.05 {
                let (point, rotation) = *plant
                    .anchor
                    .get_or_insert_with(|| (self.last + facing * ankle * 0.01, facing));
                let local = facing.inverse() * (point - self.last) * 100.;
                let offset = local.with_y(ankle.y) - ankle;
                let twist = facing.inverse() * rotation;
                // Let the foot replant on a hard reversal or cross-step
                // before the ankle can drag through the opposite shin.
                if offset.length_squared() < 22. * 22.
                    && local.x * sign >= 6.
                    && local.z.abs() < 47.
                    && twist.w.abs() > 0.96
                {
                    plant.correction = offset;
                    plant.twist = twist;
                    self.feet[i] = (ankle + offset, twist * foot);
                    continue;
                }
            }
            plant.anchor = None;
            let keep = (-dt * 29.).exp();
            plant.correction *= keep;
            plant.twist = Quat::IDENTITY.slerp(plant.twist, keep);
            let mut ankle = ankle + plant.correction;
            ankle.x = sign * (ankle.x * sign).clamp(6., 34.);
            self.feet[i] = (ankle, plant.twist * foot);
        }
        yaw
    }

    fn react(&mut self, bot: &InfantryBotSnapshot, tracers: &[TracerSnapshot]) -> Option<usize> {
        if self
            .health
            .replace(bot.health)
            .is_some_and(|old| bot.health < old)
        {
            self.hit = 1.;
        }
        let rifle = match bot.faction {
            Faction::ContinentalMilitia => WeaponKind::M76MinutemanRifle,
            Faction::OrbitalCrown => WeaponKind::CrownCoilCarbine,
        };
        // Infantry tracers originate at a 1.25 m socket, recorded on the
        // firing tick. Compare with the back-projected position so moving
        // shooters stay associated with their own rounds.
        for (index, shot) in tracers.iter().enumerate() {
            if shot.weapon != rifle || shot.hit_target || shot.age > 0.12 {
                continue;
            }
            let socket = bot.position + Vec3::Y * 1.25 - self.velocity * shot.age;
            if socket.distance_squared(shot.start) < 0.16 * 0.16 {
                self.shot_age = shot.age;
                self.shot_direction = (shot.end - shot.start).normalize_or(Vec3::NEG_Z);
                return Some(index);
            }
        }
        None
    }
}

pub fn append_infantry_bots(
    out: &mut DynamicMeshes,
    bots: &[InfantryBotSnapshot],
    tracers: &[TracerSnapshot],
) {
    let dt = out.delta;
    out.infantry_muzzles.resize(tracers.len(), None);
    for bot in bots {
        if !bot.alive {
            out.formation.infantry.remove(&bot.id);
            continue;
        }
        let gait = out
            .formation
            .infantry
            .entry(bot.id)
            .or_insert_with(|| Gait::new(bot.position, bot.id));
        gait.advance(bot.position, dt);
        let shot = gait.react(bot, tracers);
        let yaw = gait.face(bot.yaw, dt);
        let pose = *gait;
        let muzzle = append_fighter(out, bot.position, yaw, bot.faction, pose, false);
        if let Some(index) = shot {
            out.infantry_muzzles[index] = Some(muzzle);
        }
    }
}

pub fn append_remote_pilots(out: &mut DynamicMeshes, poses: &[RemotePilotPose]) {
    out.formation
        .pilots
        .retain(|id, _| poses.iter().any(|p| p.id == *id));
    let dt = out.delta;
    for p in poses {
        let gait = out
            .formation
            .pilots
            .entry(p.id)
            .or_insert_with(|| Gait::new(p.position, p.id.0 as u32));
        gait.advance(p.position, dt);
        let yaw = gait.face(p.yaw, dt);
        let pose = *gait;
        append_fighter(out, p.position, yaw, p.faction, pose, true);
    }
}

// Poses in centimetres, forward -Z. Mount the weapon first, then solve each
// elbow to the corresponding grip. Bent arms and legs rotate around their
// actual joints instead of scaling their lengths to follow the animation.
struct Rig<'a> {
    out: &'a mut DynamicMeshes,
    origin: Vec3,
    facing: Quat,
}

impl Rig<'_> {
    fn place(&mut self, mesh: &super::viewmodel::Part, at: Vec3, rotation: Quat) {
        mesh.place_on_buffers(
            &mut self.out.outlined_verts,
            &mut self.out.outlined_indices,
            self.origin + self.facing * at * 0.01,
            self.facing * rotation,
            0.01,
        );
    }

    fn limb(&mut self, mesh: &super::viewmodel::Part, from: Vec3, to: Vec3) {
        let d = (to - from).normalize_or(Vec3::NEG_Y);
        self.place(mesh, from, Quat::from_rotation_arc(Vec3::NEG_Y, d));
    }
}

fn joint(root: Vec3, end: Vec3, pole: Vec3, upper: f32, lower: f32) -> Vec3 {
    let delta = end - root;
    let axis = delta.normalize_or(Vec3::NEG_Y);
    let distance = delta
        .length()
        .clamp((upper - lower).abs() + 0.001, upper + lower);
    let x = (upper * upper - lower * lower + distance * distance) / (2. * distance);
    let y = (upper * upper - x * x).max(0.).sqrt();
    root + axis * x + (pole - axis * pole.dot(axis)).normalize_or(Vec3::NEG_Z) * y
}

// One complete run cycle covers 2.86 metres. Hold the sole against the
// ground during support, then lift heel, bring knee through and lead with
// the heel again for the next landing.
const STRIDE: f32 = 2.86;
fn gait_shape(run: f32) -> (f32, f32) {
    let effort = run * run * (3. - 2. * run);
    (0.91 + (STRIDE - 0.91) * run, 0.55 - 0.255 * effort)
}

fn step(phase: f32, run: f32, sign: f32, forward: Vec3) -> (Vec3, Quat) {
    let (length, stance) = gait_shape(run);
    let contact = (phase / stance).min(1.);
    let recovery = ((phase - stance) / (1. - stance)).max(0.);
    let arc = (recovery * std::f32::consts::PI).sin();
    let sweep = recovery * recovery * (3. - 2. * recovery);
    let distance =
        (0.5 - contact + sweep) * length * 100. * stance - arc * (1. - recovery) * 28. * run;
    let flex = arc * (1.38 - recovery);
    let pitch = run * (0.106 * (1. - contact) - flex * 0.87 + sweep * 0.106);
    let lift = run * (flex * 32. + sweep * arc * 2.);
    let mut ankle = Vec3::new(sign * 10.8, 9.97 + lift, sign * 8.7 * (1. - run))
        + forward * (run * 20.).min(1.) * distance;
    // Keep the inside boot clear of the opposite shin during a sidestep.
    ankle.x = sign * (sign * ankle.x).clamp(6., 34.);
    ankle.z += sign * forward.x.abs() * run * 10.;
    // Positive yaw turns -Z toward -X. Feet angle slightly out at rest.
    (
        ankle,
        Quat::from_rotation_y(-sign * (0.18 - run * 0.13)) * Quat::from_rotation_x(pitch),
    )
}

fn append_fighter(
    out: &mut DynamicMeshes,
    position: Vec3,
    yaw: f32,
    faction: Faction,
    gait: Gait,
    pilot: bool,
) -> Vec3 {
    let d2 = out.eye.distance_squared(position);
    let level = if d2 < 11. * 11. {
        0
    } else if d2 < 28. * 28. {
        1
    } else {
        2
    };
    let militia = faction == Faction::ContinentalMilitia;
    let model = model::get(level, militia, pilot, gait.seed);
    let mut rig = Rig {
        out,
        origin: position,
        facing: Quat::from_rotation_y(yaw),
    };
    let run = (gait.speed / 4.8).clamp(0., 1.);
    let (swing, reach) = gait.phase.sin_cos();
    let impact = (2. * gait.phase - 1.85).cos();
    let breath = gait.breath.sin();
    let hips = Vec3::new(run * swing * 1.95, 92.5 - run * (9.5 + 3.45 * impact), 0.);
    let belt = Quat::from_rotation_y(0.12 * reach * run);

    // Spine and shoulders counter the pelvis. The head stabilizes against
    // the footfall, while the coat and rifle lag by a fraction of a cycle.
    let t = gait.shot_age * 26.;
    let kick = t * (1. - t).exp();
    let ready = gait.ready();
    let aim_local = rig.facing.inverse() * gait.shot_direction;
    let bearing = (-aim_local.x).atan2(-aim_local.z).clamp(-0.80, 0.80) * ready;
    let elevation = aim_local.y.clamp(-0.57, 0.71).asin() * ready;
    let turn = -0.235 - ready * 0.105 - reach * 0.114 * run + bearing * 0.79 - kick * 0.054;
    let lean = -0.026 - 0.208 * run + breath * 0.012 + 0.048 * kick + 0.12 * gait.hit;
    let roll = -0.04 * run * swing;
    let torso =
        Quat::from_rotation_y(turn) * Quat::from_rotation_x(lean) * Quat::from_rotation_z(roll);
    let stock = hips
        + torso
            * Vec3::new(
                11.4 - 1.95 * ready,
                45.6 + 2.85 * ready + 0.38 * breath - 0.65 * run * impact + 0.94 * kick,
                -8.4 + 3.12 * kick,
            );
    let carry = -0.19 - 0.145 * run + 0.045 * run * (gait.phase * 2. - 0.9).cos() + 0.009 * breath;
    let aim =
        Quat::from_rotation_y((0.141 + turn * 0.22 - run * swing * 0.043) * (1. - ready) + bearing)
            * Quat::from_rotation_x(
                carry * (1. - ready) + elevation + 0.095 * kick - 0.12 * gait.hit,
            )
            * Quat::from_rotation_z(roll - 0.08);
    rig.place(&model.musket, stock, aim);
    let muzzle = position + rig.facing * (stock + aim * Vec3::NEG_Z * 102.3) * 0.01;
    let nod = 0.018 * breath - 0.04 * run * impact;
    let scan = 0.063 * (gait.breath * 0.68).sin() * (1. - run);
    let head = Quat::from_rotation_y((scan + turn * 0.19) * (1. - ready) + 0.92 * bearing)
        * Quat::from_rotation_x(0.008 + nod + elevation * 0.75 - 0.052 * gait.hit)
        * Quat::from_rotation_z(-0.12 * ready);
    if level == 0
        && field::append(
            &mut rig, !militia, hips, belt, torso, head, stock, aim, gait.feet,
        )
    {
        return muzzle;
    }

    for (i, sign) in [1., -1.].into_iter().enumerate() {
        let (ankle, foot) = gait.feet[i];
        let hip = hips + belt * Vec3::new(sign * 9.7, 0., 0.);
        let knee = joint(hip, ankle, Vec3::new(sign * 0.115, 0., -1.), 44., 42.);
        rig.limb(&model.thigh, hip, knee);
        rig.limb(&model.calf, knee, ankle);
        rig.place(&model.boot, ankle, foot);
    }

    rig.place(&model.torso, hips, torso);
    rig.place(&model.head, hips + torso * Vec3::new(0., 55.4, -3.4), head);
    if militia {
        for (i, sign) in [-1., 1.].into_iter().enumerate() {
            let wind = run * (0.36 + 0.24 * sign * (gait.phase - 0.61).cos()) + 0.018 * breath;
            rig.place(
                &model.tails[i],
                hips,
                belt * Quat::from_rotation_x(-0.081 - wind)
                    * Quat::from_rotation_z(sign * wind * 0.19),
            );
        }
    }

    for sign in [-1., 1.] {
        let shoulder = hips + torso * Vec3::new(19.3 * sign, 46.1, 0.);
        let grip = if sign > 0. {
            Vec3::new(3.9, -7., -20.)
        } else {
            Vec3::new(-4.9, -6.8, -47.4)
        };
        let wrist = stock + aim * grip;
        let elbow = joint(shoulder, wrist, Vec3::new(sign * 0.68, -1., 0.17), 31., 26.);
        rig.limb(&model.upper, shoulder, elbow);
        rig.limb(&model.sleeve, elbow, wrist);
    }
    muzzle
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uniform_detail_drops_with_range_and_all_joint_transforms_are_finite() {
        let mut out = DynamicMeshes::default();
        let mut gait = Gait::new(Vec3::ZERO, 2);
        gait.velocity = Vec3::NEG_Z * 5.4;
        gait.speed = 5.4;
        for side in [Faction::ContinentalMilitia, Faction::OrbitalCrown] {
            let mut previous = usize::MAX;
            for distance in [1., 18., 48.] {
                out.clear();
                out.eye = Vec3::Z * distance;
                append_fighter(&mut out, Vec3::ZERO, 0., side, gait, false);
                assert!(!out.outlined_verts.is_empty());
                assert!(out.outlined_verts.len() < previous);
                previous = out.outlined_verts.len();
                assert!(
                    out.outlined_indices
                        .iter()
                        .all(|&i| (i as usize) < previous)
                );
                for v in &out.outlined_verts {
                    assert!(Vec3::from_array(v.position).is_finite());
                    assert!((Vec3::from_array(v.normal).length_squared() - 1.).abs() < 1e-4);
                }
            }
        }
    }

    #[test]
    fn stop_lands_swinging_boot_before_moving_the_other() {
        let from = [
            step(0.08, 1., 1., Vec3::NEG_Z),
            step(0.58, 1., -1., Vec3::NEG_Z),
        ];
        let early = Stop { from, time: 0.095 }.settle();
        assert_eq!(early[0].0, from[0].0);
        assert!(early[1].0.y < from[1].0.y);
        let rest = Stop { from, time: 0.28 }.settle();
        for (i, sign) in [1., -1.].into_iter().enumerate() {
            assert!(rest[i].0.distance(step(0., 0., sign, Vec3::NEG_Z).0) < 1e-4);
        }
    }

    #[test]
    fn acceleration_and_a_turn_do_not_slide_the_support_foot() {
        let mut gait = Gait::new(Vec3::ZERO, 0);
        gait.speed = 2.;
        gait.velocity = Vec3::NEG_Z * 2.;
        gait.face(0., 1. / 60.);
        let start = gait.feet[0].0;
        for i in 1..=4 {
            let dt = 1. / 60.;
            let yaw = 0.022 * i as f32;
            gait.advance(gait.last + Vec3::NEG_Z * dt * 4., dt);
            gait.face(yaw, dt);
            let contact = gait.last * 100. + Quat::from_rotation_y(yaw) * gait.feet[0].0;
            assert!(start.distance(contact) < 0.001, "{contact:?} != {start:?}");
        }
        gait.advance(Vec3::X * 32., 1. / 60.);
        assert!(gait.contacts.iter().all(|f| f.anchor.is_none()));
    }

    #[test]
    fn braced_pose_tracks_targets_behind_the_direction_of_travel() {
        let mut gait = Gait::new(Vec3::ZERO, 0);
        gait.shot_age = 0.85;
        gait.shot_direction = Vec3::Z;
        let yaw = gait.face(0., 1. / 60.);
        let local = Quat::from_rotation_y(-yaw) * gait.shot_direction;
        assert!(gait.ready() > 0.99);
        assert!((-local.x).atan2(-local.z).abs() < 0.66);
        gait.shot_age = 1.4;
        assert_eq!(gait.face(0., 1. / 60.), 0.);
    }

    #[test]
    fn support_foot_stays_planted_during_a_full_speed_step() {
        let (start, _) = step(0., 1., 1., Vec3::NEG_Z);
        let (middle, _) = step(0.16, 1., 1., Vec3::NEG_Z);
        let travel = Vec3::NEG_Z * STRIDE * 0.16 * 100.;
        assert!(start.distance(middle + travel) < 0.001);
    }

    #[test]
    fn walking_and_jogging_match_ground_speed_and_preserve_boot_clearance() {
        for run in [0.22, 0.43, 0.73, 1.] {
            let (length, stance) = gait_shape(run);
            let (a, _) = step(0., run, 1., Vec3::NEG_Z);
            let (b, _) = step(stance, run, 1., Vec3::NEG_Z);
            assert!(a.distance(b + Vec3::NEG_Z * length * stance * 100.) < 0.001);
            for i in 0..48 {
                let phase = i as f32 / 48.;
                let (a, _) = step(phase, run, 1., Vec3::X);
                let (b, _) = step((phase + 0.5).fract(), run, -1., Vec3::X);
                assert!(a.x - b.x >= 12.);
            }
        }
    }

    #[test]
    fn recoil_follows_a_real_shot_and_ignores_a_neighboring_rifle() {
        let mut gait = Gait::new(Vec3::ZERO, 5);
        let bot = InfantryBotSnapshot {
            id: 5,
            faction: Faction::ContinentalMilitia,
            position: Vec3::ZERO,
            yaw: 0.,
            health: 55.,
            max_health: 55.,
            alive: true,
            objective: orbital_rebellion_engine::CapturePointId::B,
            respawn_timer: 0.,
        };
        let mut shot = TracerSnapshot {
            start: Vec3::new(1.8, 1.25, 0.),
            end: Vec3::NEG_Z * 13.,
            age: 0.02,
            lifetime: 0.11,
            hit_target: false,
            weapon: WeaponKind::M76MinutemanRifle,
        };
        assert_eq!(gait.react(&bot, &[shot]), None);
        assert!(gait.shot_age > 0.5);
        shot.start.x = 0.;
        assert_eq!(gait.react(&bot, &[shot]), Some(0));
        assert_eq!(gait.shot_age, shot.age);
        let mut out = DynamicMeshes::default();
        append_infantry_bots(&mut out, &[bot], &[shot]);
        let barrel = out.infantry_muzzles[0].expect("matched Infantry muzzle");
        assert!(barrel.z < -1.0 && barrel.distance(shot.start) > 1.0);
        out.clear();
        assert!(out.infantry_muzzles.is_empty());
    }

    #[test]
    fn sample_cadence_and_a_hitch_do_not_reset_a_running_soldier() {
        let mut gait = Gait::new(Vec3::ZERO, 0);
        for i in 1..=240 {
            let sample = i / 4;
            gait.advance(Vec3::NEG_Z * (sample as f32 * 0.08), 1. / 240.);
            gait.face(0., 1. / 240.);
            if i > 120 {
                assert!((gait.speed - 4.8).abs() < 0.02);
            }
        }
        gait.advance(gait.last + Vec3::NEG_Z * 2.16, 0.45);
        assert!((gait.velocity.length() - 4.8).abs() < 0.02);
    }

    #[test]
    fn sprint_settles_at_rest_and_warps_do_not_walk() {
        let mut gait = Gait::new(Vec3::ZERO, 0);
        for i in 1..=60 {
            gait.advance(Vec3::NEG_Z * (i as f32 * 0.09), 1. / 60.);
        }
        assert!(gait.speed > 5.);
        for _ in 0..60 {
            gait.advance(gait.last, 1. / 60.);
        }
        assert!(gait.speed < 0.001);
        let phase = gait.phase;
        gait.advance(Vec3::X * 50., 1. / 60.);
        assert_eq!(gait.phase, phase);
        assert_eq!(gait.speed, 0.);
    }
}
