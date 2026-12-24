//! Knox must distinguish the opposing roster from friendlies and mission actors.
use Faction::{ContinentalMilitia as Militia, OrbitalCrown as Crown};
use FrameModelKind::{Arbalest, Minuteman, Vanguard};
use SpawnerUnitKind::{Frame, Infantry};
use glam::{Quat, Vec3, vec3};
use orbital_rebellion_engine::{
    ChassisPowerState, ColliderSpec, FIXED_DT, Faction, FrameModelKind, HeadlessSimulation,
    KnoxCoreState, KnoxEvent, KnoxPosture, LanternCoreId, LimbSocket, PilotInput, PilotTuning,
    SceneCollider, SectorScene, SkirmishConfig, SpawnerUnitKind, TacticalCommand, UnitSpawner,
};

fn unit(faction: Faction, unit: SpawnerUnitKind, x: f32, z: f32) -> UnitSpawner {
    UnitSpawner {
        name: format!("{faction:?} {unit:?}"),
        faction,
        unit,
        position: vec3(x, 0.05, z),
        yaw: 0.,
    }
}

fn block(name: &str, center: Vec3, half_extents: Vec3) -> SceneCollider {
    SceneCollider {
        name: name.into(),
        spec: ColliderSpec::Cuboid {
            center,
            rotation: Quat::IDENTITY,
            half_extents,
        },
    }
}

fn eject(faction: Faction, unit_spawners: Vec<UnitSpawner>, wall: bool) -> HeadlessSimulation {
    let mut colliders = vec![block("Floor", vec3(0., -0.5, 0.), vec3(60., 0.5, 60.))];
    if wall {
        colliders.push(block("Wall", vec3(0., 4., -12.), vec3(4., 4., 0.3)));
    }
    // No capture zones, so each spawner stays on its firing lane.
    let scene = SectorScene {
        meshes: vec![],
        colliders,
        unit_spawners,
        grapple_anchors: vec![],
        target_dummies: vec![],
        weapon_pickups: vec![],
        frame_weapon_pickups: vec![],
        frame_spawns: vec![],
        capture_zones: vec![],
        foliage_trees: vec![],
        pilot_spawn: vec3(1.8, 0.05, 0.),
        pilot_spawn_yaw: 0.,
        has_pilot_spawn: true,
    };
    let tuning =
        PilotTuning::from_ron_str(include_str!("../../../assets/tuning/pilot.ron")).unwrap();
    let mut sim = HeadlessSimulation::new(&scene, tuning);
    sim.enable_skirmish(
        &scene,
        SkirmishConfig {
            pilot_faction: faction,
            ..Default::default()
        },
    );
    // Use the same Chassis on both sides to catch affiliation by model.
    let id = sim.spawn_frame(Minuteman, vec3(0., 0.05, 0.), 0.);
    sim.step(
        PilotInput {
            interact: true,
            ..Default::default()
        },
        FIXED_DT,
    );
    assert_eq!(sim.active_frame().unwrap().id, id);
    sim.step(
        PilotInput {
            eject: true,
            ..Default::default()
        },
        FIXED_DT,
    );
    assert!(matches!(sim.knox_snapshot().state,
        KnoxCoreState::AutonomousFrame { frame_id, .. } if frame_id == id));
    sim
}

fn order(sim: &mut HeadlessSimulation, posture: KnoxPosture) {
    sim.step(
        PilotInput {
            knox_posture: Some(posture),
            ..Default::default()
        },
        FIXED_DT,
    );
    for _ in 0..120 {
        sim.step(PilotInput::default(), FIXED_DT);
    }
    assert_eq!(sim.knox_snapshot().posture, posture);
}

fn armor(sim: &HeadlessSimulation, id: u32) -> f32 {
    sim.frame_combat_snapshot(id)
        .unwrap()
        .limb(LimbSocket::Core)
        .durability
}

