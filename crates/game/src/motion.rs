//! Render-only articulation. Drive stride phase from distance and keep a
//! world-space contact for each foot until its toe lifts off the ground.
use glam::{Mat4, Quat, Vec3, vec3};
use orbital_rebellion_engine::{
    ArmSide, BaseRigLineage, ChassisPowerState, FrameCombatSnapshot, FrameModelKind,
    FrameRigDimensions, FrameRole, FrameSnapshot, LimbSocket, MeleePose,
};
mod strike;
mod terrain;
use std::{
    collections::{HashMap, HashSet},
    f32::consts::{PI, TAU},
};
use strike::Strike;
pub(crate) use terrain::fit_soles;

#[derive(Default)]
pub struct Motion {
    tracks: HashMap<u32, Track>,
    fired: HashSet<u32>,
    breach: Option<(u32, f32)>,
    melee: Vec<MeleePose>,
}

#[derive(Default)]
struct Track {
    last: Vec3,
    yaw: Option<f32>,
    phase: f32,
    travel: Vec3,
    weight: f32,
    running: f32,
    airborne: f32,
    dash: f32,
    thrust: Vec3,
    compression: f32,
    rebound: f32,
    in_flight: bool,
    falling_speed: f32,
    elapsed: f32,
    since_shot: f32,
    recoil: f32,
    recoil_speed: f32,
    damage: f32,
    hit: f32,
    turn: f32,
    last_velocity: Vec3,
    lean: Vec3,
    plants: [Option<Vec3>; 2],
    shoe_yaw: [f32; 2],
    previous_feet: [Vec3; 2],
    previous_toe: [f32; 2],
    footing: terrain::Footing,
    settling: Option<Settling>,
    kind: Option<FrameModelKind>,
    charge: Charge,
    canvas: crate::mantle::Canvas,
    melee: Option<MeleePose>,
    vertical_speed: f32,
}

#[derive(Default, Clone, Copy)]
struct Charge {
    hold: f32,
    wind: f32,
    strike: f32,
    follow: f32,
}

impl Charge {
    fn sample(t: f32) -> Self {
        Self {
            hold: ease((t + 0.60) / 0.21) * (1. - ease((t - 0.38) / 0.31)),
            wind: ease((t + 0.58) / 0.37) * (1. - ease((t + 0.21) / 0.19)),
            strike: ease((t + 0.19) / 0.19) * (1. - ease(t / 0.26)),
            follow: ease(t / 0.19) * (1. - ease((t - 0.24) / 0.43)),
        }
    }

    // A dash can cut the predicted time-to-contact by several tenths in a
    // single tick. Lead by one render interval, then ease into that pose.
    fn advance(&mut self, contact: Option<f32>, dt: f32) {
        let target = contact.map_or(Self::default(), |t| Self::sample(t + 0.019));
        let rate = if contact.is_some() { 34. } else { 13. };
        let factor = 1. - (-rate * dt).exp();
        self.hold += (target.hold - self.hold) * factor;
        self.wind += (target.wind - self.wind) * factor;
        self.strike += (target.strike - self.strike) * factor;
        self.follow += (target.follow - self.follow) * factor;
    }
}

struct Settling {
    from: [Vec3; 2],
    yaw: [f32; 2],
    toe: [f32; 2],
    elapsed: f32,
    first: usize,
}

#[derive(Default, Clone, Copy)]
pub struct Stride {
    feet: [Vec3; 2],
    sole_tilt: [Quat; 2],
    footing: f32,
    balance: f32,
    drop: f32,
    toe: [f32; 2],
    shoe_yaw: [f32; 2],
    shoulder_swing: f32,
    stride_load: f32,
    pub(crate) powered: bool,
    swing: f32,
    lateral: f32,
    impact: f32,
    turn: f32,
    travel: Vec3,
    inertia: Vec3,
    airborne: f32,
    dash: f32,
    thrust: Vec3,
    running: f32,
    weight: f32,
    elapsed: f32,
    kick: f32,
    hit: f32,
    charge: Charge,
    shooting: f32,
    attack: Strike,
    pub(crate) lift: f32,
    pub(crate) belt: Option<crate::frame_visuals::belt::Draw>,
    stagger: f32,
    kind: Option<FrameModelKind>,
    torso: Quat,
    shift: Vec3,
    hips: Quat,
    sway: Vec3,
    pub head: Quat,
    pub lead_with_shield: bool,
}

fn ease(t: f32) -> f32 {
    let x = t.clamp(0., 1.);
    x * x * (3. - 2. * x)
}

/// Anchor the foot at the same bind pivot used by the ankle skin, including
/// on rigs with no imported skin. Any discrepancy creates an arc during yaw.
fn leg_pivots(kind: Option<FrameModelKind>, rig: BaseRigLineage) -> crate::chassis::LegPivots {
    kind.and_then(crate::chassis::leg_pivots)
        .unwrap_or_else(|| {
            [-1., 1.].map(|sign| match rig {
                BaseRigLineage::MilitiaGen2 => [
                    vec3(0.56 * sign, 3.86, 0.15),
                    vec3(0.86 * sign, 2.38, -0.21),
                    vec3(1.06 * sign, 0.69, -0.15),
                ],
                BaseRigLineage::CrownGen4 => [
                    vec3(0.43 * sign, 3.50, 0.16),
                    vec3(0.65 * sign, 2.08, -0.18),
                    vec3(0.81 * sign, 0.60, 0.30),
                ],
            })
        })
}

impl Motion {
    pub fn melee(&mut self, pose: Option<MeleePose>) {
        self.melee.extend(pose);
    }

    pub fn mantle(
        &mut self,
        out: &mut crate::combat_visuals::DynamicMeshes,
        c: &FrameCombatSnapshot,
        time: f32,
        speed: f32,
        dt: f32,
    ) {
        if let Some(track) = self.tracks.get_mut(&c.frame_id) {
            let mut pose = *c;
            pose.shield_raised |= track
                .melee
                .is_some_and(|p| p.kind == orbital_rebellion_engine::MeleeKind::Bash);
            track.canvas.append(out, &pose, time, speed, dt);
        }
    }

    pub fn breach(&mut self, id: u32, seconds_from_contact: f32) {
        self.breach = Some((id, seconds_from_contact));
    }

    pub fn fire(&mut self, id: u32) {
        self.fired.insert(id);
    }

    pub fn step(&mut self, frames: &[FrameSnapshot], dt: f32) -> HashMap<u32, Stride> {
        self.tracks
            .retain(|id, _| frames.iter().any(|f| f.id == *id));
        let mut strides = HashMap::with_capacity(frames.len());
        for frame in frames {
            let track = self
                .tracks
                .entry(frame.id)
                .or_insert_with(|| Track::new(frame.position));
            if !crate::continuous_pose(track.last, frame.position) || track.kind != Some(frame.kind)
            {
                *track = Track::new(frame.position);
                track.kind = Some(frame.kind);
                track.damage = frame.hull_damage_ratio;
                track.elapsed = (frame.id % 37) as f32 * 1.76;
            }
            if self.fired.contains(&frame.id) {
                track.fire();
            }
            let melee = self.melee.iter().find(|p| p.frame_id == frame.id).copied();
            track.charge.advance(
                self.breach
                    .filter(|(id, _)| *id == frame.id && melee.is_none())
                    .map(|(_, t)| t),
                dt,
            );
            let damage = (frame.hull_damage_ratio - track.damage).max(0.);
            if damage > 0. {
                track.hit = (track.hit + 0.35 + 4. * damage).min(1.);
            }
            track.damage = frame.hull_damage_ratio;
            if !frame.grounded {
                track.falling_speed = track.falling_speed.max(-frame.velocity.y);
            }
            track.vertical_speed +=
                (frame.velocity.y - track.vertical_speed) * (1. - (-dt * 12.).exp());
            let travel = (frame.position - track.last).with_y(0.0);
            track.last = frame.position;
            let mut gait = track.advance(
                travel,
                frame.yaw,
                frame.grounded,
                frame.boosting().then_some(frame.velocity),
                dt,
            );
            gait.powered = matches!(frame.power, ChassisPowerState::Powered { .. });
            gait.attack = Strike::sample(melee, track.melee, dt, track.elapsed);
            track.melee = melee;
            strides.insert(frame.id, gait);
        }
        self.fired.clear();
        self.breach = None;
        self.melee.clear();
        strides
    }
}

