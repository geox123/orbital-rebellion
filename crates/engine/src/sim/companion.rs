//! Knox shares the Pilot's affiliation, regardless of the Chassis being worn.
//! The first body on a ray is authoritative, including after an order changes.
use super::*;

const MARK_TICKS: u64 = 6 * 60;
const SCAN_TICKS: u64 = 6;
const MARK_RANGE: f32 = 70.;

#[derive(Clone, Copy, Debug)]
pub(crate) struct KnoxContact {
    id: CombatHitTarget,
    pub(crate) point: Vec3,
    pub(crate) name: &'static str,
    pub(crate) marked_until: u64,
}

impl KnoxContact {
    fn matches(self, hit: Option<CombatHitTarget>) -> bool {
        match (self.id, hit) {
            (
                CombatHitTarget::FrameLimb { frame_id, .. },
                Some(CombatHitTarget::FrameLimb {
                    frame_id: other, ..
                }),
            ) => frame_id == other,
            _ => hit == Some(self.id),
        }
    }
}

impl HeadlessSimulation {
    /// Issue Suppress and identify the unit under the Pilot's reticle. A miss
    /// or a friendly in the foreground leaves the current orders intact.
    pub fn mark_knox_target(&mut self) -> bool {
        if !matches!(self.knox.state(), KnoxCoreState::AutonomousFrame { .. })
            || self.skirmish.as_ref().is_none_or(|d| {
                d.multiplayer_managed || d.outcome != MatchOutcome::InProgress || d.pilot_downed
            })
        {
            return false;
        }
        let pilot = self.snapshot();
        let dir = look_direction(pilot.yaw, pilot.pitch);
        let (_, hit) = self.raycast_combat_targets(pilot.eye_position, dir, MARK_RANGE, None);
        let Some(mut contact) = hit.and_then(|hit| self.hostile_contact(hit)) else {
            return false;
        };
        self.set_knox_posture(KnoxPosture::Suppress);
        contact.marked_until = self.tick + MARK_TICKS;
        self.knox.contact = Some(contact);
        true
    }

    fn hostile_contact(&self, hit: CombatHitTarget) -> Option<KnoxContact> {
        use CombatHitTarget::*;
        let d = self.skirmish.as_ref()?;
        let (id, point, name) = match hit {
            FrameLimb { frame_id, .. } => {
                let bot = d.bot_frames.iter().find(|b| b.frame_id == frame_id)?;
                if bot.faction == d.config.pilot_faction
                    || self.knox_controls_frame(frame_id)
                    || d.scripted_objective.is_some_and(|z| bot.objective != z)
                {
                    return None;
                }
                let idx = self.frames.iter().position(|f| f.id == frame_id)?;
                let frame = self.frames[idx];
                let combat = &self.frame_combats[idx];
                if combat.downed
                    || frame.occupied_by_pilot
                    || frame.power == ChassisPowerState::Inert
                {
                    return None;
                }
                let center = limb_local_bounds(frame.kind, LimbSocket::Core).0;
                (
                    FrameLimb {
                        frame_id,
                        socket: LimbSocket::Core,
                    },
                    frame.position + combat.tilt_rotation() * center,
                    frame.kind.display_name(),
                )
            }
            Infantry(i) => {
                let soldier = &d.infantry.get(i)?.snap;
                if !soldier.alive || soldier.faction == d.config.pilot_faction {
                    return None;
                }
                (hit, soldier.position + Vec3::Y * 1.15, "INFANTRY")
            }
            Dummy(_) => return None,
        };
        Some(KnoxContact {
            id,
            point,
            name,
            marked_until: 0,
        })
    }

    fn sees_contact(&self, from: Vec3, exclude: Option<u32>, contact: KnoxContact) -> bool {
        let offset = contact.point - from;
        let Some(dir) = offset.try_normalize() else {
            return false;
        };
        contact.matches(
            self.raycast_combat_targets(from, dir, offset.length() + 0.1, exclude)
                .1,
        )
    }