#[test]
fn hold_prioritizes_an_opposing_frame_then_switches_to_nearer_infantry() {
    for (pilot, enemy) in [(Militia, Crown), (Crown, Militia)] {
        let mut sim = eject(
            pilot,
            vec![
                unit(enemy, Frame(Vanguard), 0., -28.),
                unit(enemy, Infantry, 8., -16.),
            ],
            false,
        );
        let target = sim.bot_frames_snapshot()[0].0;
        let initial = armor(&sim, target);
        order(&mut sim, KnoxPosture::Hold);
        assert!(armor(&sim, target) < initial);
        let soldier = sim.skirmish_snapshot().unwrap().infantry.remove(0);
        assert_eq!(soldier.health, soldier.max_health);
        sim.damage_frame(target, 5000.);
        order(&mut sim, KnoxPosture::Hold);
        assert!(sim.skirmish_snapshot().unwrap().infantry[0].health < soldier.health);
    }
}

#[test]
fn a_marked_soldier_takes_priority_over_a_visible_frame() {
    let mut sim = eject(
        Militia,
        vec![
            unit(Crown, Frame(Vanguard), 0., -28.),
            unit(Crown, Infantry, 8., -16.),
        ],
        false,
    );
    let enemy = sim.bot_frames_snapshot()[0].0;
    let initial = armor(&sim, enemy);
    sim.set_pilot_pose(vec3(8., 0.05, 0.), 0., 0.);
    assert!(sim.mark_knox_target());
    assert!(sim.knox_snapshot().priority_target);
    assert_eq!(sim.knox_snapshot().posture, KnoxPosture::Suppress);

    for _ in 0..120 {
        sim.step(PilotInput::default(), FIXED_DT);
        let soldier = sim.skirmish_snapshot().unwrap().infantry.remove(0);
        assert_eq!(armor(&sim, enemy), initial, "Knox fired on the Frame first");
        if soldier.health < soldier.max_health {
            return;
        }
    }
    panic!("Knox did not engage the marked soldier");
}

#[test]
fn a_mark_requires_an_autonomous_partner_and_a_clear_hostile_sightline() {
    let mut sim = eject(
        Militia,
        vec![
            unit(Crown, Infantry, -8., -22.),
            unit(Crown, Infantry, 0., -22.),
            unit(Crown, Infantry, 8., -22.),
            unit(Militia, Infantry, 8., -10.),
        ],
        true,
    );
    // Parallel sightlines to the visible, walled and friendly-blocked lanes.
    sim.set_pilot_pose(vec3(-8., 0.05, 0.), 0., 0.);
    assert!(sim.mark_knox_target());
    let before = sim.knox_snapshot().target_pos.unwrap();
    for x in [0., 8.] {
        sim.set_pilot_pose(vec3(x, 0.05, 0.), 0., 0.);
        assert!(!sim.mark_knox_target());
        assert_eq!(sim.knox_snapshot().target_pos, Some(before));
        assert!(sim.knox_snapshot().priority_target);
    }
    sim.issue_tactical_command(TacticalCommand::OrderPartnerPosture(KnoxPosture::Hold));
    assert_eq!(sim.knox_snapshot().posture, KnoxPosture::Hold);
    assert!(!sim.knox_snapshot().priority_target);

    let KnoxCoreState::AutonomousFrame { frame_id, .. } = sim.knox_snapshot().state else {
        panic!("expected autonomous Knox");
    };
    sim.damage_frame(frame_id, 5000.);
    sim.set_pilot_pose(vec3(-8., 0.05, 0.), 0., 0.);
    assert!(!sim.mark_knox_target());
}

#[test]
fn a_fatal_opposing_volley_returns_the_autonomous_core_on_the_same_tick() {
    let mut sim = eject(Militia, vec![unit(Crown, Frame(Arbalest), 0., -24.)], false);
    let KnoxCoreState::AutonomousFrame { frame_id, core, .. } = sim.knox_snapshot().state else {
        panic!("expected autonomous Knox");
    };
    sim.issue_tactical_command(TacticalCommand::OrderPartnerPosture(KnoxPosture::Hold));
    sim.damage_frame(frame_id, armor(&sim, frame_id) - 1.);
    assert!(!sim.frame_combat_snapshot(frame_id).unwrap().downed);
    assert!(!sim.snapshot().has_lantern_core);

    for _ in 0..180 {
        sim.step(PilotInput::default(), FIXED_DT);
        if sim.frame_combat_snapshot(frame_id).unwrap().downed {
            assert!(sim.snapshot().has_lantern_core);
            assert_eq!(
                sim.knox_snapshot().state,
                KnoxCoreState::CarriedByPilot { core }
            );
            assert!(
                sim.drain_knox_events()
                    .contains(&KnoxEvent::CoreAutoRecalled {
                        core,
                        destroyed_frame_id: frame_id,
                    })
            );
            return;
        }
    }
    panic!("The opposing Frame never downed Knox");
}