impl Track {
    fn fire(&mut self) {
        self.since_shot = 0.;
        self.recoil_speed = (self.recoil_speed + 60.).min(84.);
    }

    fn new(last: Vec3) -> Self {
        Self {
            last,
            phase: 0.21,
            since_shot: 1.,
            ..Default::default()
        }
    }

    fn advance(
        &mut self,
        movement: Vec3,
        yaw: f32,
        grounded: bool,
        boost_velocity: Option<Vec3>,
        dt: f32,
    ) -> Stride {
        let dt = dt.clamp(0., 0.1);
        let smoothing = 1.0 - (-dt * 13.0).exp();
        self.elapsed += dt;
        self.since_shot += dt;
        // A second round adds impulse to the returning stock. Both position
        // and residual speed survive a burst at any display frame rate.
        let impulse = self.recoil_speed + 22. * self.recoil;
        let decay = (-22. * dt).exp();
        self.recoil = (self.recoil + impulse * dt) * decay;
        self.recoil_speed = (self.recoil_speed - 22. * impulse * dt) * decay;
        self.hit *= (-dt * 7.).exp();
        let previous_yaw = self.yaw.replace(yaw).unwrap_or(yaw);
        let angle = yaw - previous_yaw;
        let angle = angle.sin().atan2(angle.cos());
        let rate = (angle / dt.max(0.001)).clamp(-4., 4.);
        self.turn += (rate - self.turn) * smoothing;
        let rot = Quat::from_rotation_y(yaw);
        let local = rot.inverse() * movement;
        let dist = movement.length();
        let walk = grounded && boost_velocity.is_none();
        let speed = dist / dt.max(0.001);
        let target = if walk {
            ((speed + rate.abs() * 0.6) / 1.35).min(1.)
        } else {
            0.
        };
        let starting = self.weight < 0.01 || self.settling.is_some();
        self.weight += (target - self.weight) * smoothing;
        self.running += (ease((speed - 3.35) / 3.55) - self.running) * smoothing;
        // Use the simulation velocity even on render frames between ticks.
        // A reversal passes through neutral while the suspension stays loaded.
        let response = 1. - (-dt * 19.).exp();
        self.dash += ((boost_velocity.is_some() as u8 as f32) - self.dash) * response;
        let local_boost = rot.inverse() * boost_velocity.unwrap_or_default();
        let direction = local_boost / local_boost.length().max(4.);
        self.thrust = self.thrust.lerp(direction, response);
        // Integrate the change in filtered velocity throughout the interval.
        // A launch and a hard stop load the suspension equally at any refresh rate.
        let dv = (movement / dt.max(0.001)).clamp_length_max(12.) - self.last_velocity;
        let fast = (-27. * dt).exp();
        let slow = (-6. * dt).exp();
        self.lean = self.lean * slow + dv * (0.135 * 27. / 21. * (slow - fast));
        self.last_velocity += dv * (1. - fast);
        let touchdown = grounded && self.in_flight;
        if touchdown {
            let impulse = (self.falling_speed * 0.9).min(12.);
            self.rebound = (self.rebound + impulse * self.airborne).min(12.);
            self.falling_speed = 0.;
        }
        self.in_flight = !grounded;
        self.airborne += ((!grounded as u8 as f32) - self.airborne) * smoothing;
        let desired = if dist > 0.0001 {
            local / dist
        } else {
            Vec3::ZERO
        };
        self.travel = self.travel.lerp(desired, smoothing);
        let stride = self.travel / self.travel.length().max(0.48) * self.weight;
        // A weighty jog has an aerial interval. Shorter lateral steps keep
        // the legs clear when changing direction or turning in place.
        let length = (4.16 + 1.78 * self.running) * (1. - 0.30 * stride.x.abs());
        let stance = 0.58 - 0.178 * self.running;
        if walk {
            // On a tight pivot shorten the step before a planted ankle
            // runs out of yaw. Walking a broad arc keeps its usual cadence.
            let advance = (dist / length + angle.abs() * 0.42).max(angle.abs() * 0.86);
            self.phase = (self.phase + advance).fract();
        }
        // Critically damped shock absorber, integrated analytically.
        let rate = match self.kind.map(FrameModelKind::role) {
            Some(FrameRole::Breacher) => 10.9,
            Some(FrameRole::Recon) => 14.3,
            _ => 12.,
        };
        let impulse = self.rebound + rate * self.compression;
        let decay = (-rate * dt).exp();
        self.compression = (self.compression + impulse * dt) * decay;
        self.rebound = (self.rebound - rate * impulse * dt) * decay;
        let cycle = self.phase * TAU;
        // Sink into the loading foot, then extend through mid-stance. On
        // a run, maximum compression comes later in the shorter contact.
        let load = (2. * cycle - 1.07 - 0.73 * self.running).cos();
        let drop = 0.045
            + self.compression
            + self.weight * (0.202 + 0.128 * self.running + load * (0.083 + 0.077 * self.running))
            + self.dash * 0.21;
        let mut toe = [0.; 2];
        let pivots = leg_pivots(
            self.kind,
            self.kind
                .map_or(BaseRigLineage::MilitiaGen2, FrameModelKind::base_rig),
        );
        // Reach down into the landing before the suspension takes the load.
        // In a boost the rear leg trails, freeing the opposite knee to lead.
        let fall = ease(-self.vertical_speed / 9.);
        let thrust = self.thrust;
        let trail = thrust.with_y(0.).length() * (1. - fall);
        if walk && target < 0.09 {
            if (self.weight > 0.1 || touchdown) && self.settling.is_none() {
                self.settling = Some(Settling {
                    // A vertical landing takes the load in the split stance
                    // from flight. Step home only after making contact.
                    from: if touchdown {
                        self.previous_feet.map(|foot| foot.with_y(0.))
                    } else {
                        self.previous_feet
                    },
                    yaw: self.shoe_yaw,
                    toe: if touchdown {
                        [0.; 2]
                    } else {
                        self.previous_toe
                    },
                    elapsed: if touchdown { -0.09 } else { 0. },
                    first: usize::from(self.previous_feet[1].y > self.previous_feet[0].y),
                });
            }
            if let Some(stop) = &mut self.settling {
                stop.elapsed += dt;
            }
        } else {
            self.settling = None;
        }
        let feet = std::array::from_fn(|i| {
            if let Some(stop) = &self.settling {
                // Keep one whole sole down while the other steps home.
                let delay = if stop.first == i { 0. } else { 0.225 };
                let step = ((stop.elapsed - delay) / 0.225).clamp(0., 1.);
                if step > 0. || self.footing.unsupported[i] {
                    self.plants[i] = None;
                }
                let reach = stop.from[i].length() + stop.yaw[i].abs();
                let lift = 0.24 * reach.min(1.) * (PI * step).sin().powi(2);
                let remaining = 1. - ease(step);
                self.shoe_yaw[i] = stop.yaw[i] * remaining;
                toe[i] = stop.toe[i] * remaining;
                return stop.from[i] * remaining + Vec3::Y * lift;
            }
            let phase = (self.phase + 0.5 * i as f32).fract();
            let swing = ((phase - stance) / (1. - stance)).max(0.);
            let side = if i == 0 { -1. } else { 1. };
            let foot = pivots[i][2].with_y(0.);
            let span = length * stance;
            // Keep the heel travelling backwards at the instant of contact.
            // A cubic with matched endpoint speeds gives the leg a trailing
            // arc at toe-off and a reach ahead of the next footfall.
            let offset = if phase < stance {
                0.5 - phase / stance
            } else {
                let sweep = swing * (1. - swing) * (2. * swing - 1.);
                ease(swing) - 0.5 + sweep * (1. - stance) / stance
            };
            let mut shift = stride * (span * offset);
            let lead = (self.turn * 0.24).clamp(-0.62, 0.62) * offset;
            shift += Quat::from_rotation_y(lead) * foot - foot;
            shift.x = side * (side * shift.x).clamp(-0.31, 0.64);
            shift.z += stride.x.abs() * side * 0.25;
            if walk && phase < stance && target >= 0.09 && !self.footing.unsupported[i] {
                // Resolve the sole from its previous world position, including
                // yaw about the hip. Release the lock if a rapid pivot would
                // cross the feet or hyperextend the leg.
                let from = self.previous_feet[i].with_y(0.);
                let contact = self.plants[i].get_or_insert_with(|| {
                    if starting && self.previous_feet[i].y < 0.01 {
                        // First push comes from the foot already on the floor.
                        self.last - movement + Quat::from_rotation_y(previous_yaw) * (foot + from)
                    } else {
                        let touchdown = from + (shift - from).clamp_length_max(10. * dt);
                        self.last + rot * (foot + touchdown)
                    }
                });
                let locked = (rot.inverse() * (*contact - self.last)).with_y(0.) - foot;
                let heading = self.shoe_yaw[i] - angle;
                if locked.length_squared() < 1.46 * 1.46
                    && locked.x * side > -0.41
                    && heading.abs() < 0.68
                {
                    shift = locked;
                    self.shoe_yaw[i] = heading;
                } else {
                    self.plants[i] = None;
                }
            } else {
                self.plants[i] = None;
            }
            if self.plants[i].is_none() {
                let place = -0.29 * stride.x + (self.turn * 0.15).clamp(-0.42, 0.42)
                    - side * 0.065 * self.weight;
                self.shoe_yaw[i] += (place - self.shoe_yaw[i]) * smoothing;
            }
            let arc = (PI * swing).sin();
            let clearance = arc * arc * (1.28 - 0.56 * swing);
            let lift = self.weight * clearance * (0.54 + 0.57 * self.running);
            // The shin folds first, then the toe rises to lead the heel.
            let split = side * (1. - thrust.x.abs());
            toe[i] = arc * (swing - 0.61) * (-stride.z) * (1.14 + 0.83 * self.running)
                - self.airborne * (0.36 - split * 0.19);
            // Raise the leading knee on a sidestep. Leave the unloaded boot
            // trailing the hips, with both knees extending towards touchdown.
            let lead = side * thrust.x;
            let tuck = vec3(
                side * (0.045 + 0.29 * thrust.x.abs()) - 0.17 * thrust.x,
                0.655 + 0.185 * split + (0.20 + 0.11 * split) * trail + 0.32 * lead
                    - 0.21 * thrust.y.max(0.),
                0.03 - 0.66 * side + (0.38 * side - 0.13) * thrust.z,
            )
            .lerp(vec3(0.12 * side, 0.08, -side * 0.46), fall);
            toe[i] += self.airborne
                * (fall * 0.16 - trail * (0.17 - 0.21 * split) - 0.24 * thrust.y.max(0.)
                    + 0.23 * lead);
            // Spread the stance across the line of a strafe. A reverse
            // changes the fore/aft split without making the feet cross.
            let ground = 1. - self.airborne;
            let lunge = vec3(
                side * (0.093 * self.dash + 0.29 * thrust.x.abs()),
                0.15 * self.dash + 0.095 * side * thrust.z.abs() - 0.09 * lead,
                -(side * 0.83 + 0.12) * thrust.z + side * 0.24 * thrust.x.abs(),
            );
            let mut target = shift + Vec3::Y * lift + tuck * self.airborne + lunge * ground;
            toe[i] -= ground * (self.dash * 0.18 + 0.23 * (side * thrust.z.abs() - lead));
            if self.plants[i].is_some() {
                // Once loaded, neither the last bit of tuck nor the trailing
                // dash pose may drag a planted toe across the floor.
                toe[i] = 0.;
                target = shift;
            } else {
                let from = self.previous_feet[i].with_y(0.);
                let move_to = target.with_y(0.) - from;
                target = (from + move_to.clamp_length_max(dt * 16.)).with_y(target.y);
                // Pick up the heel on the outside of a pivot, then swing
                // the toes into the new heading before locking the sole.
                let turn = (self.turn.abs() * 0.30).min(1.) * clearance;
                target.y += 0.14 * turn * self.weight;
                toe[i] += (swing - 0.5) * 0.56 * turn * self.weight;
            }
            target
        });
        if let Some(stop) = &self.settling
            && stop.elapsed >= 0.45
        {
            self.phase = if stop.first == 0 { 0.21 } else { 0.71 };
            self.settling = None;
        }
        self.previous_feet = feet;
        self.previous_toe = toe;
        Stride {
            feet,
            drop,
            toe,
            shoe_yaw: self.shoe_yaw,
            shoulder_swing: (cycle - 0.46).cos() * self.weight,
            stride_load: (2. * cycle - 2.0).cos() * self.weight,
            swing: (cycle - 0.16).cos() * self.weight,
            lateral: (cycle + 0.22).sin() * self.weight,
            impact: self.compression,
            travel: stride,
            turn: self.turn,
            inertia: rot.inverse() * self.lean.clamp_length_max(1.),
            airborne: self.airborne,
            dash: self.dash,
            thrust: self.thrust,
            running: self.running,
            elapsed: self.elapsed,
            weight: self.weight,
            hit: self.hit,
            kick: self.recoil.min(1.55),
            shooting: 1. - ease((self.since_shot - 0.35) / 0.36),
            charge: self.charge,
            kind: self.kind,
            ..Default::default()
        }
    }
}

