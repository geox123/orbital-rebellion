//! Reactions to confirmed fire in free solo battles. A hit records one
//! muzzle position. Neither the shooter's inputs nor its future pose are read.
use super::*;
use rapier3d::parry::query::details::ShapeCastOptions;

const FLANK_HEIGHT: f32 = 17.;
const RETURN_AFTER: u64 = 106;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Evasion {
    ready_at: u64,
    pending: Option<Incoming>,
    active: Option<Maneuver>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Incoming {
    origin: Vec3,
    objective: CapturePointId,
    react_at: u64,
    zone: Option<(Vec3, f32)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Maneuver {
    hit: Incoming,
    kind: Move,
    direction: Vec3,
    floor: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Move {
    Sidestep,
    Hop,
    Flank,
}

impl Evasion {
    pub(super) fn committed(&self) -> bool {
        self.pending.is_some() || self.maneuvering()
    }

    pub(in crate::sim) fn maneuvering(&self) -> bool {
        self.active.is_some()
    }
}

impl HeadlessSimulation {
    pub(in crate::sim) fn apply_ranged_hit(
        &mut self,
        hit: Option<CombatHitTarget>,
        damage: f32,
        origin: Vec3,
        shooter: Option<Faction>,
    ) -> bool {
        let confirmed = self.apply_combat_hit(hit, damage);
        if confirmed
            && let Some(CombatHitTarget::FrameLimb { frame_id, .. }) = hit
            && let Some(d) = self.skirmish.as_mut()
            && !d.multiplayer_managed
            && d.scripted_objective.is_none()
            && d.outcome == MatchOutcome::InProgress
            && let Some(bot) = d.bot_frames.iter_mut().find(|b| b.frame_id == frame_id)
            && bot.faction != shooter.unwrap_or(d.config.pilot_faction)
        {
            bot.coordination.struck(self.tick, origin);
            if self.tick < bot.evasion.ready_at
                || bot.evasion.pending.is_some()
                || bot.evasion.active.is_some()
                || bot.coordination.busy()
            {
                return confirmed;
            }
            // Automatic fire cannot postpone a reaction indefinitely.
            bot.evasion.pending = Some(Incoming {
                origin,
                objective: bot.objective,
                react_at: self.tick + 14 + u64::from(frame_id) % 7,
                zone: d
                    .zones
                    .iter()
                    .find(|z| z.id == bot.objective)
                    .map(|z| (z.position, z.radius)),
            });
        }
        confirmed
    }

    pub(in crate::sim) fn cancel_evasion(&mut self, i: usize, bot: &mut BotFrameState) {
        bot.evasion.pending = None;
        if bot.evasion.active.take().is_some() {
            if self.frames[i].flying() {
                self.frames[i].velocity.y = 0.;
            }
            self.frames[i].reset_drive();
            bot.path.clear();
            bot.path_timer = 0.;
        }
    }

    pub(super) fn step_evasion(
        &mut self,
        i: usize,
        bot: &mut BotFrameState,
        goal: Vec3,
        dt: f32,
    ) -> bool {
        if let Some(hit) = bot.evasion.pending
            && self.tick >= hit.react_at
        {
            bot.evasion.pending = None;
            let frame = self.frames[i];
            if hit.objective == bot.objective
                && frame.grounded
                && frame.dash_ready()
                && frame.lift_hold == 0.
            {
                bot.evasion.active = self.pick_evasion(i, goal, hit);
                // Give the squad time to get back into position between exchanges.
                bot.evasion.ready_at = self.tick
                    + match bot.evasion.active {
                        Some(Maneuver {
                            kind: Move::Flank, ..
                        }) => 450,
                        Some(_) => 270,
                        None => 60,
                    };
            }
        }
        let Some(plan) = bot.evasion.active else {
            return false;
        };
        if plan.hit.objective != bot.objective
            || self.frame_combats[i].primary_weapon.is_none()
            || self.frame_combats[i].limb(LimbSocket::RightArm).severed
        {
            self.cancel_evasion(i, bot);
            return false;
        }
        if self.perform_evasion(i, plan, dt) {
            self.cancel_evasion(i, bot);
        }
        true
    }

    fn pick_evasion(&self, i: usize, goal: Vec3, hit: Incoming) -> Option<Maneuver> {
        use FrameModelKind::*;
        let f = self.frames[i];
        let spec = self.frame_variants.spec(f.kind);
        let speed = spec.dash_speed * f.mobility.dash;
        let incoming = (f.position - hit.origin).with_y(0.).try_normalize()?;
        let mut side = Vec3::Y.cross(incoming);
        // Prefer the side that advances the order. Alternate when already on post.
        let progress = side.dot(goal - f.position);
        if progress < -0.5
            || (progress.abs() <= 0.5 && (self.tick / 120 + u64::from(f.id)).is_multiple_of(2))
        {
            side = -side;
        }
        let primary = match f.kind {
            _ if f.hop_cooldown > 0. => Move::Sidestep,
            Spectre => Move::Flank,
            IronwallSapper | Aegis | LonghunterRifleman | Arbalest => Move::Sidestep,
            _ => Move::Hop,
        };
        // Try the preferred maneuver on either side, then a lower ground lane.
        for kind in [primary, Move::Sidestep] {
            let height = match kind {
                Move::Flank => FLANK_HEIGHT,
                Move::Hop => 6.,
                Move::Sidestep => 0.,
            };
            for dir in [side, -side] {
                let direction = match kind {
                    Move::Sidestep => dir,
                    _ => (dir + Vec3::Y * 0.55).normalize(),
                };
                // Match the distance covered by whole simulation ticks.
                let ticks = (spec.dash_duration / FIXED_DT).ceil();
                let distance = speed * ticks * FIXED_DT * direction.with_y(0.).length();
                // Once inside the objective, prefer the escape that still
                // leaves boots in the circle on landing. A retreat may leave it.
                if let Some((center, radius)) = hit.zone {
                    let relative = (f.position - center).with_y(0.);
                    if relative.length() <= radius && (relative + dir * distance).length() > radius
                    {
                        continue;
                    }
                }
                if self.clear_escape(i, dir, distance, height) {
                    return Some(Maneuver {
                        hit,
                        kind,
                        direction,
                        floor: f.position.y,
                    });
                }
            }
            if kind == Move::Sidestep {
                break;
            }
        }
        None
    }

    // Check the whole corridor on commitment. Include the vertical clearance
    // needed to rise and descend, and leave step-height terrain to the controller.
    pub(super) fn clear_escape(&self, i: usize, dir: Vec3, distance: f32, height: f32) -> bool {
        let at = self.frames[i].position;
        let ft = &self.frame_tuning;
        let end = at + dir * distance;
        if self.ground_below(end + Vec3::Y, 2.).is_none() || !self.clear_of_frames(i, dir, distance)
        {
            return false;
        }
        let step = routing::FRAME_STEP;
        let center =
            at + Vec3::Y * (ft.capsule_half_height + ft.capsule_radius + (height + step) * 0.5);
        let capsule = Capsule::new_y(
            ft.capsule_half_height + (height - step) * 0.5,
            ft.capsule_radius,
        );
        self.environment_query_pipeline(&DefaultQueryDispatcher)
            .cast_shape(
                &Pose::from_translation(Vector::new(center.x, center.y, center.z)),
                Vector::new(dir.x, 0., dir.z),
                &capsule,
                ShapeCastOptions::with_max_time_of_impact(distance),
            )
            .is_none()
    }

    fn clear_of_frames(&self, i: usize, dir: Vec3, distance: f32) -> bool {
        let pos = self.frames[i].position;
        let ft = &self.frame_tuning;
        let gap = 2. * ft.capsule_radius + 0.25;
        self.frames
            .iter()
            .zip(&self.frame_combats)
            .all(|(other, combat)| {
                if other.id == self.frames[i].id || combat.downed {
                    return true;
                }
                let offset = (other.position - pos).with_y(0.);
                let along = offset.dot(dir);
                along <= 0. || (offset - dir * along.min(distance)).length_squared() > gap * gap
            })
    }

    // Use the Pilot's impulse, gravity, flight ceiling and capsule sweep. A
    // recon pass lasts long enough for the normal weapon recovery and one shot.
    fn perform_evasion(&mut self, i: usize, plan: Maneuver, dt: f32) -> bool {
        let mut f = self.frames[i];
        let spec = self.frame_variants.spec(f.kind);
        let age = self.tick - plan.hit.react_at;
        let flight = plan.kind == Move::Flank;
        let launch = match plan.kind {
            Move::Sidestep => 0,
            Move::Hop => 11,
            Move::Flank => 26,
        };
        if age == 0 && launch > 0 {
            f.ground_boost = false;
            f.velocity.y = spec.hop_velocity;
            f.hop_cooldown = if flight {
                7.
            } else {
                self.frame_tuning.hop_cooldown
            };
            self.frame_events
                .push(FrameEvent::ThrusterHopped { frame_id: f.id });
        }
        if age == launch && f.dash_ready() && f.grounded == (launch == 0) {
            f.start_dash(spec, plan.direction);
            self.frame_events
                .push(FrameEvent::BoostDashed { frame_id: f.id });
        }
        let before = f.position;
        let was_grounded = f.grounded;
        let mut motion = Vec3::ZERO;
        if f.dash_remaining > 0. {
            motion = plan.direction * spec.dash_speed * f.mobility.dash;
            let lateral = motion.with_y(0.);
            if !self.clear_of_frames(i, lateral.normalize_or_zero(), lateral.length() * dt) {
                self.frames[i] = f;
                return true;
            }
            if f.air_dashing() {
                f.velocity = motion;
                self.limit_airspace(&mut f, dt);
                motion = f.velocity;
                f.velocity.y += self.frame_tuning.gravity * dt;
            }
        } else if flight {
            let room = plan.floor + FLANK_HEIGHT - f.position.y;
            let lift = PilotInput {
                jump: age < RETURN_AFTER && room > 0.01,
                crouch: age >= RETURN_AFTER,
                ..Default::default()
            };
            f.update_lift(lift, dt);
            self.fly_spectre(&mut f, lift, dt);
            f.velocity.y = f.velocity.y.min(room.max(0.) / dt) + self.frame_tuning.gravity * dt;
        }
        self.sweep_frame(&mut f, motion, dt);
        let delta = f.position - before;
        if f.air_dashing() {
            f.velocity = motion;
            f.resolve_air_dash(delta, dt, was_grounded);
        }
        // Keep facing the firing lane as the feet move across it.
        self.frames[i] = f;
        self.frame_combats[i].position = f.position;
        self.aim_bot_at(i, plan.hit.origin, dt);
        match plan.kind {
            Move::Sidestep => f.dash_remaining <= dt || delta.dot(plan.direction) < 0.01,
            _ => f.grounded || age >= 240,
        }
    }
}
