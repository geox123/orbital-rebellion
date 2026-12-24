//! A single Crown gun overlooking the western approach to the carrier.
//! Keep its fire control local to this mission and its armor in the simulation.
use glam::Vec3;
use orbital_rebellion_engine::{
    ChassisPowerState, Faction, FrameModelKind, HeadlessSimulation, LanternCoreId, LimbSocket,
    WeaponKind, limb_local_bounds, sim::CombatHitTarget,
};
use std::f32::consts::FRAC_PI_2;

const POST: Vec3 = Vec3::new(32., 0., -4.);
const RANGE: f32 = 42.;
// At 60 Hz the last half-second of the two-second warning is a dodge window.
const TRACK: u16 = 90;
const FIRE: u16 = 120;
const RECOVER: u16 = 60;

#[derive(Debug)]
pub(super) struct Sentry {
    id: u32,
    charge: u16,
    cooldown: u16,
    direction: Vec3,
}

impl Sentry {
    pub(super) fn deploy(sim: &mut HeadlessSimulation) -> Self {
        let ground = sim.ground_below(POST + Vec3::Y * 4., 8.).unwrap_or(0.);
        let position = POST.with_y(ground + 0.04);
        let id = sim.spawn_frame(FrameModelKind::Arbalest, position, FRAC_PI_2);
        sim.set_frame_power(
            id,
            ChassisPowerState::Powered {
                core: LanternCoreId(100 + id),
            },
        );
        sim.set_frame_owner_faction(id, Some(Faction::OrbitalCrown));
        sim.set_frame_aim_yaw(id, FRAC_PI_2);
        Self {
            id,
            charge: 0,
            cooldown: 0,
            direction: Vec3::NEG_X,
        }
    }

    pub(super) fn position(&self, sim: &HeadlessSimulation) -> Vec3 {
        sim.frame_combat_snapshot(self.id)
            .map_or(POST, |f| f.position)
    }

    pub(super) fn neutralized(&self, sim: &HeadlessSimulation) -> bool {
        !matches!(
            sim.frame_primary_weapon_info(self.id),
            Some((Some(_), _, false))
        )
    }

    pub(super) fn health(&self, sim: &HeadlessSimulation) -> f32 {
        sim.frame_combat_snapshot(self.id).map_or(0., |f| {
            let core = f.limb(LimbSocket::Core);
            (core.durability / core.max_durability.max(1.)).clamp(0., 1.)
        })
    }

    pub(super) fn lock(&self) -> f32 {
        f32::from(self.charge) / f32::from(FIRE)
    }