impl Stride {
    /// Undo the torso wind-up at a belt pin. The carrier turns with
    /// the pelvis, while the suspended tool trails a change of stride.
    pub(crate) fn belt_pose(self, pin: Vec3) -> (Vec3, Quat, f32) {
        let center = vec3(0., pin.y, 0.12);
        let local = center + self.sway + self.hips * (pin - center);
        let inv = self.torso.inverse();
        let trail = (0.086 * self.shoulder_swing + 0.14 * self.inertia.z - 0.11 * self.impact)
            .clamp(-0.23, 0.23);
        (inv * (local - self.shift), inv * self.hips, trail)
    }

    pub(crate) fn grip(self, right: bool) -> f32 {
        let squeeze = self.attack.engaged.max(self.kick).max(self.stagger);
        let side = if right { 1. } else { -1. };
        let carry = 0.19
            + 0.09 * (self.elapsed * 2.8 + side).sin()
            + 0.33 * self.weight
            + 0.11 * side * self.swing
            + 0.34 * self.dash;
        squeeze.max(carry).min(1.)
    }

    pub fn stagger(&mut self, strength: f32) {
        self.stagger = strength.clamp(0., 1.);
    }

    /// Apply only to the interpolated render copy. The simulated rays, floor
    /// normal and collision capsule stay untouched.
    pub fn brace(&mut self, c: &mut FrameCombatSnapshot) {
        if c.downed || c.active_graft.is_some() {
            *self = Self::default();
            return;
        }
        self.kind = Some(c.kind);
        // A contact normal belongs to a boot. Keep the hips over the feet,
        // even when the ramp rises steeply in front of the Pilot. Re-express
        // the measured ankles and sole planes in this upright pose.
        let ground = c.tilt_rotation();
        let root = if self.powered {
            let upright = Quat::from_rotation_y(c.yaw);
            let bank = (upright.inverse() * ground).slerp(Quat::IDENTITY, self.airborne);
            for (i, [_, _, ankle]) in leg_pivots(self.kind, c.kind.base_rig())
                .into_iter()
                .enumerate()
            {
                self.feet[i] = bank * (ankle + self.feet[i]) - ankle;
                self.sole_tilt[i] = bank * self.sole_tilt[i];
            }
            upright
        } else {
            ground
        };
        let role = c.kind.role();
        let mass = match role {
            FrameRole::Breacher => 1.18,
            FrameRole::Sniper => 1.04,
            FrameRole::Recon => 0.79,
            _ => 1.,
        };
        let heavy = c
            .primary_weapon
            .is_some_and(crate::frame_visuals::is_hammer);
        let rifle = self.powered && crate::frame_visuals::shouldered(c);
        let Charge {
            hold,
            wind,
            strike,
            follow,
        } = if heavy {
            self.charge
        } else {
            Charge::default()
        };
        let kick = self.kick
            * match role {
                FrameRole::Sniper => 1.36,
                FrameRole::Recon => 0.58,
                _ => 1.,
            };
        let mut attack = self.attack;
        let drawing = self.lift > 0.;
        let hand = if c.kind == FrameModelKind::Vanguard {
            -1.
        } else {
            1.
        };
        let release = ease(self.lift / 0.44);
        let dip = release * (1. - ease((self.lift - 0.46) / 0.37));
        if drawing {
            attack.turn *= hand;
            attack.bank *= hand;
            attack.transfer.x *= hand;
        }
        let stagger = self.stagger;
        let idle = (1. - self.weight) * (1. - self.airborne) * (1. - attack.engaged);
        let clock = self.elapsed * (1.92 / mass) + c.kind as u32 as f32;
        let breath = clock.sin() * idle;
        let settle = (clock * 0.39).sin() * idle;
        let direction = self.travel.z + self.thrust.z;
        let twist = self.shoulder_swing * (-direction).clamp(-1., 1.);
        let side = self.lateral;
        // The pelvis lags a push and carries past a braking foot. The
        // suspension takes that load only when the legs support the Chassis.
        let support = mass * (1. - self.airborne) * (1. - self.dash);
        let carry = self.inertia * support;
        let pivot = self.turn * support;
        self.drop += 0.032 * breath
            + 0.17 * carry.length()
            + 0.08 * self.hit
            + 0.04 * kick
            + 0.105 * wind
            + 0.16 * strike
            + 0.31 * follow
            + attack.drop
            + 0.36 * stagger;
        // The leading knee carries the strike. Counter-rotate about the
        // balls of the feet, preserving world-space ankle contacts.
        self.shoe_yaw[0] += 0.12 * attack.turn;
        self.shoe_yaw[1] -= 0.17 * attack.turn;
        self.sway = vec3(
            -0.196 * side + 0.103 * settle - 0.042 * self.turn + 0.122 * wind - 0.17 * follow
                + self.balance,
            0.,
            -0.17 * strike + 0.062 * kick + 0.078 * wind + 0.048 * self.stride_load,
        ) - carry * 0.23
            + attack.transfer
            + vec3(-0.13, 0., 0.23) * stagger;
        self.hips = Quat::from_rotation_y(
            -0.202 * self.swing * -direction - 0.086 * pivot + 0.17 * strike - 0.10 * wind
                + 0.42 * attack.turn,
        ) * Quat::from_rotation_z(-0.093 * side + 0.58 * self.balance);
        if self.footing > 0. {
            self.make_room_for_stance(c.kind);
        }
        let uphill = (ground * self.travel).y.max(0.) * self.footing;
        let pitch = direction * (0.093 + 0.145 * self.running)
            + self.thrust.z * 0.14
            + 0.16 * self.thrust.y
            + direction * uphill * 0.16
            + self.inertia.z * 0.115
            - 0.42 * self.impact
            - 0.14 * self.airborne * (1. - self.dash)
            + 0.092 * kick
            + 0.15 * self.hit
            + 0.022 * breath
            - 0.038 * self.stride_load
            + 0.16 * wind
            - 0.18 * strike
            - 0.19 * follow
            + attack.pitch
            + 0.23 * stagger;
        let yaw = if rifle {
            -0.48 * (1. - release) + 0.087 * twist - hand * dip * 0.19
        } else {
            0.211 * twist
        } + 0.031 * settle
            + 0.023 * self.turn
            - 0.052 * pivot
            - 0.086 * kick
            - 0.46 * wind
            + 0.46 * strike
            + 0.32 * follow
            + 0.07 * self.hit
            + attack.turn
            - 0.26 * stagger;
        let roll = -hand * dip * 0.18 + 0.072 * side
            - 0.16 * self.travel.x
            - 0.117 * self.inertia.x
            - 0.36 * self.thrust.x
            + 0.035 * self.turn
            - 0.021 * settle
            + 0.067 * wind
            - 0.098 * strike
            + 0.059 * self.hit
            + attack.bank
            + 0.19 * stagger;
        self.torso = Quat::from_rotation_y(yaw)
            * Quat::from_rotation_z(roll)
            * Quat::from_rotation_x(pitch.clamp(-0.61, 0.36));
        let center = vec3(0., 3.79, 0.12);
        self.shift = center + self.sway - self.torso * center;
        // Stabilize the optics into the turn and let the neck absorb part
        // of the landing, instead of moving the head rigidly with the chest.
        self.head = self.torso.inverse().slerp(Quat::IDENTITY, 0.18)
            * Quat::from_rotation_y(
                0.083 * self.turn + 0.06 * settle + 0.049 * (clock * 1.23).sin() * idle,
            )
            * Quat::from_rotation_x(
                -0.24 * self.impact + 0.027 * breath - 0.08 * follow
                    + 0.35 * attack.pitch
                    + 0.13 * stagger,
            );
        let body = root * self.torso;
        let delta = body * ground.inverse();
        let d = root * (self.shift - Vec3::Y * self.drop);
        for (right, arm) in [(false, &mut c.left_arm_pose), (true, &mut c.right_arm_pose)] {
            let sh = arm.shoulder;
            let swing = if right && rifle {
                0.052 * twist - 0.105 * kick - 0.046 * self.stride_load
            } else if right {
                0.236 * twist - 0.103 * kick - 0.11 * self.airborne
            } else if c.shield_raised {
                0.
            } else {
                -self.swing * (0.36 + 0.29 * self.running) + 0.28 * self.airborne
            };
            let arc = body * Quat::from_rotation_x(swing - 0.29 * self.impact);
            let upper = ground.inverse() * (arm.elbow - sh);
            let lower = ground.inverse() * (arm.wrist - arm.elbow);
            arm.shoulder = c.position + d + delta * (sh - c.position);
            arm.elbow = arm.shoulder + arc * upper;
            let flex = if right {
                0.063 * self.stride_load + 0.124 * kick + 0.022 * breath
            } else if !c.shield_raised {
                0.41 * self.running * self.weight - 0.19 * self.shoulder_swing
                    + 0.16 * self.airborne
            } else {
                0.
            };
            arm.wrist = arm.elbow + arc * (Quat::from_rotation_x(flex) * lower);
            if right && !heavy {
                // The shoulder catches the stock after the fast wrist impulse.
                arm.elbow += root * vec3(0.108 * kick, 0.15 * kick, 0.075 * kick);
                arm.wrist += root * vec3(0., 0.083 * kick, 0.097 * kick);
            }
        }
        if heavy
            && (self.powered
                || hold > 0.001
                || self.dash > 0.01
                || self.weight > 0.01
                || c.shield_raised)
        {
            // The shield leads with the left shoulder. Pull the hammer up
            // and out, then drive its head down past the point of contact.
            let charged = if c.shield_raised {
                1.
            } else {
                (self.dash + self.weight * 0.81).min(1.).max(hold)
            };
            if c.has_offhand_shield && !c.limb(LimbSocket::LeftArm).severed {
                let dims = FrameRigDimensions::for_kind(c.limb(LimbSocket::LeftArm).origin_kind);
                let arm = &mut c.left_arm_pose;
                let elbow = arm.shoulder
                    + root
                        * vec3(
                            -0.33 - 0.51 * strike,
                            -0.51 - 0.16 * side + 0.2 * wind,
                            -0.83 + 0.17 * self.swing,
                        )
                        .normalize()
                        * dims.upper_arm_len(ArmSide::Left);
                let wrist = elbow
                    + root
                        * vec3(0.64 - 0.43 * follow, 0.28 + 0.15 * self.stride_load, -0.76)
                            .normalize()
                        * dims.forearm_len(ArmSide::Left);
                arm.elbow = arm.elbow.lerp(elbow, charged);
                arm.wrist = arm.wrist.lerp(wrist, charged);
                let guard = root
                    * vec3(
                        -0.16 - 0.41 * strike - 0.34 * follow + 0.08 * twist,
                        0.04 + 0.09 * side,
                        -1.,
                    )
                    .normalize();
                let low =
                    body * Quat::from_rotation_y(0.64) * Quat::from_rotation_x(-0.12) * Vec3::NEG_Z;
                arm.aim_dir = low.lerp(guard, charged).normalize_or(guard);
                // A leading shield is a carry pose only. The cockpit must
                // reflect the simulated block state, even during a charge.
                self.lead_with_shield = charged > 0.;
            }
            let dims = FrameRigDimensions::for_kind(c.limb(LimbSocket::RightArm).origin_kind);
            let arm = &mut c.right_arm_pose;
            // Balance the hammer above the fist on a bent arm. The haft
            // trails the elbow, then overtakes it as the strike unrolls.
            let carry = if self.powered { 1. - self.shooting } else { 0. };
            let sweep = self.shoulder_swing * (0.29 + 0.27 * self.running);
            let drive = (1. - hold) * sweep;
            let upper = vec3(
                0.48 + 0.35 * wind - 0.28 * strike,
                -0.93 + 1.51 * wind + 0.82 * strike + 0.12 * drive,
                0.18 + 0.65 * wind - 1.38 * strike - 0.93 * follow - drive,
            );
            let elbow =
                arm.shoulder + root * upper.normalize() * dims.upper_arm_len(ArmSide::Right);
            let raise = hold.max(carry);
            if raise > 0. {
                arm.elbow = arm.elbow.lerp(elbow, raise);
                let arc = (1.28 + 0.31 * drive + 0.06 * breath) * (1. - strike) * (1. - follow);
                let aim = vec3(
                    0.31 - 0.14 * wind - 0.44 * strike - 0.86 * follow,
                    arc + 1.95 * wind - 0.26 * strike - 1.19 * follow,
                    -0.68 + 1.36 * wind - 0.16 * strike,
                )
                .normalize();
                let lower = crate::frame_visuals::hammer_lower(
                    aim,
                    -0.12 + 0.28 * wind - 0.29 * strike,
                    0.32 + 0.32 * strike,
                );
                let wrist = elbow + root * lower * dims.forearm_len(ArmSide::Right);
                arm.wrist = arm.wrist.lerp(wrist, raise);
                arm.aim_dir = arm.aim_dir.lerp(root * aim, raise).normalize_or(root * aim);
            }
        }
        if !drawing {
            self.lead_with_shield |= attack.pose_arms(c, root, heavy);
        }
        if rifle && !self.lead_with_shield {
            crate::frame_visuals::fit_rifle(c);
        }
        // Re-project the elbows after the firing impulse and pose blends.
        // This prevents telescoping joints on a donor arm of another size.
        for (side, socket) in [
            (ArmSide::Left, LimbSocket::LeftArm),
            (ArmSide::Right, LimbSocket::RightArm),
        ] {
            let dims = FrameRigDimensions::for_kind(c.limb(socket).origin_kind);
            let arm = match side {
                ArmSide::Left => &mut c.left_arm_pose,
                ArmSide::Right => &mut c.right_arm_pose,
            };
            let upper = dims.upper_arm_len(side);
            let lower = dims.forearm_len(side);
            let target = arm.wrist - arm.shoulder;
            let axis = target.normalize_or(root * Vec3::NEG_Z);
            let len = target
                .length()
                .clamp((upper - lower).abs() + 0.002, upper + lower - 0.002);
            let along = (upper * upper - lower * lower + len * len) / (2. * len);
            let bend = (arm.elbow - arm.shoulder)
                .reject_from_normalized(axis)
                .normalize_or(axis.any_orthonormal_vector());
            arm.elbow =
                arm.shoulder + axis * along + bend * (upper * upper - along * along).max(0.).sqrt();
            arm.wrist = arm.shoulder + axis * len;
        }
        c.position += d;
        c.ground_normal = body * Vec3::Y;
        let planar = Quat::from_rotation_arc(Vec3::Y, c.ground_normal).inverse() * body * Vec3::Z;
        c.yaw = planar.x.atan2(planar.z);
        if drawing {
            self.belt = crate::frame_visuals::belt::draw(c, *self, root, attack.pose);
        }
    }
    /// Solve the knee in the plane of the target and the front knee guard.
    /// Use each Chassis's own inverse bind pivots when its skin is present.
    pub fn matrices(self, rig: BaseRigLineage) -> [[[f32; 4]; 4]; 6] {
        let mut result = [Mat4::IDENTITY.to_cols_array_2d(); 6];
        let pivots = leg_pivots(self.kind, rig);
        let undo = Mat4::from_rotation_translation(self.torso, self.shift).inverse();
        for (side, offset) in self.feet.into_iter().enumerate() {
            let offset = offset + Vec3::Y * self.drop;
            if self.kind.is_none() && offset.length_squared() < 0.000001 {
                continue;
            }
            let [hip, knee, foot] = pivots[side];
            let center = vec3(0., hip.y, 0.12);
            let pivot = center + self.sway + self.hips * (hip - center);
            let upper = knee - hip;
            let lower = foot - knee;
            let reach = foot + offset - pivot;
            let len = reach
                .length()
                .clamp(0.1, upper.length() + lower.length() - 0.001);
            let axis = reach.normalize();
            let bend = (knee - hip)
                .reject_from_normalized((foot - hip).normalize())
                .reject_from_normalized(axis)
                .normalize_or(Vec3::NEG_Z);
            let along = (len * len + upper.length_squared() - lower.length_squared()) / (2.0 * len);
            let hinge = pivot
                + axis * along
                + bend * (upper.length_squared() - along * along).max(0.0).sqrt();
            let segment = |pivot: Vec3, to: Vec3, from_dir: Vec3, dir: Vec3| {
                let q = Quat::from_rotation_arc(from_dir.normalize(), dir.normalize());
                (undo * Mat4::from_rotation_translation(q, to - q * pivot)).to_cols_array_2d()
            };
            result[side * 3] = segment(hip, pivot, upper, hinge - pivot);
            // A steep edge can put the desired contact beyond even a straight
            // leg. Keep the ankle attached to the shin as the support unloads.
            let ankle = (foot + offset).lerp(pivot + axis * len, self.footing);
            result[side * 3 + 1] = segment(knee, hinge, lower, ankle - hinge);
            let roll = self.sole_tilt[side]
                * Quat::from_rotation_y(self.shoe_yaw[side])
                * Quat::from_rotation_x(self.toe[side]);
            result[side * 3 + 2] = (undo
                * Mat4::from_rotation_translation(roll, ankle - roll * foot))
            .to_cols_array_2d();
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use orbital_rebellion_engine::MeleeKind;

    #[test]
    fn concurrent_attacks_are_scoped_to_their_frames_and_expire_per_sample() {
        use orbital_rebellion_engine::{FIXED_DT, HeadlessSimulation, PilotTuning, SectorScene};
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let scene = SectorScene::load_glb(root.join("scenes/colonial_courtyard.glb")).unwrap();
        let mut sim = HeadlessSimulation::new(
            &scene,
            PilotTuning::load_ron(root.join("tuning/pilot.ron")).unwrap(),
        );
        let a = sim.spawn_frame(FrameModelKind::Vanguard, Vec3::X * 6., 0.);
        let b = sim.spawn_frame(FrameModelKind::Aegis, Vec3::ZERO, PI);
        let mut motion = Motion::default();
        let attacks = [(a, 0.30), (b, 0.50)].map(|(frame_id, phase)| MeleePose {
            frame_id,
            kind: MeleeKind::Swing,
            phase,
            charge: 0.,
            charging: false,
            boosted: false,
        });
        for pose in attacks {
            motion.melee(Some(pose));
        }
        let shown = motion.step(&sim.frames(), FIXED_DT);
        for pose in attacks {
            assert_eq!(shown[&pose.frame_id].attack.pose, Some(pose));
        }
        let next = motion.step(&sim.frames(), FIXED_DT);
        assert!(next.values().all(|s| s.attack.pose.is_none()));
    }

    fn attack(
        kind: FrameModelKind,
        action: MeleeKind,
        phase: f32,
    ) -> (FrameCombatSnapshot, Stride) {
        let mut c = FrameCombatSnapshot::new(1, kind, Vec3::ZERO, 0., &Default::default());
        crate::frame_visuals::brace_weapon(&mut c, 0.);
        let pose = MeleePose {
            frame_id: 1,
            kind: action,
            phase,
            charge: 1.,
            charging: phase <= 0.30,
            boosted: true,
        };
        let mut stride = Stride {
            powered: true,
            attack: Strike::sample(Some(pose), None, 1. / 60., 0.),
            lift: if action != MeleeKind::Bash
                && matches!(kind, FrameModelKind::Minuteman | FrameModelKind::Vanguard)
            {
                1.
            } else {
                0.
            },
            ..Default::default()
        };
        stride.brace(&mut c);
        (c, stride)
    }

    #[test]
    fn forehand_backhand_and_slam_cross_the_target_on_contact() {
        for kind in [FrameModelKind::IronwallSapper, FrameModelKind::Aegis] {
            let point = |action, phase| {
                let (frame, _) = attack(kind, action, phase);
                let (mount, rotation) = crate::frame_visuals::weapon_mount(
                    frame.right_arm_pose,
                    frame.primary_weapon.unwrap(),
                );
                mount + rotation * vec3(0., 0., -1.59)
            };
            use MeleeKind::*;
            for action in [Swing, Return, Finisher, Plunge] {
                let a = point(action, 0.3);
                let b = point(action, 0.5);
                let c = point(action, 0.7);
                assert!(
                    b.z < -2.4 && b.x.abs() < 1.2 && (2.6..4.7).contains(&b.y),
                    "{kind:?} {action:?} {a:?} {b:?} {c:?}"
                );
                match action {
                    Swing => assert!(a.x > b.x && b.x > c.x),
                    Return => assert!(a.x < b.x && b.x < c.x),
                    _ => assert!(a.y > b.y + 3. && b.y > c.y + 0.75),
                }
            }
            let (wind, _) = attack(kind, Bash, 0.3);
            let (hit, _) = attack(kind, Bash, 0.5);
            assert!(hit.left_arm_pose.wrist.z < wind.left_arm_pose.wrist.z - 1.);
            assert!(hit.left_arm_pose.aim_dir.dot(Vec3::NEG_Z) > 0.96);
        }
    }

    #[test]
    fn belt_tools_clear_the_clip_with_the_grip_seated_and_the_rifle_supported() {
        use crate::frame_visuals::{belt, brace_weapon};
        for kind in [FrameModelKind::Minuteman, FrameModelKind::Vanguard] {
            let right = kind == FrameModelKind::Minuteman;
            let dims = FrameRigDimensions::for_kind(kind);
            let mut last = None;
            for n in 0..=100 {
                let mut c =
                    FrameCombatSnapshot::new(1, kind, vec3(-4., 0., 2.), 1.8, &Default::default());
                brace_weapon(&mut c, 0.);
                if !right {
                    for arm in [&mut c.left_arm_pose, &mut c.right_arm_pose] {
                        arm.shoulder.y += 0.32;
                        arm.elbow.y += 0.32;
                        arm.wrist.y += 0.32;
                    }
                }
                let lift = n as f32 / 100.;
                let mut stride = Stride {
                    powered: true,
                    lift,
                    ..Default::default()
                };
                stride.brace(&mut c);
                let rail = belt::keeper(&c, stride);
                let hand = stride.belt.map_or(rail, |b| b.held);
                if let Some(p) = last {
                    assert!(hand.center.distance(p) < 0.14, "{kind:?} {n}");
                }
                last = Some(hand.center);
                if n <= 45 {
                    assert!(rail.center.distance(hand.center) < 1e-4);
                }
                if n == 100 {
                    assert!(rail.center.distance(hand.center) > 1.);
                }
                if let Some(b) = stride.belt {
                    assert_eq!(b.supported_rifle.is_some(), right);
                    if n >= 42 {
                        let arm = if right {
                            c.right_arm_pose
                        } else {
                            c.left_arm_pose
                        };
                        belt::assert_grip(hand, arm, right);
                    }
                }
                for (side, arm) in [
                    (ArmSide::Right, c.right_arm_pose),
                    (ArmSide::Left, c.left_arm_pose),
                ] {
                    assert!(
                        (arm.shoulder.distance(arm.elbow) - dims.upper_arm_len(side)).abs() < 0.001
                    );
                    assert!((arm.wrist.distance(arm.elbow) - dims.forearm_len(side)).abs() < 0.001);
                }
            }
        }
    }

    #[test]
    fn belt_gear_follows_the_hips_through_a_turn() {
        let (_, stride) = attack(FrameModelKind::Vanguard, MeleeKind::Swing, 0.3);
        let pin = vec3(-0.83, 3.52, 0.36);
        let (socket, tilt, _) = stride.belt_pose(pin);
        let pivot = vec3(0., pin.y, 0.12);
        let expected = pivot + stride.sway + stride.hips * (pin - pivot);
        assert!((stride.torso * socket + stride.shift).distance(expected) < 1e-4);
        assert!((stride.torso * tilt * Vec3::X).distance(stride.hips * Vec3::X) < 1e-4);
    }

    #[test]
    fn hammer_stays_across_the_palm_through_carry_fire_and_contact() {
        use crate::frame_visuals::{brace_weapon, hammer_center, rest_in_foundry};
        for kind in [FrameModelKind::IronwallSapper, FrameModelKind::Aegis] {
            let check = |c: FrameCombatSnapshot| {
                let arm = c.right_arm_pose;
                let (center, rot) = hammer_center(arm);
                let lower = (arm.wrist - arm.elbow).normalize();
                let bend = lower.angle_between(center - arm.wrist).to_degrees();
                assert!(bend < 36., "{kind:?} wrist bend {bend} at {arm:?}");
                assert!((rot * Vec3::NEG_Z).dot(arm.aim_dir) > 0.999);
                rot
            };
            let mut c = FrameCombatSnapshot::new(1, kind, Vec3::ZERO, 0.63, &Default::default());
            rest_in_foundry(&mut c, 1.);
            check(c);
            assert!((-0.38..-0.19).contains(&c.right_arm_pose.aim_dir.y));
            for n in 0..=60 {
                let t = n as f32 / 60.;
                let mut fire = c;
                fire.right_arm_pose.aim_dir =
                    c.tilt_rotation() * Quat::from_rotation_x(2.8 * t - 1.4) * Vec3::NEG_Z;
                brace_weapon(&mut fire, t);
                check(fire);
                let mut charge = c;
                let mut stride = Stride {
                    powered: true,
                    charge: Charge::sample(t * 1.31 - 0.6),
                    ..Default::default()
                };
                stride.brace(&mut charge);
                check(charge);
            }
            use MeleeKind::*;
            for action in [Swing, Return, Finisher, Plunge, Bash] {
                let mut prev = check(attack(kind, action, 0.).0);
                for n in 1..=100 {
                    let rot = check(attack(kind, action, n as f32 / 100.).0);
                    assert!(prev.angle_between(rot) < 0.42, "{kind:?} {action:?} {n}");
                    prev = rot;
                }
            }
        }
    }

    #[test]
    fn frame_reach_stays_in_proportion_to_the_seven_metre_chassis() {
        for kind in FrameModelKind::ROSTER_ALL {
            let dims = FrameRigDimensions::for_kind(kind);
            for side in [ArmSide::Right, ArmSide::Left] {
                let length = dims.upper_arm_len(side) + dims.forearm_len(side);
                assert!(
                    (0.28..=0.31).contains(&(length / 7.)),
                    "{kind:?} {side:?} {length}"
                );
            }
        }
    }

    #[test]
    fn melee_tracks_both_hands_and_full_arm_lengths() {
        for kind in FrameModelKind::ROSTER_ALL {
            for action in [
                MeleeKind::Swing,
                MeleeKind::Return,
                MeleeKind::Finisher,
                MeleeKind::Plunge,
            ] {
                let dims = FrameRigDimensions::for_kind(kind);
                for n in 0..=60 {
                    let (c, stride) = attack(kind, action, n as f32 / 60.);
                    if let Some(draw) = stride.belt {
                        let right = kind == FrameModelKind::Minuteman;
                        let arm = if right {
                            c.right_arm_pose
                        } else {
                            c.left_arm_pose
                        };
                        crate::frame_visuals::belt::assert_grip(draw.held, arm, right);
                    } else if crate::frame_visuals::shouldered(&c) {
                        crate::frame_visuals::assert_support_grip(c);
                    }
                    for (side, arm) in [
                        (ArmSide::Left, c.left_arm_pose),
                        (ArmSide::Right, c.right_arm_pose),
                    ] {
                        assert!(
                            (arm.elbow.distance(arm.shoulder) - dims.upper_arm_len(side)).abs()
                                < 0.001
                        );
                        assert!(
                            (arm.elbow.distance(arm.wrist) - dims.forearm_len(side)).abs() < 0.001
                        );
                        assert!(arm.aim_dir.is_normalized());
                    }
                }
            }
        }
    }

    #[test]
    fn powered_rifles_hold_both_grips_while_running_and_firing() {
        for kind in [
            FrameModelKind::RangerCourier,
            FrameModelKind::Spectre,
            FrameModelKind::Minuteman,
            FrameModelKind::LonghunterRifleman,
            FrameModelKind::Vanguard,
            FrameModelKind::Arbalest,
        ] {
            let mut track = Track::new(Vec3::ZERO);
            track.kind = Some(kind);
            for tick in 0..90 {
                if tick == 33 {
                    track.fire();
                }
                let motion = vec3(0.02, 0., -0.095);
                track.last += motion;
                let mut gait = track.advance(motion, 0., true, None, 1. / 60.);
                gait.powered = true;
                let mut c = FrameCombatSnapshot::new(3, kind, track.last, 0., &Default::default());
                let aim = vec3(0., 0.42 * (tick as f32 * 0.12).sin(), -1.).normalize();
                c.right_arm_pose.aim_dir = aim;
                crate::frame_visuals::brace_weapon(&mut c, track.elapsed);
                crate::chassis::align(&mut c);
                gait.brace(&mut c);
                assert_eq!(c.right_arm_pose.aim_dir, aim);
                crate::frame_visuals::assert_support_grip(c);
            }
        }
    }

    #[test]
    fn hammer_windup_drives_the_pauldron_then_eases_out_on_cancel() {
        let sample = |charge| {
            let mut c = FrameCombatSnapshot::new(
                2,
                FrameModelKind::IronwallSapper,
                Vec3::ZERO,
                0.,
                &Default::default(),
            );
            crate::frame_visuals::brace_weapon(&mut c, 0.);
            let mut stride = Stride {
                charge,
                powered: true,
                ..Default::default()
            };
            stride.brace(&mut c);
            let (_, plate) = crate::frame_visuals::pauldron_pose(&c, false);
            c.tilt_rotation().inverse() * plate
        };
        let mut charge = Charge::sample(-0.20);
        let high = sample(charge);
        let rest = sample(Charge::default());
        assert!(high.angle_between(rest) > 0.31);
        charge.advance(None, 1. / 60.);
        assert!(sample(charge).angle_between(high) < 0.28);
        for _ in 0..60 {
            charge.advance(None, 1. / 60.);
        }
        assert!(sample(charge).angle_between(rest) < 0.005);
    }
    #[test]
    fn a_burst_loads_the_stock_and_a_ground_dash_does_not_fake_a_landing() {
        let mut track = Track::new(Vec3::ZERO);
        let step = |track: &mut Track, grounded, dash: bool| {
            track.advance(
                Vec3::ZERO,
                0.,
                grounded,
                dash.then_some(Vec3::NEG_Z),
                1. / 60.,
            )
        };
        track.fire();
        let mut peak = 0_f32;
        for _ in 0..5 {
            peak = peak.max(step(&mut track, true, true).kick);
        }
        track.fire();
        let second = step(&mut track, true, true);
        assert!(second.kick > peak && second.airborne == 0.);
        assert!(second.feet[0].z < second.feet[1].z);
        step(&mut track, false, false);
        for _ in 0..60 {
            assert!(step(&mut track, true, false).impact < 0.001);
        }
        assert!(track.recoil < 0.001);
    }

    #[test]
    fn bursts_bank_in_the_local_direction_and_hold_the_weapon_on_target() {
        for kind in [FrameModelKind::Minuteman, FrameModelKind::Spectre] {
            for hz in [30, 60, 240] {
                let pose = |local: Vec3, grounded| {
                    let yaw = PI * 0.5;
                    let v = Quat::from_rotation_y(yaw) * local * 24.;
                    let dt = 1. / hz as f32;
                    let mut track = Track::new(Vec3::ZERO);
                    track.kind = Some(kind);
                    track.vertical_speed = v.y;
                    let mut gait = Stride::default();
                    for _ in 0..hz / 5 {
                        gait = track.advance(v.with_y(0.) * dt, yaw, grounded, Some(v), dt);
                    }
                    let mut c =
                        FrameCombatSnapshot::new(1, kind, Vec3::ZERO, yaw, &Default::default());
                    crate::frame_visuals::brace_weapon(&mut c, 0.);
                    let aim = c.right_arm_pose.aim_dir;
                    gait.powered = true;
                    gait.brace(&mut c);
                    assert_eq!(c.right_arm_pose.aim_dir, aim);
                    for m in gait.matrices(kind.base_rig()) {
                        assert!((Mat4::from_cols_array_2d(&m).determinant() - 1.).abs() < 0.001);
                    }
                    (gait.torso * Vec3::Y, gait.feet)
                };
                for side in [-1., 1.] {
                    let (bank, feet) = pose(Vec3::X * side, false);
                    assert!(bank.x * side > 0.2);
                    assert!((feet[1].y - feet[0].y) * side > 0.18);
                    let (lean, boots) = pose(Vec3::Z * side, true);
                    assert!(lean.z * side > 0.2);
                    assert!((boots[0].z - boots[1].z) * side > 1.);
                }
                let (up, tuck) = pose(Vec3::Y, false);
                let (down, reach) = pose(Vec3::NEG_Y, false);
                assert!(up.z > 0.08 && down.z < -0.08);
                assert!(reach[0].y < tuck[0].y && reach[1].y < tuck[1].y);
                let (diagonal, _) = pose(vec3(-1., 1., 1.).normalize(), false);
                assert!(diagonal.z > 0. && diagonal.x < 0.);
            }
        }
    }

    #[test]
    fn launch_and_braking_load_the_hips_at_the_same_rate_on_each_display() {
        let sample = |hz: usize| {
            let mut track = Track::new(Vec3::ZERO);
            let dt = 1. / hz as f32;
            let mut loads = [0.; 2];
            for n in 1..=2 * hz {
                let step = if n <= hz {
                    Vec3::NEG_Z * 6.8 * dt
                } else {
                    Vec3::ZERO
                };
                track.last += step;
                let mut stride = track.advance(step, 0., true, None, dt);
                if n == hz / 10 || n == hz + hz / 10 {
                    let mut c = FrameCombatSnapshot::new(
                        1,
                        FrameModelKind::Minuteman,
                        track.last,
                        0.,
                        &Default::default(),
                    );
                    let mut neutral = Stride {
                        inertia: Vec3::ZERO,
                        ..stride
                    };
                    let mut baseline = c;
                    neutral.brace(&mut baseline);
                    stride.brace(&mut c);
                    assert!(stride.drop > neutral.drop + 0.08);
                    loads[usize::from(n > hz)] = stride.sway.z - neutral.sway.z;
                }
            }
            assert!(track.lean.length() < 0.004);
            assert!(loads[0] > 0.11 && loads[1] < -0.11);
            loads
        };
        let baseline = sample(60);
        for hz in [30, 240] {
            for (a, b) in baseline.into_iter().zip(sample(hz)) {
                assert!((a - b).abs() < 0.0001, "{hz} Hz: {a} vs {b}");
            }
        }
    }

    fn boot_contacts(
        mut stride: Stride,
        kind: FrameModelKind,
        position: Vec3,
        yaw: f32,
    ) -> [Vec3; 4] {
        let mut c = FrameCombatSnapshot::new(1, kind, position, yaw, &Default::default());
        crate::frame_visuals::brace_weapon(&mut c, 0.);
        let aim = c.right_arm_pose.aim_dir;
        stride.powered = true;
        stride.footing = 1.;
        stride.brace(&mut c);
        assert_eq!(c.right_arm_pose.aim_dir, aim);
        let model = Mat4::from_rotation_translation(c.tilt_rotation(), c.position);
        stride
            .sole_capsules(kind, model)
            .map(|[x, y, z, _]| vec3(x, y, z))
    }

    #[test]
    fn launch_pushes_from_the_resting_boot_and_stopping_turns_one_sole_at_a_time() {
        for kind in [FrameModelKind::Minuteman, FrameModelKind::Spectre] {
            for hz in [30, 60, 240] {
                let dt = 1. / hz as f32;
                let mut track = Track::new(Vec3::ZERO);
                track.kind = Some(kind);
                let idle = track.advance(Vec3::ZERO, 0., true, None, dt);
                let rest = boot_contacts(idle, kind, Vec3::ZERO, 0.);
                let movement = Vec3::NEG_Z * 6.8 * dt;
                track.last += movement;
                let start = track.advance(movement, 0., true, None, dt);
                let loaded = boot_contacts(start, kind, track.last, 0.);
                for j in 0..2 {
                    assert!(loaded[j].distance(rest[j]) < 0.002);
                }

                let mut pivot = Track::new(Vec3::ZERO);
                pivot.kind = Some(kind);
                // Start early in stance and stop with the other heel still up.
                pivot.phase = 0.04;
                let mut yaw = PI - 0.1;
                let idle = pivot.advance(Vec3::ZERO, yaw, true, None, dt);
                let planted = boot_contacts(idle, kind, Vec3::ZERO, yaw);
                for n in 1..=hz / 5 {
                    yaw = (yaw + 2.5 * dt + PI).rem_euclid(TAU) - PI;
                    if n == hz / 10 {
                        pivot.fire();
                    }
                    let turn = pivot.advance(Vec3::ZERO, yaw, true, None, dt);
                    let contacts = boot_contacts(turn, kind, Vec3::ZERO, yaw);
                    for j in 0..2 {
                        assert!(contacts[j].distance(planted[j]) < 0.002);
                    }
                }
                assert!(pivot.shoe_yaw[0] < -0.49);
                for n in 1..=hz / 2 {
                    let stop = pivot.advance(Vec3::ZERO, yaw, true, None, dt);
                    let contacts = boot_contacts(stop, kind, Vec3::ZERO, yaw);
                    if n <= hz / 5 {
                        for j in 0..2 {
                            assert!(contacts[j].distance(planted[j]) < 0.002);
                        }
                    }
                }
                assert!(pivot.settling.is_none());
                assert!(pivot.shoe_yaw.iter().all(|y| y.abs() < 0.001));
            }
        }
    }

    #[test]
    fn planted_sole_stays_fixed_while_the_torso_turns_and_fires() {
        let mut track = Track::new(Vec3::ZERO);
        track.kind = Some(FrameModelKind::IronwallSapper);
        track.phase = 0.04;
        track.running = 1.;
        track.weight = 1.;
        track.travel = Vec3::NEG_Z;
        track.fire();
        let mut anchor = None::<Vec3>;
        for sample in 0..15 {
            let yaw = sample as f32 * 0.008;
            let step = Quat::from_rotation_y(yaw) * vec3(0., 0., -0.097);
            track.last += step;
            let mut stride = track.advance(step, yaw, true, None, 1. / 60.);
            let mut c = FrameCombatSnapshot::new(
                3,
                FrameModelKind::IronwallSapper,
                track.last,
                yaw,
                &Default::default(),
            );
            let aim = c.right_arm_pose.aim_dir;
            stride.brace(&mut c);
            assert_eq!(c.right_arm_pose.aim_dir, aim);
            let m = stride.matrices(c.kind.base_rig());
            let sole = leg_pivots(track.kind, c.kind.base_rig())[0][2].with_y(0.);
            let point = c.position
                + c.tilt_rotation() * Mat4::from_cols_array_2d(&m[2]).transform_point3(sole);
            assert!(point.distance(*anchor.get_or_insert(point)) < 0.002);
        }
    }

    #[test]
    fn ironwall_leads_with_shield_and_drives_the_hammer_through_contact() {
        let sample = |t| {
            let mut c = FrameCombatSnapshot::new(
                2,
                FrameModelKind::IronwallSapper,
                Vec3::ZERO,
                0.,
                &Default::default(),
            );
            let mut stride = Stride {
                charge: Charge::sample(t),
                ..Default::default()
            };
            stride.brace(&mut c);
            assert!(stride.lead_with_shield && !c.shield_raised);
            assert!(c.left_arm_pose.wrist.z < c.left_arm_pose.shoulder.z - 1.);
            let dims = FrameRigDimensions::for_kind(c.kind);
            let arm = c.right_arm_pose;
            assert!(
                (arm.wrist.distance(arm.elbow) - dims.forearm_len(ArmSide::Right)).abs() < 0.0001
            );
            let (mount, rot) = crate::frame_visuals::weapon_mount(arm, c.primary_weapon.unwrap());
            mount + rot * vec3(0., 0., -1.59)
        };
        let high = sample(-0.18);
        let hit = sample(0.);
        let low = sample(0.24);
        assert!(high.y > hit.y + 1.4 && hit.y > low.y + 0.5);
        assert!(hit.z < high.z - 1.8);
    }

    #[test]
    fn landing_compresses_the_suspension_and_recovers_across_frame_rates() {
        let landing = |rate: usize| {
            let mut track = Track::new(Vec3::ZERO);
            let dt = 1. / rate as f32;
            let advance =
                |track: &mut Track, grounded| track.advance(Vec3::ZERO, 0., grounded, None, dt);
            for _ in 0..rate {
                advance(&mut track, false);
            }
            track.falling_speed = 10.;
            for _ in 1..rate / 10 {
                advance(&mut track, true);
            }
            let absorbed = advance(&mut track, true);
            for _ in 0..rate {
                advance(&mut track, true);
            }
            assert!(track.compression < 0.001);
            absorbed.drop
        };
        let peak = landing(60);
        assert!(peak > 0.25 && peak < 0.4);
        assert!((peak - landing(120)).abs() < 1e-4);
    }

    #[test]
    fn feet_cycle_on_distance_and_settle_to_bind_pose() {
        let mut walk = Track::new(Vec3::ZERO);
        let mut high = [0.0f32; 2];
        for _ in 0..90 {
            let s = walk.advance(Vec3::NEG_Z * 0.10, 0., true, None, 1. / 60.);
            for (height, offset) in high.iter_mut().zip(s.feet) {
                *height = height.max(offset.y);
            }
            for rig in [BaseRigLineage::MilitiaGen2, BaseRigLineage::CrownGen4] {
                for m in s.matrices(rig) {
                    assert!((Mat4::from_cols_array_2d(&m).determinant() - 1.0).abs() < 0.001);
                }
            }
        }
        assert!(high.iter().all(|h| *h > 0.48));
        for _ in 0..60 {
            walk.advance(Vec3::ZERO, 0., true, None, 1. / 60.);
        }
        assert!(walk.weight < 0.001);
    }
}
