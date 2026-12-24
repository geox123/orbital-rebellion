//! Return fire against riflemen who actually fired on the column.
use super::*;
use crate::skirmish::{CaptureZoneState, RifleContact};

fn threatens_column(
    contact: RifleContact,
    pos: Vec3,
    objective: CapturePointId,
    screen: Option<&CaptureZoneState>,
) -> bool {
    let distance_sq = pos.distance_squared(contact.victim);
    if contact.objective == objective {
        distance_sq <= 30. * 30.
    } else {
        distance_sq <= 16. * 16. && screen.is_some_and(|zone| zone.contains(contact.muzzle))
    }
}

impl HeadlessSimulation {
    fn rifle_in_sight(&self, frame: u32, from: Vec3, to: Vec3, target: usize) -> Option<Vec3> {
        let delta = to - from;
        if self.active_frame().is_none() && self.skirmish.as_ref().is_some_and(|d| !d.pilot_downed)
        {
            let feet = self.snapshot().position;
            if ray_aabb_toi(
                from,
                delta,
                feet - Vec3::new(0.42, 0., 0.42),
                feet + Vec3::new(0.42, 1.8, 0.42),
                1.,
            )
            .is_some()
            {
                return None;
            }
        }
        let dir = delta.try_normalize()?;
        let (distance, hit) = self.raycast_combat_targets(from, dir, delta.length(), Some(frame));
        if !matches!(hit, Some(CombatHitTarget::Infantry(i)) if i==target)
            || self.legs_block_shot(from, to)
        {
            return None;
        }
        Some(from + dir * distance)
    }

    pub(super) fn cover_rifles(
        &mut self,
        index: usize,
        shooter: usize,
        weapon: FrameWeaponKind,
    ) -> bool {
        let d = self.skirmish.as_ref().unwrap();
        let bot = &d.bot_frames[index];
        let Some(start) = bot.covering_move(d.ai_tick_counter) else {
            return false;
        };
        if bot.coordination.busy() || bot.evasion.maneuvering() {
            return false;
        }
        let id = bot.frame_id;
        let side = bot.faction;
        let pos = self.frames[shooter].position;
        let escort = bot.escort.active();
        let forward = yaw_basis(self.frames[shooter].yaw).0;
        // During a flank the Mill overwatch can protect the adjacent
        // column too, but only from shooters on the contested point.
        let screen = d.zones.iter().find(|zone| {
            zone.id == bot.objective
                && d.infantry.iter().any(|b| {
                    b.flank.is_some()
                        && b.snap.alive
                        && b.snap.faction == side
                        && b.snap.objective == bot.objective
                })
        });
        // Allow a short reaction time, then lose contact if the shooter
        // moves away from the muzzle flash or stops firing.
        let mut reports = Vec::new();
        for (idx, inf) in d.infantry.iter().enumerate() {
            let Some(contact) = inf.rifle_contact else {
                continue;
            };
            if !inf.snap.alive
                || inf.snap.faction == side
                || !threatens_column(contact, pos, bot.objective, screen)
                || contact.tick <= start
                || !(8..=90).contains(&d.ai_tick_counter.saturating_sub(contact.tick))
                || pos.distance_squared(contact.muzzle) > RANGE * RANGE
            {
                continue;
            }
            let aim = inf.snap.position + Vec3::Y * 1.15;
            if aim.distance_squared(contact.muzzle) > 8. * 8.
                || pos.distance_squared(aim) > RANGE * RANGE
                || (escort
                    && forward.dot((aim - pos).with_y(0.).normalize_or_zero())
                        < std::f32::consts::FRAC_1_SQRT_2)
            {
                continue;
            }
            reports.push((idx, aim, inf.snap.health, contact.tick));
        }
        // Concentrate fire on exposed, wounded riflemen. For comparable
        // threats take the most recent report first.
        reports
            .sort_unstable_by(|a, b| a.2.total_cmp(&b.2).then(b.3.cmp(&a.3)).then(a.0.cmp(&b.0)));
        for (target, aim, _, _) in reports {
            if self
                .rifle_in_sight(id, pos + 5. * Vec3::Y, aim, target)
                .is_none()
            {
                continue;
            }
            if escort {
                self.step_frame_ik(shooter, aim, FIXED_DT);
            } else {
                self.aim_bot_at(shooter, aim, FIXED_DT);
            }
            let muzzle = self.frame_combats[shooter].right_arm_pose.wrist;
            let Some(impact) = self.rifle_in_sight(id, muzzle, aim, target) else {
                continue;
            };
            let damage = self.frame_tuning.weapon_spec(weapon).damage * 0.25;
            self.apply_ranged_hit(
                Some(CombatHitTarget::Infantry(target)),
                damage,
                muzzle,
                Some(side),
            );
            self.push_tracer(muzzle, impact, true, frame_weapon_tracer(weapon));
            return true;
        }
        false
    }
}

#[test]
fn covering_an_adjacent_row_requires_a_nearby_victim_and_fire_from_the_flank_objective() {
    let mill = CaptureZoneState {
        id: CapturePointId::B,
        title: "Foundry Mill".into(),
        position: Vec3::ZERO,
        radius: 20.,
        control: 1.,
        owner: Some(Faction::ContinentalMilitia),
    };
    let pos = Vec3::X * 32.;
    let mut contact = RifleContact {
        tick: 100,
        muzzle: Vec3::X * 18.,
        victim: pos + Vec3::Z * 15.,
        objective: CapturePointId::C,
    };
    assert!(!threatens_column(contact, pos, mill.id, None));
    assert!(threatens_column(contact, pos, mill.id, Some(&mill)));
    contact.muzzle = Vec3::X * 21.;
    assert!(!threatens_column(contact, pos, mill.id, Some(&mill)));
    contact.muzzle = Vec3::X * 18.;
    contact.victim = pos + Vec3::Z * 17.;
    assert!(!threatens_column(contact, pos, mill.id, Some(&mill)));
    contact.objective = mill.id;
    assert!(threatens_column(contact, pos, mill.id, None));
    contact.victim = pos + Vec3::Z * 31.;
    assert!(!threatens_column(contact, pos, mill.id, Some(&mill)));
}