    pub(super) fn tick(&mut self, sim: &mut HeadlessSimulation, sapper: u32) {
        if self.cooldown > 0 {
            self.cooldown -= 1;
            return;
        }
        let post = self.position(sim);
        let Some(target) = sim
            .active_frame()
            .filter(|f| f.id == sapper && f.position.distance_squared(post) <= RANGE * RANGE)
        else {
            self.charge = 0;
            return;
        };
        let tracking = self.charge < TRACK;
        if tracking && !self.neutralized(sim) {
            let offset = post - target.position;
            sim.set_frame_aim_yaw(self.id, offset.x.atan2(offset.z));
        }
        let Some((Some(weapon), muzzle, false)) = sim.frame_primary_weapon_info(self.id) else {
            self.charge = 0;
            return;
        };
        if tracking {
            let center = limb_local_bounds(target.kind, LimbSocket::Core).0;
            self.direction = (target.position + center - muzzle).normalize_or(Vec3::NEG_X);
        }
        self.charge += 1;
        if !tracking && self.charge < FIRE {
            return;
        }
        // Check the first obstruction while tracking, then trace the committed
        // shot again at release. A dash can leave the ray pointing at empty air.
        let (distance, hit) =
            sim.raycast_combat_targets_pub(muzzle, self.direction, RANGE, Some(self.id));
        let on_target = matches!(
            hit,
            Some(CombatHitTarget::FrameLimb { frame_id, .. }) if frame_id == sapper
        );
        if tracking {
            if !on_target {
                self.charge = 0;
            }
            return;
        }
        self.charge = 0;
        self.cooldown = RECOVER;
        if on_target {
            let damage = sim.frame_tuning().weapon_spec(weapon).damage * 0.35;
            sim.apply_combat_hit_pub(hit, damage);
        }
        sim.push_tracer(
            muzzle,
            muzzle + self.direction * distance,
            on_target,
            WeaponKind::PilotRailMusket,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use orbital_rebellion_engine::{
        FIXED_DT, PilotInput, PilotTuning, SectorScene, SkirmishConfig,
    };
    use std::path::Path;

    fn field() -> (HeadlessSimulation, Sentry, u32) {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let mut scene = SectorScene::load_glb(assets.join("scenes/concord_valley.glb")).unwrap();
        scene.unit_spawners.clear();
        scene.frame_spawns.clear();
        scene.pilot_spawn = Vec3::new(0., 0.25, -4.);
        let tuning = PilotTuning::load_ron(assets.join("tuning/pilot.ron")).unwrap();
        let mut sim = HeadlessSimulation::new(&scene, tuning);
        sim.enable_skirmish(&scene, SkirmishConfig::default());
        let sapper = sim.spawn_frame(
            FrameModelKind::IronwallSapper,
            Vec3::new(2., 0.25, -4.),
            -FRAC_PI_2,
        );
        let sentry = Sentry::deploy(&mut sim);
        sim.step(
            PilotInput {
                interact: true,
                ..Default::default()
            },
            FIXED_DT,
        );
        assert_eq!(sim.active_frame().unwrap().id, sapper);
        (sim, sentry, sapper)
    }

    #[test]
    fn only_a_boarded_sapper_in_clear_view_draws_fire() {
        let (mut sim, mut sentry, sapper) = field();
        assert_eq!(
            sim.frame_owner_faction(sentry.id),
            Some(Faction::OrbitalCrown)
        );
        sentry.tick(&mut sim, sapper);
        assert!(sentry.lock() > 0.);
        // Behind the north mill wall, then out of range on the western road.
        for pos in [Vec3::new(-3., 0.2, -14.5), Vec3::new(-22., 0.2, -4.)] {
            sim.set_frame_pose(sapper, pos, -FRAC_PI_2);
            for _ in 0..FIRE {
                sentry.tick(&mut sim, sapper);
            }
            assert_eq!(sentry.lock(), 0.);
        }
        sim.set_frame_pose(sapper, Vec3::new(2., 0.25, -4.), -FRAC_PI_2);
        sim.step(
            PilotInput {
                eject: true,
                ..Default::default()
            },
            FIXED_DT,
        );
        for _ in 0..FIRE {
            sentry.tick(&mut sim, sapper);
        }
        assert!(sim.active_frame().is_none());
        assert_eq!(sentry.lock(), 0.);
        assert!(sim.active_tracers().is_empty());
    }

    #[test]
    fn timing_shield_and_a_late_sidestep_change_the_result() {
        let (mut sim, mut sentry, sapper) = field();
        let initial = sim.active_frame().unwrap().hull;
        for _ in 1..FIRE {
            sentry.tick(&mut sim, sapper);
        }
        assert_eq!(sim.active_frame().unwrap().hull, initial);
        sentry.tick(&mut sim, sapper);
        let first = sim.active_frame().unwrap().hull;
        assert!((initial - first - 54.25).abs() < 0.01);
        sim.set_frame_shield_raised(sapper, true);
        for _ in 0..RECOVER + FIRE {
            sentry.tick(&mut sim, sapper);
        }
        let second = sim.active_frame().unwrap().hull;
        assert!((first - second - 54.25 * 0.35).abs() < 0.01);
        for _ in 0..RECOVER + TRACK {
            sentry.tick(&mut sim, sapper);
        }
        assert_eq!(sentry.lock(), 0.75);
        for _ in TRACK..FIRE {
            sim.step(
                PilotInput {
                    move_right: 1.,
                    ..Default::default()
                },
                FIXED_DT,
            );
            sentry.tick(&mut sim, sapper);
        }
        assert_eq!(sim.active_frame().unwrap().hull, second);
        assert!(!sim.active_tracers().last().unwrap().hit_target);
    }

    #[test]
    fn a_frame_crossing_the_locked_ray_stops_the_shot_without_friendly_fire() {
        let (mut sim, mut sentry, sapper) = field();
        let hull = sim.active_frame().unwrap().hull;
        for _ in 0..TRACK {
            sentry.tick(&mut sim, sapper);
        }
        let blocker = sim.spawn_frame(
            FrameModelKind::Vanguard,
            Vec3::new(16., 0.1, -4.5),
            FRAC_PI_2,
        );
        let armor = sim.frame_combat_snapshot(blocker).unwrap().limbs;
        for _ in TRACK..FIRE {
            sentry.tick(&mut sim, sapper);
        }
        assert_eq!(sim.active_frame().unwrap().hull, hull);
        assert_eq!(sim.frame_combat_snapshot(blocker).unwrap().limbs, armor);
        let shot = sim.active_tracers().last().unwrap();
        assert!(!shot.hit_target && shot.end.x > 15.);
    }

    #[test]
    fn exposed_sapper_survives_thirty_seconds_then_auto_ejects() {
        let (mut sim, mut sentry, sapper) = field();
        for _ in 0..30 * 60 {
            sentry.tick(&mut sim, sapper);
        }
        assert_eq!(sim.active_frame().unwrap().id, sapper);
        for _ in 0..2 * 60 {
            sentry.tick(&mut sim, sapper);
        }
        assert!(sim.frame_combat_snapshot(sapper).unwrap().downed);
        assert!(sim.active_frame().is_none());
    }

    #[test]
    fn disarming_or_downing_the_arbalest_cancels_a_committed_shot() {
        for socket in [LimbSocket::RightArm, LimbSocket::Core] {
            let (mut sim, mut sentry, sapper) = field();
            assert_eq!(sentry.health(&sim), 1.);
            for _ in 0..TRACK {
                sentry.tick(&mut sim, sapper);
            }
            assert!(!sentry.neutralized(&sim));
            sim.damage_frame_limb(sentry.id, socket, 2000.);
            assert!(sentry.neutralized(&sim));
            assert_eq!(sentry.health(&sim) == 0., socket == LimbSocket::Core);
            for _ in TRACK..FIRE {
                sentry.tick(&mut sim, sapper);
            }
            assert_eq!(sentry.lock(), 0.);
            assert!(sim.active_tracers().is_empty());
        }
    }
}
