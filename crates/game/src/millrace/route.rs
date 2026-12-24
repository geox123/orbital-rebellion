//! The recorded sortie and the reachability test share one set of controls.
use super::{Mission, Stage};
use glam::{Vec3, vec3};
use orbital_rebellion_engine::{
    FrameModelKind, HeadlessSimulation, LimbSocket, PilotInput, limb_local_bounds,
};

/// Read the current sightline and steer using the same controls as a Pilot.
pub(crate) fn route(mission: &Mission, sim: &HeadlessSimulation) -> PilotInput {
    let mut input = PilotInput::default();
    if mission.stage == Stage::Board {
        // Leave the boarding prompt on screen for three quarters of a second.
        input.interact =
            mission.ticks >= 45 && sim.nearby_frame().is_some_and(|f| f.id == mission.sapper);
        return input;
    }
    let Some(frame) = sim.active_frame() else {
        return input;
    };
    let p = frame.position;
    let pilot = sim.snapshot();
    let counter = (mission.stage == Stage::Hold)
        .then(|| sim.nearest_assault_frame(orbital_rebellion_engine::CapturePointId::B))
        .flatten();
    // Stay in the creek beside the north truss. Clear the stone wall
    // before turning in toward the mill, south of the balcony.
    let destination = match mission.stage {
        Stage::Breach if p.x < -18. => vec3(p.x + 6., 0., -8.5),
        Stage::Breach => vec3(0., 0., -1.),
        Stage::Duel => vec3(8., 0., -2.),
        Stage::Hold => p,
        _ => return input,
    };
    let delta = (destination - p).with_y(0.);
    let distance = delta.length();
    let advancing = distance > 0.35;
    let (direction, pitch) = if advancing {
        (delta, -0.14)
    } else {
        let target = match mission.stage {
            Stage::Breach => vec3(0., 6., -12.),
            Stage::Hold => counter.map_or_else(
                || mission.crew_focus() + Vec3::Y * 3.2,
                |enemy| enemy.position + Vec3::Y * 4.35,
            ),
            _ => {
                let (core, _) = limb_local_bounds(FrameModelKind::Arbalest, LimbSocket::Core);
                mission.sentry.position(sim) + Vec3::Y * core.y
            }
        };
        // The shoulder camera is offset and can retract near a wall.
        let Some(camera) =
            sim.compute_frame_camera(frame.id, pilot.yaw, pilot.pitch, pilot.camera_mode)
        else {
            return input;
        };
        let aim = (target - camera.position).normalize_or_zero();
        (aim, aim.y.asin())
    };
    let yaw_error = pilot.yaw - (-direction.x).atan2(-direction.z);
    let yaw_error = yaw_error.sin().atan2(yaw_error.cos());
    let pitch_error = pilot.pitch - pitch;
    let sensitivity = sim.tuning().mouse_sensitivity;
    let turn = |error: f32| (error * 0.32).clamp(-0.052, 0.052) / sensitivity;
    input.look_delta_x = turn(yaw_error);
    input.look_delta_y = turn(pitch_error);
    if let Some(enemy) = counter {
        // Track a moving attacker and release the shield to fire.
        input.fire = yaw_error.abs() < 0.04
            && pitch_error.abs() < 0.035
            && pilot.weapon.fire_cooldown <= 0.
            && enemy.position.x < 32.;
    } else if mission.stage == Stage::Hold {
        // Walk alongside the crew without leaving B. Keep the reticle
        // above them, with the bridge entrance visible in the distance.
        if yaw_error.abs() < 0.15
            && mission.hold_ticks > 120
            && p.x > -9.
            && (mission.crew_focus() - p).with_y(0.).length() > 9.
        {
            input.move_forward = 0.5;
        }
    } else if advancing {
        if yaw_error.abs() < 0.25 {
            input.move_forward = 1.;
            input.sprint = distance > 5. && frame.dash_cooldown <= 0.;
        }
    } else {
        input.fire = yaw_error.abs() < 0.004
            && pitch_error.abs() < 0.004
            && pilot.weapon.fire_cooldown <= 0.;
    }
    input.shield_block = (mission.stage == Stage::Duel || counter.is_some()) && !input.fire;
    input
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::millrace::{DEADLINE, HOLD, is_bay, prepare, start};
    use orbital_rebellion_engine::{
        DualScaleNavMaps, FIXED_DT, FrameTuning, FrameVariantCatalog, PilotTuning, SectorScene,
        WeaponCatalog,
    };
    use std::path::Path;

    pub(in crate::millrace) fn fresh() -> (HeadlessSimulation, Mission) {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let mut scene = SectorScene::load_glb(assets.join("scenes/concord_valley.glb")).unwrap();
        prepare(&mut scene).unwrap();
        let nav = DualScaleNavMaps::load_files(
            assets.join("nav/concord_valley_pilot.nav"),
            assets.join("nav/concord_valley_frame.nav"),
        )
        .unwrap();
        let mut sim = HeadlessSimulation::with_all_catalogs(
            &scene,
            PilotTuning::load_ron(assets.join("tuning/pilot.ron")).unwrap(),
            WeaponCatalog::load_ron(assets.join("tuning/weapons.ron")).unwrap(),
            FrameTuning::load_ron(assets.join("tuning/frame.ron")).unwrap(),
            FrameVariantCatalog::load_ron(assets.join("tuning/frame_variants.ron")).unwrap(),
        )
        .with_nav_maps(nav);
        let mission = start(&mut sim, &scene).unwrap();
        (sim, mission)
    }

    #[test]
    fn a_friendly_capture_cannot_replace_the_pilot_and_the_timeout_is_final() {
        let (mut sim, mut mission) = fresh();
        for _ in 0..900 {
            sim.step(PilotInput::default(), FIXED_DT);
            mission.step(&mut sim);
        }
        assert_eq!(mission.stage, Stage::Board);
        assert_eq!(mission.completed, 0);
        assert!(sim.broken_cover().is_empty());
        mission.ticks = DEADLINE - 1;
        mission.step(&mut sim);
        assert_eq!(mission.stage, Stage::Lost);
        assert!(mission.failure.unwrap().contains("Time"));
        mission.step(&mut sim);
        assert_eq!(mission.ticks, DEADLINE);
    }

    #[test]
    fn losing_the_designated_sapper_ends_this_run_only() {
        let (mut sim, mut mission) = fresh();
        sim.damage_frame(mission.sapper, 5000.);
        mission.step(&mut sim);
        assert_eq!(mission.stage, Stage::Lost);
        assert_eq!(mission.hull, 0.);
        let (sim, mission) = fresh();
        assert_eq!(mission.stage, Stage::Board);
        assert_eq!(mission.ticks, 0);
        assert_eq!(mission.hull, 1.);
        assert!(mission.failure.is_none() && sim.broken_cover().is_empty());
        assert_eq!(sim.nearby_frame().unwrap().id, mission.sapper);
    }

    #[test]
    fn the_crew_wait_for_cover_when_the_sapper_leaves_the_mill() {
        let (mut sim, mut mission) = fresh();
        for _ in 0..1800 {
            let input = route(&mission, &sim);
            sim.step(input, FIXED_DT);
            mission.step(&mut sim);
            if mission.hold_ticks == 120 {
                break;
            }
        }
        let crew = mission.crew();
        assert_eq!(mission.hold_ticks, 120);
        assert!(crew.iter().all(Option::is_some));
        let hero = sim.active_frame().unwrap();
        sim.set_frame_pose(mission.sapper, vec3(-60., 0.25, -5.5), hero.yaw);
        mission.step(&mut sim);
        assert_eq!(crew, mission.crew());
        sim.set_frame_pose(mission.sapper, hero.position, hero.yaw);
        mission.step(&mut sim);
        assert_eq!(mission.hold_ticks, 121);
        sim.step(
            PilotInput {
                eject: true,
                ..Default::default()
            },
            FIXED_DT,
        );
        mission.step(&mut sim);
        assert_eq!(mission.hold_ticks, 121);
    }

    #[test]
    fn a_counterattack_pins_the_crew_until_the_pilot_fights_back() {
        let (mut sim, mut mission) = fresh();
        let mut defending = 0;
        let mut pinned = 0;
        let mut hull_before = 0.;
        for _ in 0..3600 {
            let mut input = route(&mission, &sim);
            let hold = mission.hold_ticks;
            if mission.stage == Stage::Hold && defending < 6 * 60 {
                if defending == 0 {
                    hull_before = mission.hull;
                }
                input.fire = false;
                input.shield_block = true;
                defending += 1;
            }
            sim.step(input, FIXED_DT);
            mission.step(&mut sim);
            if mission.stage == Stage::Hold {
                let sk = sim.skirmish_snapshot().unwrap();
                let orders = mission.orders(&sim, &sk);
                if orders.title == "CLEAR THE MILL  [B]" {
                    assert!(orders.counterattack.is_some());
                    assert!(orders.progress.is_some_and(|(label, _)| label == "PAUSED"));
                    assert_eq!(mission.hold_ticks, hold);
                    pinned += 1;
                }
            }
            if mission.finished() {
                break;
            }
        }
        assert!(pinned > 60, "only pinned for {pinned} ticks");
        assert!(mission.hull < hull_before);
        assert_eq!(mission.stage, Stage::Won);
    }

    #[test]
    fn recorded_controls_complete_the_live_sortie() {
        let (mut sim, mut mission) = fresh();
        let mut stages = vec![mission.stage];
        for _ in 0..DEADLINE {
            let mut input = route(&mission, &sim);
            mission.filter_input(&sim, &mut input);
            sim.step(input, FIXED_DT);
            mission.step(&mut sim);
            if input.fire || stages.last() != Some(&mission.stage) {
                eprintln!(
                    "tick {} {:?} at {:.2?} fire {}",
                    mission.ticks,
                    mission.stage,
                    sim.snapshot().position,
                    input.fire,
                );
            }
            if stages.last() != Some(&mission.stage) {
                if mission.stage == Stage::Duel {
                    assert!(input.fire, "The breach must come from the cannon");
                }
                stages.push(mission.stage);
            }
            if mission.finished() {
                break;
            }
        }
        assert_eq!(
            stages,
            [
                Stage::Board,
                Stage::Breach,
                Stage::Duel,
                Stage::Hold,
                Stage::Won
            ],
            "tick {} at {:?}, reason {:?}",
            mission.ticks,
            sim.snapshot().position,
            mission.failure,
        );
        assert!(mission.ticks < DEADLINE);
        assert_eq!(mission.hold_ticks, HOLD);
        assert!(
            mission
                .crew()
                .iter()
                .all(|p| p.is_some_and(|(feet, _)| feet.x <= -23.95))
        );
        assert_eq!(mission.completed, 4);
        assert!(matches!(
            sim.knox_snapshot().state,
            orbital_rebellion_engine::KnoxCoreState::PilotedByPlayer { frame_id, .. }
                if frame_id == mission.sapper
        ));
        assert!(mission.sentry.neutralized(&sim));
        assert!(sim.broken_cover().iter().any(|c| is_bay(&c.name)));
        assert!(
            !sim.broken_cover()
                .iter()
                .any(|c| c.name.starts_with("Bridge"))
        );
    }
}
