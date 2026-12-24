use super::*;
use crate::scene::{SceneCollider, SpawnerUnitKind, UnitSpawner};
use crate::skirmish::CaptureZoneState;
use glam::vec3;
use std::f32::consts::PI;

fn lane(kind: FrameModelKind, wall: bool) -> HeadlessSimulation {
    let make = |name: &str, center, half_extents| SceneCollider {
        name: name.into(),
        spec: ColliderSpec::Cuboid {
            center,
            rotation: Quat::IDENTITY,
            half_extents,
        },
    };
    let mut colliders = vec![make("floor", vec3(0., -0.5, 0.), vec3(30., 0.5, 30.))];
    if wall {
        colliders.push(make("screen", vec3(0., 4., -4.), vec3(8., 4., 0.02)));
    }
    let enemy = if kind.faction() == Faction::OrbitalCrown {
        FrameModelKind::Minuteman
    } else {
        FrameModelKind::Vanguard
    };
    let unit = |kind: FrameModelKind, z: f32, yaw: f32| UnitSpawner {
        name: format!("{kind:?}"),
        unit: SpawnerUnitKind::Frame(kind),
        faction: kind.faction(),
        position: vec3(0., 0.05, z),
        yaw,
    };
    let scene = SectorScene {
        colliders,
        unit_spawners: vec![unit(kind, 0., 0.), unit(enemy, -6.5, PI)],
        pilot_spawn: vec3(20., 0.05, 0.),
        pilot_spawn_yaw: 0.,
        has_pilot_spawn: true,
        meshes: vec![],
        grapple_anchors: vec![],
        target_dummies: vec![],
        weapon_pickups: vec![],
        frame_weapon_pickups: vec![],
        frame_spawns: vec![],
        capture_zones: vec![],
        foliage_trees: vec![],
    };
    let tuning =
        PilotTuning::from_ron_str(include_str!("../../../../../../assets/tuning/pilot.ron"))
            .unwrap();
    let mut sim = HeadlessSimulation::new(&scene, tuning);
    sim.enable_skirmish(&scene, SkirmishConfig::default());
    let d = sim.skirmish.as_mut().unwrap();
    let zone = CapturePointId::A;
    d.zones.push(CaptureZoneState {
        id: zone,
        title: "Duel".into(),
        position: Vec3::ZERO,
        radius: 12.,
        control: 0.,
        owner: None,
    });
    for b in &mut d.bot_frames {
        b.objective = zone;
        b.fire_cooldown = 60.;
    }
    for _ in 0..5 {
        sim.step(PilotInput::default(), FIXED_DT);
    }
    sim
}

#[test]
fn a_live_bot_warns_then_lunges_once_and_returns_to_ready() {
    for kind in [
        FrameModelKind::Minuteman,
        FrameModelKind::Vanguard,
        FrameModelKind::IronwallSapper,
        FrameModelKind::Aegis,
    ] {
        let mut sim = lane(kind, false);
        let id = sim.frames[0].id;
        sim.skirmish.as_mut().unwrap().bot_frames[0].fire_cooldown = 0.;
        sim.step(PilotInput::default(), FIXED_DT);
        assert!(sim.bot_melee_pose(id).is_some(), "{kind:?}");
        assert!(sim.melee_pose().is_none() && sim.belt_tool_pose().is_none());
        let before = sim.frames[1].hull;
        let mut contacts = 0;
        for tick in 1..=83 {
            sim.step(PilotInput::default(), FIXED_DT);
            assert!(sim.frames[0].position.distance(sim.frames[1].position) >= 2.9);
            assert!(sim.active_tracers().is_empty());
            if tick < 30 {
                assert_eq!(sim.frames[1].hull, before);
            }
            if tick == 24 && tool_arm(kind).is_some() {
                assert_eq!(sim.bot_belt_lift(id, 1.), Some(1.));
            }
            for hit in sim.drain_melee_hits() {
                assert_eq!(hit.frame_id, id);
                let pose = sim.bot_melee_pose(id).unwrap();
                assert_eq!(pose.phase, 0.5);
                assert!(pose.boosted);
                contacts += 1;
            }
        }
        assert_eq!(contacts, 1, "{kind:?}");
        assert!(sim.bot_melee_pose(id).is_none() && sim.frames[1].hull < before);
    }
}