    pub(super) fn choose_knox_contact(
        &self,
        frame: FrameSnapshot,
        pilot: Vec3,
        posture: KnoxPosture,
    ) -> Option<KnoxContact> {
        if posture == KnoxPosture::Embark
            || self.skirmish.as_ref().is_some_and(|d| {
                d.multiplayer_managed || d.outcome != MatchOutcome::InProgress || d.pilot_downed
            })
        {
            return None;
        }
        let eye = frame.position + Vec3::Y * 4.35;
        let Some(d) = &self.skirmish else {
            // Retain the training range even when its targets start beyond firing range.
            return self
                .dummies
                .iter()
                .enumerate()
                .filter(|(_, d)| !d.destroyed)
                .map(|(i, d)| KnoxContact {
                    id: CombatHitTarget::Dummy(i),
                    point: d.position + Vec3::Y,
                    name: "TRAINING TARGET",
                    marked_until: 0,
                })
                .min_by(|a, b| {
                    eye.distance_squared(a.point)
                        .total_cmp(&eye.distance_squared(b.point))
                });
        };
        let previous = self.knox.contact;
        if let Some(last) = previous
            && let Some(mut live) = self.hostile_contact(last.id)
        {
            if last.marked_until > self.tick {
                // The Pilot can guide Knox toward a distant mark. Neither can
                // keep tracking a unit concealed from both of them.
                let visible = self.sees_contact(eye, Some(frame.id), live)
                    || self.sees_contact(self.snapshot().eye_position, None, live);
                if visible && live.point.distance_squared(pilot) <= MARK_RANGE * MARK_RANGE {
                    live.marked_until = last.marked_until;
                    return Some(live);
                }
            } else if !self.tick.is_multiple_of(SCAN_TICKS) {
                return Some(live);
            }
        } else if previous.is_none() && !self.tick.is_multiple_of(SCAN_TICKS) {
            return None;
        }
        let anchor = match posture {
            KnoxPosture::Follow => pilot,
            KnoxPosture::Suppress if d.squad_ordered => {
                d.zone_pos(d.ordered_objective).unwrap_or(frame.position)
            }
            _ => frame.position,
        };
        let frames = d.bot_frames.iter().map(|b| CombatHitTarget::FrameLimb {
            frame_id: b.frame_id,
            socket: LimbSocket::Core,
        });
        let soldiers = (0..d.infantry.len()).map(CombatHitTarget::Infantry);
        let mut choices = Vec::new();
        for id in frames.chain(soldiers) {
            let Some(contact) = self.hostile_contact(id) else {
                continue;
            };
            if eye.distance_squared(contact.point) > KNOX_FIRE_RANGE * KNOX_FIRE_RANGE {
                continue;
            }
            let retained = previous.is_some_and(|c| c.id == id);
            let distance = anchor.distance_squared(contact.point) * if retained { 0.7 } else { 1. };
            choices.push((
                matches!(id, CombatHitTarget::Infantry(_)),
                distance,
                contact,
            ));
        }
        // Stable ordering breaks equal scores in authored roster order.
        choices.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
        choices
            .into_iter()
            .map(|(_, _, c)| c)
            .find(|c| self.sees_contact(eye, Some(frame.id), *c))
    }

    pub(super) fn fire_knox_weapon(&mut self, index: usize, pilot: Vec3) {
        let frame = self.frames[index];
        let combat = &self.frame_combats[index];
        let Some(target) = self.knox.contact else {
            return;
        };
        let Some(wpn) = combat.primary_weapon else {
            return;
        };
        if self.knox_fire_cooldown > 0.
            || self.stagger(frame.id) > 0.
            || combat.limb(LimbSocket::RightArm).severed
        {
            return;
        }
        let muzzle = combat.right_arm_pose.wrist;
        let delta = target.point - muzzle;
        let distance = delta.length();
        if distance <= 1. || distance > KNOX_FIRE_RANGE {
            return;
        }
        let dir = delta / distance;
        let (forward, _) = yaw_basis(frame.yaw);
        if forward.dot(delta.with_y(0.).normalize_or(forward)) < 0.8 {
            return;
        }
        let (hit_dist, hit) =
            self.raycast_combat_targets(muzzle, dir, distance + 0.1, Some(frame.id));
        if !target.matches(hit)
            || ray_aabb_toi(
                muzzle,
                dir,
                pilot - Vec3::new(0.42, 0., 0.42),
                pilot + Vec3::new(0.42, 1.8, 0.42),
                hit_dist,
            )
            .is_some()
        {
            return;
        }
        let spec = self.frame_tuning.weapon_spec(wpn);
        self.knox_fire_cooldown = spec.fire_interval.max(KNOX_MIN_FIRE_INTERVAL);
        let damage = spec.damage * KNOX_DAMAGE_MULTIPLIER;
        let hit_target = self.apply_ranged_hit(hit, damage, muzzle, None);
        self.push_tracer(
            muzzle,
            muzzle + dir * hit_dist,
            hit_target,
            frame_weapon_tracer(wpn),
        );
    }
}