#[test]
fn guard_takes_a_visible_alternative_when_the_frame_is_behind_cover() {
    let mut sim = eject(
        Militia,
        vec![
            unit(Crown, Frame(Vanguard), 0., -24.),
            unit(Crown, Infantry, 18., -22.),
        ],
        true,
    );
    let target = sim.bot_frames_snapshot()[0].0;
    let initial = armor(&sim, target);
    order(&mut sim, KnoxPosture::Guard);
    assert_eq!(armor(&sim, target), initial);
    let soldier = sim.skirmish_snapshot().unwrap().infantry.remove(0);
    assert!(soldier.health < soldier.max_health);
}

#[test]
fn hold_waits_for_a_friendly_frame_to_clear_the_lane() {
    let mut sim = eject(
        Militia,
        vec![
            unit(Crown, Frame(Vanguard), 0., -28.),
            unit(Militia, Frame(Minuteman), 0.5, -16.),
        ],
        false,
    );
    let bots = sim.bot_frames_snapshot();
    let (enemy, ally) = (bots[0].0, bots[1].0);
    // Disable the allied weapon so only Knox can damage the enemy.
    sim.damage_frame_limb(ally, LimbSocket::RightArm, 5000.);
    let initial = armor(&sim, enemy);
    order(&mut sim, KnoxPosture::Hold);
    assert_eq!(armor(&sim, enemy), initial);
    sim.set_frame_pose(ally, vec3(14., 0.05, -16.), 0.);
    order(&mut sim, KnoxPosture::Hold);
    assert!(armor(&sim, enemy) < initial);
}

#[test]
fn embark_holds_fire_until_suppress_is_ordered() {
    let mut sim = eject(Militia, vec![unit(Crown, Frame(Vanguard), 0., -26.)], false);
    let enemy = sim.bot_frames_snapshot()[0].0;
    let initial = armor(&sim, enemy);
    order(&mut sim, KnoxPosture::Embark);
    assert_eq!(armor(&sim, enemy), initial);
    order(&mut sim, KnoxPosture::Suppress);
    assert!(armor(&sim, enemy) < initial);
}

#[test]
fn autonomous_fire_stops_outside_range_and_in_host_managed_matches() {
    let mut sim = eject(Militia, vec![unit(Crown, Frame(Vanguard), 0., -50.)], false);
    let enemy = sim.bot_frames_snapshot()[0].0;
    let initial = armor(&sim, enemy);
    order(&mut sim, KnoxPosture::Hold);
    assert_eq!(armor(&sim, enemy), initial);
    sim.set_frame_pose(enemy, vec3(0., 0.05, -26.), 0.);
    order(&mut sim, KnoxPosture::Hold);
    let damaged = armor(&sim, enemy);
    assert!(damaged < initial);
    sim.set_extra_pilots(&[]);
    order(&mut sim, KnoxPosture::Hold);
    assert_eq!(armor(&sim, enemy), damaged);
}

#[test]
fn friendly_units_and_a_separately_registered_sentry_are_off_limits() {
    let mut sim = eject(
        Militia,
        vec![
            unit(Militia, Frame(Minuteman), -10., -16.),
            unit(Militia, Infantry, 12., -12.),
        ],
        false,
    );
    let sentry = sim.spawn_frame(Arbalest, vec3(0., 0.05, -20.), 0.);
    sim.set_frame_power(
        sentry,
        ChassisPowerState::Powered {
            core: LanternCoreId(900),
        },
    );
    sim.set_frame_owner_faction(sentry, Some(Crown));
    order(&mut sim, KnoxPosture::Suppress);
    assert!(sim.knox_snapshot().target_pos.is_none());
    assert!(sim.drain_frame_combat_events().is_empty());
    let soldier = sim.skirmish_snapshot().unwrap().infantry.remove(0);
    assert_eq!(soldier.health, soldier.max_health);
}