#[test]
fn victory_during_a_windup_releases_the_target_without_a_hit() {
    let mut sim = lane(FrameModelKind::Vanguard, false);
    let attacker = sim.frames[0].id;
    let target = sim.frames[1];
    assert!(sim.begin_bot_melee(0, target.id));
    for _ in 0..37 {
        sim.step(PilotInput::default(), FIXED_DT);
    }
    assert!(sim.bot_melee_pose(attacker).is_some());
    sim.deduct_faction_tickets(Faction::ContinentalMilitia, 1_000.);
    sim.step(PilotInput::default(), FIXED_DT);
    assert!(sim.bot_melee_pose(attacker).is_none());
    assert!(sim.drain_melee_hits().is_empty());
    assert_eq!(target.hull, sim.frames[1].hull);
}

#[test]
fn the_committed_heading_can_be_dodged_and_a_frontal_shield_reduces_damage() {
    for guard in [true, false] {
        let mut sim = lane(FrameModelKind::Vanguard, false);
        let defender = sim.frames[1];
        assert!(sim.begin_bot_melee(0, defender.id));
        if guard {
            sim.set_frame_shield_raised(defender.id, true);
        } else {
            sim.set_frame_pose(defender.id, vec3(7., 0.05, -6.5), PI);
        }
        for _ in 0..38 {
            sim.step(PilotInput::default(), FIXED_DT);
        }
        let hits = sim.drain_melee_hits();
        if guard {
            assert_eq!(hits.len(), 1);
            assert!(hits[0].blocked);
            let damage = defender.hull - sim.frames[1].hull;
            assert!(damage > 0. && damage < 70.);
        } else {
            assert!(hits.is_empty() && sim.frames[1].hull == defender.hull);
            assert!(sim.frames[0].position.x.abs() < 0.1);
        }
        assert_eq!(sim.stagger(defender.id), 0.);
    }
}

#[test]
fn a_target_can_be_reserved_only_once_and_its_new_owner_is_respected() {
    let mut sim = lane(FrameModelKind::Minuteman, false);
    let target = sim.frames[1];
    let mut second = sim.skirmish.as_ref().unwrap().bot_frames[0].clone();
    let id = sim.spawn_frame(second.kind, vec3(4., 0.05, -3.), PI);
    let other = sim.frames.len() - 1;
    sim.frames[other].grounded = true;
    sim.frames[other].power = sim.frames[0].power;
    second.frame_id = id;
    sim.skirmish.as_mut().unwrap().bot_frames.push(second);
    assert!(sim.begin_bot_melee(0, target.id));
    assert!(!sim.begin_bot_melee(other, target.id));
    sim.cancel_bot_melee(sim.frames[0].id);
    assert!(sim.begin_bot_melee(other, target.id));
    sim.skirmish
        .as_mut()
        .unwrap()
        .frame_owner_factions
        .insert(target.id, Faction::ContinentalMilitia);
    for _ in 0..40 {
        sim.step(PilotInput::default(), FIXED_DT);
    }
    assert!(sim.drain_melee_hits().is_empty());
    assert_eq!(target.hull, sim.frames[1].hull);
}

#[test]
fn cover_clips_contact_and_arm_loss_cancels_the_windup() {
    for wall in [true, false] {
        let mut sim = lane(FrameModelKind::Aegis, wall);
        let attacker = sim.frames[0].id;
        let defender = sim.frames[1];
        // Model cover crossing the line after the firing check by starting
        // a committed attack directly, bypassing its ordinary sight check.
        assert!(sim.begin_bot_melee(0, defender.id));
        if !wall {
            sim.damage_frame_limb(attacker, LimbSocket::RightArm, 5000.);
        }
        for _ in 0..36 {
            sim.step(PilotInput::default(), FIXED_DT);
        }
        assert!(sim.drain_melee_hits().is_empty());
        assert!(sim.broken_cover().is_empty());
        assert_eq!(sim.frames[1].hull, defender.hull);
        if !wall {
            assert!(sim.bot_melee_pose(attacker).is_none());
        }
    }
}

#[test]
fn recon_frames_and_scripted_or_network_battles_keep_their_existing_weapons() {
    let mut story = lane(FrameModelKind::Vanguard, false);
    story.skirmish.as_mut().unwrap().scripted_objective = Some(CapturePointId::A);
    let mut network = lane(FrameModelKind::Aegis, false);
    network.set_extra_pilots(&[]);
    for mut sim in [
        story,
        network,
        lane(FrameModelKind::Spectre, false),
        lane(FrameModelKind::RangerCourier, false),
    ] {
        assert!(!sim.begin_bot_melee(0, sim.frames[1].id));
    }
}
