//! Shared visual rig for Infantry, foundry crew and remote Pilots. Only transforms and stride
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
    crew: [Option<Gait>; 3],
}

#[derive(Clone, Copy, PartialEq)]
enum Role {
    Infantry,
    Pilot,
    Crew,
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

// Weapon kinds also occur on Frames and Pilots. Only a tracer matched to
// the firing soldier's socket can identify the faction of a near miss.
struct RifleShot<'a> {
    shooter: u32,
    faction: Faction,
    index: usize,
    tracer: &'a TracerSnapshot,
}

#[derive(Clone, Copy, Default)]
struct Reaction {
    health: Option<f32>,
    hit: f32,
    impulse: Vec3,
    brace_time: f32,
    duck: f32,
    away: Vec3,
}

impl Reaction {
    fn advance(&mut self, dt: f32) {
        self.hit *= (-dt * 10.).exp();
        // Split a frame across the end of the volley. Knees bend quickly,
        // then straighten more gradually once the firing lane is clear.
        let brace = dt.min(self.brace_time);
        self.brace_time -= brace;
        self.duck += (1. - self.duck) * (1. - (-brace * 18.).exp());
        self.duck *= (-(dt - brace) * 6.).exp();
    }

    fn react(&mut self, bot: &InfantryBotSnapshot, velocity: Vec3, shots: &[RifleShot<'_>]) {
        let hit = self
            .health
            .replace(bot.health)
            .is_some_and(|old| bot.health < old);
        let mut nearest = None;
        let mut distance_sq = 1.35 * 1.35;
        for shot in shots.iter().filter(|s| s.faction != bot.faction) {
            let ray = shot.tracer;
            let path = ray.end - ray.start;
            let chest = bot.position + Vec3::Y * 1.15 - velocity * ray.age;
            let t = (chest - ray.start).dot(path) / path.length_squared().max(0.0001);
            // Never extend a tracer through cover or behind its shooter.
            if !(0.0..=1.0).contains(&t) {
                continue;
            }
            let offset = chest - (ray.start + path * t);
            let d2 = offset.length_squared();
            if d2 < distance_sq {
                distance_sq = d2;
                nearest = Some((ray, offset));
            }
        }
        if hit {
            self.hit = 1.;
            // Health is authoritative. A hit without a matching trajectory
            // still tucks the chin, without guessing which shoulder to jerk.
            self.impulse = nearest
                .filter(|_| distance_sq < 0.3 * 0.3)
                .map_or(Vec3::ZERO, |(ray, _)| {
                    (ray.end - ray.start).with_y(0.).normalize_or_zero()
                });
        }
        if hit || nearest.is_some() {
            // Keep the initial lean through a burst, even with fire from
            // both sides. Subtract tracer age so repeated samples don't
            // prolong the duck at high refresh rates.
            if self.duck < 0.1 && self.brace_time == 0. {
                self.away = nearest.map_or(Vec3::ZERO, |(_, offset)| {
                    offset.with_y(0.).clamp_length_max(1.)
                });
            }
            let duration = 0.33 + 0.035 * (bot.id % 5) as f32;
            let age = nearest.map_or(0., |(ray, _)| ray.age);
            self.brace_time = self.brace_time.max(duration - age);
        }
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
    reaction: Reaction,
    shot_age: f32,
    shot_direction: Vec3,
    shoulder: f32,
    pelvis_yaw: Option<f32>,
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
            reaction: Reaction::default(),
            shot_age: 2.,
            shot_direction: Vec3::NEG_Z,
            shoulder: 0.,
            pelvis_yaw: None,
        }
    }
    fn advance(&mut self, position: Vec3, dt: f32) {
        let movement = (position - self.last).with_y(0.);
        let delta = movement.length();
        self.last = position;
        self.reaction.advance(dt);
        self.shot_age += dt;
        self.breath = (self.breath + dt * (1.93 + 0.23 * (self.seed % 3) as f32)) % TAU;
        self.sample_time += dt;
        if delta > (dt * 8. + 0.1).clamp(2., 6.) {
            self.sample_time = 0.;
            self.contacts = [Foot::default(); 2];
            self.stop = None;
            self.reaction = Reaction::default();
            self.shot_age = 2.;
            self.shoulder = 0.;
            self.pelvis_yaw = None;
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
            .max(super::viewmodel::smooth(self.shoulder))
    }

    fn shoulder_rifle(&mut self, bot: &InfantryBotSnapshot, dt: f32) {
        // A predicted sightline never starts recoil or produces a tracer.
        // Give a real round priority throughout the visible muzzle flash.
        let sight = bot
            .rifle_sight
            .and_then(|end| (end - bot.position - Vec3::Y * 1.25).try_normalize());
        if let Some(dir) = sight
            && self.shot_age > 0.76
        {
            let blend = if self.ready() < 0.01 {
                1.
            } else {
                1. - (-dt * 18.).exp()
            };
            self.shot_direction = self.shot_direction.lerp(dir, blend).normalize_or(dir);
            self.shoulder = (self.shoulder + dt * 7.5).min(1.);
        } else {
            self.shoulder = (self.shoulder - dt * 3.5).max(0.);
        }
        self.pelvis_yaw.get_or_insert(bot.yaw);
    }

    fn face(&mut self, yaw: f32, dt: f32) -> f32 {
        // The simulation points directly at a victim on the firing tick.
        // Keep the hips following the stride through that one-tick change.
        let yaw = if self.pelvis_yaw.is_some()
            && self.shot_age < 0.12
            && self.velocity.length_squared() > 1.
        {
            (-self.velocity.x).atan2(-self.velocity.z)
        } else {
            yaw
        };
        let aim = Quat::from_rotation_y(-yaw) * self.shot_direction;
        let bearing = (-aim.x).atan2(-aim.z);
        // Pivot the pelvis for large target changes. Leave the remaining
        // angle to the shoulders, with the rifle aligned to the tracer.
        let mut yaw = yaw + (bearing - bearing.clamp(-0.65, 0.65)) * self.ready();
        if let Some(previous) = self.pelvis_yaw {
            let delta = yaw - previous;
            let limit = 480_f32.to_radians() * dt;
            yaw = previous + delta.sin().atan2(delta.cos()).clamp(-limit, limit);
            if self.shot_age <= 0.12 {
                // A surprise at close quarters can still require a pivot
                // to keep the barrel on the actual shot.
                let aim = Quat::from_rotation_y(-yaw) * self.shot_direction;
                let turn = (-aim.x).atan2(-aim.z);
                yaw += turn - turn.clamp(-0.74, 0.74);
            }
            self.pelvis_yaw = Some(yaw);
        }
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

    fn fired(&mut self, bot: &InfantryBotSnapshot, tracers: &[TracerSnapshot]) -> Option<usize> {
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
    let mut shots = Vec::new();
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
        if let Some(index) = gait.fired(bot, tracers) {
            shots.push(RifleShot {
                shooter: bot.id,
                faction: bot.faction,
                index,
                tracer: &tracers[index],
            });
        }
    }
    // Resolve the volley together so the firing soldier may follow the
    // receiving soldier in the snapshot.
    for bot in bots.iter().filter(|bot| bot.alive) {
        let gait = out.formation.infantry.get_mut(&bot.id).unwrap();
        gait.reaction.react(bot, gait.velocity, &shots);
        gait.shoulder_rifle(bot, dt);
        let yaw = gait.face(bot.yaw, dt);
        let pose = *gait;
        let muzzle = append_fighter(out, bot.position, yaw, bot.faction, pose, Role::Infantry);
        if let Some(shot) = shots.iter().find(|s| s.shooter == bot.id) {
            out.infantry_muzzles[shot.index] = muzzle;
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
        append_fighter(out, p.position, yaw, p.faction, pose, Role::Pilot);
    }
}

pub(crate) fn append_crew(out: &mut DynamicMeshes, runners: [Option<(Vec3, f32)>; 3]) {
    for (i, runner) in runners.into_iter().enumerate() {
        let slot = &mut out.formation.crew[i];
        let Some((position, yaw)) = runner else {
            *slot = None;
            continue;
        };
        let gait = slot.get_or_insert_with(|| Gait::new(position, i as u32));
        gait.advance(position, out.delta);
        let yaw = gait.face(yaw, out.delta);
        let pose = *gait;
        append_fighter(
            out,
            position,
            yaw,
            Faction::ContinentalMilitia,
            pose,
            Role::Crew,
        );
    }
}

use crate::renderer::rigid::Pose;

// Poses in centimetres, forward -Z. Mount the weapon first, then solve each
// elbow to the corresponding grip. Bent arms and legs rotate around their
// actual joints instead of scaling their lengths to follow the animation.
struct Rig<'a> {
    out: &'a mut DynamicMeshes,
    pose: Option<Pose>,
    origin: Vec3,
    facing: Quat,
}

impl Rig<'_> {
    fn place(&mut self, mesh: &'static super::viewmodel::Part, at: Vec3, rotation: Quat) {
        let origin = self.origin + self.facing * at * 0.01;
        let rotation = self.facing * rotation;
        if let Some(pose) = &mut self.pose {
            pose.place(mesh, origin, rotation);
            return;
        }
        mesh.place_on_buffers(
            &mut self.out.outlined_verts,
            &mut self.out.outlined_indices,
            origin,
            rotation,
            0.01,
        );
    }

    fn limb(&mut self, mesh: &'static super::viewmodel::Part, from: Vec3, to: Vec3) {
        let d = (to - from).normalize_or(Vec3::NEG_Y);
        self.place(mesh, from, Quat::from_rotation_arc(Vec3::NEG_Y, d));
    }

    fn running_arm(
        &mut self,
        model: &'static model::Soldier,
        shoulder: Vec3,
        sign: f32,
        reach: f32,
        run: f32,
    ) {
        use super::viewmodel::{BUFF, Part};
        use std::sync::OnceLock;

        // The armed model's hands are attached to the rifle. Crew wear
        // closed work gloves and a bright cuff around each upper sleeve.
        static KIT: OnceLock<(Part, Part)> = OnceLock::new();
        let (band, glove) = KIT.get_or_init(|| {
            let mut band = Part::default();
            band.taper(Vec3::NEG_Y * 13., Vec3::NEG_Y * 22., 8.5, 7.1, BUFF);
            let mut glove = Part::default();
            glove.taper(Vec3::Y * 1.5, Vec3::NEG_Y * 5., 4.2, 5.1, LEATHER);
            glove.taper(Vec3::NEG_Y * 5., Vec3::NEG_Y * 10., 5.1, 3.6, LEATHER);
            glove.rod(
                Vec3::new(0., -2., -3.),
                Vec3::new(0., -7., -4.),
                1.9,
                LEATHER,
            );
            (band.finish(true), glove.finish(true))
        });
        // As the boot on this side comes forward, drive the elbow back.
        // Bend the forearm into a running pose as the stride lengthens.
        let angle = -0.12 - run * (0.22 + 0.73 * sign * reach);
        let upper = Quat::from_rotation_x(angle) * Quat::from_rotation_z(sign * 0.18);
        let lower =
            Quat::from_rotation_x(angle + 0.31 + 1.08 * run) * Quat::from_rotation_z(-sign * 0.19);
        let elbow = shoulder + upper * Vec3::NEG_Y * 31.;
        let wrist = elbow + lower * Vec3::NEG_Y * 26.;
        self.place(&model.upper, shoulder, upper);
        self.place(band, shoulder, upper);
        self.place(&model.sleeve, elbow, lower);
        self.place(glove, wrist, lower);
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
    role: Role,
) -> Option<Vec3> {
    let d2 = out.eye.distance_squared(position);
    let level = if d2 < 11. * 11. {
        0
    } else if d2 < 28. * 28. {
        1
    } else {
        2
    };
    let militia = faction == Faction::ContinentalMilitia;
    let skin = if level == 0 && role != Role::Crew {
        field::get(!militia)
    } else {
        None
    };
    let segmented = || model::get(level, militia, role == Role::Pilot, gait.seed);
    let use_pose = level != 0 || (skin.is_some() && !out.cpu_field);
    let mut rig = Rig {
        pose: (use_pose && role != Role::Crew && out.soldiers.is_some()).then(|| Pose::new(0.01)),
        out,
        origin: position,
        facing: Quat::from_rotation_y(yaw),
    };
    let run = (gait.speed / 4.8).clamp(0., 1.);
    let (swing, reach) = gait.phase.sin_cos();
    let impact = (2. * gait.phase - 1.85).cos();
    let breath = gait.breath.sin();
    // Both rigs solve the knees from these hips down to unchanged ankles.
    // Runners have less spare knee flexion than standing riflemen.
    let reaction = gait.reaction;
    let duck = reaction.duck * (1. - 0.56 * run);
    let side = (rig.facing.inverse() * reaction.away).x * duck;
    let impulse = rig.facing.inverse() * reaction.impulse * reaction.hit;
    let hips = Vec3::new(
        run * swing * 1.95 + side * 4.,
        92.5 - run * (9.5 + 3.45 * impact) - duck * 21.,
        duck * 6.,
    );
    let belt = Quat::from_rotation_y(0.12 * reach * run);

    // Spine and shoulders counter the pelvis. The head stabilizes against
    // the footfall, while the coat and rifle lag by a fraction of a cycle.
    let t = gait.shot_age * 26.;
    let kick = t * (1. - t).exp();
    let ready = gait.ready();
    let aim_local = rig.facing.inverse() * gait.shot_direction;
    let bearing = (-aim_local.x).atan2(-aim_local.z).clamp(-0.80, 0.80) * ready;
    let elevation = aim_local.y.clamp(-0.57, 0.71).asin() * ready;
    let turn = if role == Role::Crew {
        -reach * 0.16 * run
    } else {
        -0.235 - ready * 0.105 - reach * 0.114 * run + bearing * 0.79 - kick * 0.054
    };
    let lean =
        -0.026 - 0.208 * run + breath * 0.012 + 0.048 * kick - 0.19 * duck + 0.22 * impulse.z;
    let flinch = -0.18 * side - 0.23 * impulse.x;
    let roll = -0.04 * run * swing + flinch;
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
                (carry - 0.12 * reaction.hit) * (1. - ready) + elevation + 0.095 * kick,
            )
            * Quat::from_rotation_z(roll - 0.08);
    let muzzle = (role != Role::Crew).then(|| {
        let rifle = if skin.is_some() {
            model::field_rifle(militia)
        } else {
            &segmented().musket
        };
        rig.place(rifle, stock, aim);
        position + rig.facing * (stock + aim * Vec3::NEG_Z * 102.3) * 0.01
    });
    let nod = 0.018 * breath - 0.04 * run * impact;
    let scan = 0.063 * (gait.breath * 0.68).sin() * (1. - run);
    let head = Quat::from_rotation_y((scan + turn * 0.19) * (1. - ready) + 0.92 * bearing)
        * Quat::from_rotation_x(0.008 + nod + elevation * 0.75 - 0.15 * reaction.hit - 0.08 * duck)
        * Quat::from_rotation_z(-0.12 * ready + 0.45 * flinch);
    if let Some(skin) = skin {
        field::append(
            &mut rig, skin, !militia, hips, belt, torso, head, stock, aim, gait.feet,
        );
        return muzzle;
    }
    let model = segmented();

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
        if role == Role::Crew {
            rig.running_arm(model, shoulder, sign, reach, run);
            continue;
        }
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
    if let (Some(pose), Some(soldiers)) = (rig.pose, &mut rig.out.soldiers) {
        soldiers.push(pose);
    }
    muzzle
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reusable_uniforms_match_every_cpu_vertex_and_the_rifle_socket() {
        let mut cpu = DynamicMeshes::default();
        let mut gpu = DynamicMeshes {
            soldiers: Some(Vec::new()),
            ..Default::default()
        };
        for side in [Faction::ContinentalMilitia, Faction::OrbitalCrown] {
            for role in [Role::Infantry, Role::Pilot] {
                for distance in [11., 27.9, 28., 60.] {
                    let at = Vec3::Z * distance;
                    let mut gait = Gait::new(at, 3);
                    gait.speed = 6.;
                    gait.phase = 2.;
                    gait.shot_age = 0.07;
                    gait.shot_direction = Vec3::new(-0.4, 0.3, -0.7).normalize();
                    cpu.clear();
                    gpu.clear();
                    assert_eq!(
                        append_fighter(&mut cpu, at, 0.9, side, gait, role),
                        append_fighter(&mut gpu, at, 0.9, side, gait, role)
                    );
                    assert!(gpu.outlined_verts.is_empty() && gpu.outlined_indices.is_empty());
                    let [pose] = gpu.soldiers.as_deref().unwrap() else {
                        panic!("one pose per soldier")
                    };
                    let (rest, indices) = pose.posed_mesh();
                    assert_eq!(indices, cpu.outlined_indices);
                    assert_eq!(rest.len(), cpu.outlined_verts.len());
                    assert!(!rest.is_empty() && !indices.is_empty());
                    assert!(indices.iter().all(|i| (*i as usize) < rest.len()));
                    for (v, expected) in rest.iter().zip(&cpu.outlined_verts) {
                        let position = Vec3::from(v.position);
                        let normal = Vec3::from(v.normal);
                        assert!(position.distance(expected.position.into()) < 0.00001);
                        assert!(normal.distance(expected.normal.into()) < 0.00001);
                        assert_eq!(
                            (v.color, v.material_id, v.uv),
                            (expected.color, expected.material_id, expected.uv)
                        );
                    }
                }
            }
        }
        gpu.clear();
        let at = Vec3::Z * 10.9;
        append_fighter(
            &mut gpu,
            at,
            0.,
            Faction::ContinentalMilitia,
            Gait::new(at, 3),
            Role::Infantry,
        );
        assert!(gpu.soldiers.unwrap().is_empty() && !gpu.outlined_verts.is_empty());
    }

    #[test]
    fn crew_run_independently_without_rifles_and_retire_their_own_stride() {
        let mut out = DynamicMeshes {
            delta: 1. / 60.,
            ..Default::default()
        };
        let runner = |z| Some((Vec3::new(0., 0., z), 0.));
        append_crew(&mut out, [runner(0.), None, None]);
        assert!(
            out.outlined_verts
                .iter()
                .any(|v| v.color == super::super::viewmodel::BUFF)
        );
        assert!(out.outlined_verts.iter().all(|v| v.position[2].abs() < 0.8));
        for tick in 1..=12 {
            out.clear();
            append_crew(&mut out, [runner(-0.08 * tick as f32), None, runner(2.)]);
        }
        let [Some(first), None, Some(last)] = out.formation.crew else {
            panic!("Expected two separate crew strides");
        };
        assert!(first.speed > 4. && last.speed == 0.);
        assert!(out.formation.infantry.is_empty() && out.formation.pilots.is_empty());
        assert!(out.infantry_muzzles.is_empty() && out.tracer_indices.is_empty());
        assert!(
            out.outlined_verts
                .iter()
                .all(|v| Vec3::from_array(v.position).is_finite())
        );
        out.clear();
        append_crew(&mut out, [None; 3]);
        assert!(out.outlined_verts.is_empty() && out.formation.crew.iter().all(Option::is_none));
    }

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
                append_fighter(&mut out, Vec3::ZERO, 0., side, gait, Role::Infantry);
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

    fn soldier(id: u32, faction: Faction, position: Vec3) -> InfantryBotSnapshot {
        InfantryBotSnapshot {
            id,
            rifle_sight: None,
            faction,
            position,
            yaw: 0.,
            health: 55.,
            max_health: 55.,
            alive: true,
            objective: orbital_rebellion_engine::CapturePointId::B,
            respawn_timer: 0.,
        }
    }

    fn rifle(start: Vec3, end: Vec3, weapon: WeaponKind) -> TracerSnapshot {
        TracerSnapshot {
            start: start + Vec3::Y * 1.25,
            end: end + Vec3::Y * 1.15,
            age: 0.,
            lifetime: 0.14,
            hit_target: false,
            weapon,
        }
    }

    #[test]
    fn running_rifle_tracks_a_crossing_target_before_the_shot_without_a_second_pivot() {
        for hz in [30, 60, 120] {
            let dt = 1. / hz as f32;
            let mut out = DynamicMeshes {
                delta: dt,
                ..Default::default()
            };
            let mut bot = soldier(27, Faction::ContinentalMilitia, Vec3::ZERO);
            let bearing = 71_f32.to_radians();
            let dir = Quat::from_rotation_y(bearing) * Vec3::NEG_Z;
            let mut previous = 0.;
            let mut muzzle = None;
            for frame in 0..=hz / 2 + 1 {
                let fire = frame == hz / 2;
                bot.position.z -= 7.34 * dt;
                bot.yaw = if fire { bearing } else { 0. };
                bot.rifle_sight = (frame >= hz / 5 && frame < hz / 2)
                    .then_some(bot.position + dir * 41. + Vec3::Y * 1.15);
                let mut shot = rifle(
                    bot.position,
                    bot.position + dir * 41.,
                    WeaponKind::M76MinutemanRifle,
                );
                shot.age = 1. / 60.;
                out.clear();
                let shots = if fire {
                    std::slice::from_ref(&shot)
                } else {
                    &[]
                };
                append_infantry_bots(&mut out, std::slice::from_ref(&bot), shots);
                let pose = &out.formation.infantry[&bot.id];
                let yaw = pose.pelvis_yaw.unwrap();
                assert!(
                    (yaw - previous).abs() <= 480_f32.to_radians() * dt + 0.001,
                    "{hz} Hz frame {frame}"
                );
                if frame == hz / 2 - 1 {
                    assert!(pose.ready() > 0.99 && pose.shot_age > 1.32);
                    assert!(out.infantry_muzzles.is_empty());
                    assert!((yaw + 0.65 - bearing).abs() < 0.01);
                }
                if fire {
                    assert!(pose.shot_direction.dot(dir) > 0.999);
                    muzzle = out.infantry_muzzles[0];
                }
                previous = yaw;
            }
            assert!(muzzle.unwrap().is_finite());
        }
    }

    #[test]
    fn ridge_patrol_tracks_crossing_targets_before_the_first_round() {
        // Changing the order timing changes which riflemen meet a
        // crossing target. Cover the immediate patrol and both late files.
        let immediate = ridge_turns(0);
        let delayed = [60, 120].map(ridge_turns);
        assert!(
            immediate >= 2 && delayed.iter().all(|&turns| turns > 0),
            "Crossing shots at 0, 1 and 2 seconds: {immediate}, {delayed:?}"
        );
    }

    fn ridge_turns(delay: usize) -> usize {
        use crate::showcase::{Shot, valley_skirmish_after};
        use orbital_rebellion_engine::{CapturePointId, FIXED_DT};

        let mut sim = valley_skirmish_after(Shot::Ridge, delay);
        let mut out = DynamicMeshes {
            delta: FIXED_DT,
            ..Default::default()
        };
        let mut turns = 0;
        for n in 0..540 {
            sim.step(Shot::Ridge.input(n), FIXED_DT);
            let mut patrol = sim.skirmish_snapshot().unwrap().infantry;
            patrol.retain(|b| {
                b.faction == Faction::ContinentalMilitia && b.objective == CapturePointId::C
            });
            let before = out.formation.infantry.clone();
            let tracers = sim.active_tracers();
            out.clear();
            append_infantry_bots(&mut out, &patrol, tracers);
            for bot in patrol.iter().filter(|b| b.alive) {
                let Some(prev) = before.get(&bot.id) else {
                    continue;
                };
                let Some(i) = tracers.iter().position(|t| {
                    t.age == FIXED_DT
                        && t.start.distance_squared(bot.position + Vec3::Y * 1.25) < 0.0001
                }) else {
                    continue;
                };
                // Only new volleys more than 60 degrees off the running line.
                let dir = (tracers[i].end - tracers[i].start).normalize();
                if prev.shot_age <= 1.32
                    || prev.velocity.length() < 4.
                    || prev.velocity.angle_between(dir.with_y(0.)).to_degrees() <= 60.
                {
                    continue;
                }
                let pose = &out.formation.infantry[&bot.id];
                let hip = (pose.pelvis_yaw.unwrap() - prev.pelvis_yaw.unwrap())
                    .abs()
                    .to_degrees();
                let error = prev.shot_direction.angle_between(dir).to_degrees();
                assert!(
                    prev.ready() > 0.99 && error < 13. && hip < 8.1,
                    "Frame {n}, rifleman {}, aim error {error}, hip turn {hip}",
                    bot.id
                );
                assert!(out.infantry_muzzles[i].is_some() && pose.shot_direction.dot(dir) > 0.999);
                turns += 1;
            }
        }
        turns
    }

    #[test]
    fn only_confirmed_hostile_rifles_trigger_a_near_miss() {
        let start = Vec3::new(-0.8, 0., 8.);
        let mut bots = [
            soldier(5, Faction::ContinentalMilitia, Vec3::ZERO),
            soldier(3, Faction::ContinentalMilitia, start),
        ];
        let mut shot = rifle(start, start - Vec3::Z * 16., WeaponKind::M76MinutemanRifle);
        let mut out = DynamicMeshes::default();
        // Friendly, unmatched weapon, blocked by cover, then a real near miss.
        append_infantry_bots(&mut out, &bots, &[shot]);
        assert_eq!(out.formation.infantry[&5].reaction.brace_time, 0.);
        shot.weapon = WeaponKind::CrownCoilCarbine;
        out.clear();
        append_infantry_bots(&mut out, &bots, &[shot]);
        assert_eq!(out.formation.infantry[&5].reaction.brace_time, 0.);
        bots[1].faction = Faction::OrbitalCrown;
        out.clear();
        let stopped = TracerSnapshot {
            end: shot.end + 8.25 * Vec3::Z,
            ..shot
        };
        append_infantry_bots(&mut out, &bots, &[stopped]);
        assert_eq!(out.formation.infantry[&5].reaction.brace_time, 0.);
        out.clear();
        append_infantry_bots(&mut out, &bots, &[shot]);
        let reaction = out.formation.infantry[&5].reaction;
        assert_eq!(reaction.hit, 0.);
        assert!(reaction.brace_time > 0. && reaction.away.x > 0.);
        assert_eq!(out.formation.infantry[&3].reaction.brace_time, 0.);
    }

    #[test]
    fn damage_kicks_away_from_the_shooter_once_and_respawn_resets_the_pose() {
        for sign in [-1., 1.] {
            let start = Vec3::X * sign * 8.;
            let mut bots = [
                soldier(5, Faction::ContinentalMilitia, Vec3::ZERO),
                soldier(3, Faction::OrbitalCrown, start),
            ];
            let mut out = DynamicMeshes {
                delta: 1. / 60.,
                ..Default::default()
            };
            append_infantry_bots(&mut out, &bots, &[]);
            bots[0].health -= 9.;
            let shot = rifle(start, Vec3::ZERO, WeaponKind::CrownCoilCarbine);
            out.clear();
            append_infantry_bots(&mut out, &bots, &[shot]);
            let hit = out.formation.infantry[&5].reaction;
            assert_eq!(hit.hit, 1.);
            assert_eq!(hit.impulse, -Vec3::X * sign);
            out.clear();
            append_infantry_bots(&mut out, &bots, &[shot]);
            assert!(out.formation.infantry[&5].reaction.hit < 1.);
            bots[0].alive = false;
            out.clear();
            append_infantry_bots(&mut out, &bots, &[]);
            assert!(!out.formation.infantry.contains_key(&5));
            bots[0].alive = true;
            out.clear();
            append_infantry_bots(&mut out, &bots, &[]);
            let reset = out.formation.infantry[&5].reaction;
            assert_eq!((reset.hit, reset.duck, reset.brace_time), (0., 0., 0.));
        }
    }

    #[test]
    fn a_burst_bends_the_knees_without_sliding_the_boots_across_refresh_rates() {
        let pose = |hz: usize| {
            let bot = soldier(5, Faction::ContinentalMilitia, Vec3::ZERO);
            let mut gait = Gait::new(bot.position, bot.id);
            let mut ray = rifle(8. * Vec3::Z, -8. * Vec3::Z, WeaponKind::CrownCoilCarbine);
            let dt = 1. / hz as f32;
            let mut sample = None;
            for frame in 0..hz / 2 {
                ray.age = frame as f32 * dt;
                if ray.age < 0.12 {
                    let shot = RifleShot {
                        shooter: 3,
                        faction: Faction::OrbitalCrown,
                        index: 0,
                        tracer: &ray,
                    };
                    gait.reaction.react(&bot, Vec3::ZERO, &[shot]);
                }
                gait.advance(Vec3::ZERO, dt);
                gait.face(0., dt);
                if frame + 1 == hz / 5 {
                    sample = Some(gait);
                }
            }
            (sample.unwrap(), gait)
        };
        let (low, recovery) = pose(30);
        let (high, recovery_fast) = pose(240);
        assert!(low.reaction.duck > 0.95);
        assert!((low.reaction.duck - high.reaction.duck).abs() < 0.001);
        assert!((recovery.reaction.duck - recovery_fast.reaction.duck).abs() < 0.001);
        let mut standing = low;
        standing.reaction = Reaction::default();
        let mesh = |gait| {
            let mut out = DynamicMeshes {
                eye: Vec3::X * 15.,
                ..Default::default()
            };
            append_fighter(
                &mut out,
                Vec3::ZERO,
                0.,
                Faction::ContinentalMilitia,
                gait,
                Role::Infantry,
            );
            let top = out
                .outlined_verts
                .iter()
                .map(|p| p.position[1])
                .fold(0., f32::max);
            let boots: Vec<_> = out
                .outlined_verts
                .iter()
                .filter(|p| p.position[1] < 0.05)
                .map(|p| p.position)
                .collect();
            (top, boots)
        };
        let (upright, boots) = mesh(standing);
        let (ducked, planted) = mesh(low);
        assert!(upright - ducked > 0.18);
        assert!(!boots.is_empty());
        assert_eq!(boots, planted);
    }

    #[test]
    fn recoil_follows_a_real_shot_and_ignores_a_neighboring_rifle() {
        let mut gait = Gait::new(Vec3::ZERO, 5);
        let bot = soldier(5, Faction::ContinentalMilitia, Vec3::ZERO);
        let mut shot = rifle(
            1.8 * Vec3::X,
            Vec3::NEG_Z * 13.,
            WeaponKind::M76MinutemanRifle,
        );
        shot.age = 0.02;
        assert_eq!(gait.fired(&bot, &[shot]), None);
        assert!(gait.shot_age > 0.5);
        shot.start.x = 0.;
        assert_eq!(gait.fired(&bot, &[shot]), Some(0));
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
