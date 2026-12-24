use super::*;
use crate::scene::{CaptureZoneSpawn, SceneCollider, UnitSpawner};
use std::path::Path;

#[test]
fn concord_infantry_fan_out_and_hold_distinct_positions_after_retargeting() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let mut scene = SectorScene::load_glb(assets.join("scenes/concord_valley.glb")).unwrap();
    let pilot = PilotTuning::load_ron(assets.join("tuning/pilot.ron")).unwrap();
    // The pads determine a squad's lanes even if the roster changes order.
    scene.unit_spawners.reverse();
    let sim = HeadlessSimulation::new(&scene, pilot);
    let mut director = SectorDirector::from_scene(&scene, SkirmishConfig::default());
    sim.ground_infantry_spawns(&mut director);
    assert_eq!(director.infantry.len(), 40);
    let dispatcher = DefaultQueryDispatcher;
    let queries = sim.environment_query_pipeline(&dispatcher);

    // Isolate both formations from gunfire and use live geometry throughout.
    for id in [CapturePointId::B, CapturePointId::C, CapturePointId::A] {
        let zone = director.zones.iter().find(|z| z.id == id).unwrap();
        let mut occupied = Vec::new();
        for bot in &mut director.infantry {
            bot.snap.objective = id;
            bot.reset_route();
            let mut crossed = false;
            let rally_x = if bot.home.x > 0.0 { 30.0 } else { -22.0 };
            for _ in 0..(24 * 60) {
                sim.advance_infantry(&queries, bot, zone, FIXED_DT, true, &mut Traffic::default());
                let p = bot.snap.position;
                if id == CapturePointId::B && (p.x - rally_x).abs() < 0.1 {
                    crossed |= p.z.abs() < 10.0 && (p.z - bot.home.z * 0.5).abs() < 3.0;
                }
            }
            let pos = bot.snap.position;
            if id == CapturePointId::B {
                assert!(crossed, "Infantry {} missed its approach lane", bot.snap.id);
            }
            assert!(
                (pos - zone.position).length() < zone.radius,
                "{id:?} at {pos}"
            );
            let target = formation_goal(bot, zone).unwrap();
            assert!(
                (pos - target).with_y(0.0).length() < 0.2,
                "{id:?} at {pos}, expected {target}"
            );
            for &other in &occupied {
                assert!(
                    pos.distance(other) > 1.0,
                    "{id:?} overlap at {pos} and {other}"
                );
            }
            occupied.push(pos);
        }
    }
}

// Block the middle Militia rifle at the Foundry while teammates on its
// flanks can see the lone Crown soldier. Isolate the middle rifle's shots.
pub(super) fn firing_lane(ground_half_width: f32) -> (HeadlessSimulation, SectorDirector) {
    let block = |name: &str, center, half_extents| SceneCollider {
        name: name.into(),
        spec: ColliderSpec::Cuboid {
            center,
            rotation: Quat::IDENTITY,
            half_extents,
        },
    };
    let scene = SectorScene {
        meshes: vec![],
        colliders: vec![
            block(
                "Bank",
                Vec3::new(0., -0.5, 1.275),
                Vec3::new(24., 0.5, ground_half_width),
            ),
            block("Post", Vec3::new(-6., 1.5, 1.275), Vec3::new(0.3, 1.5, 0.5)),
        ],
        grapple_anchors: vec![],
        target_dummies: vec![],
        weapon_pickups: vec![],
        frame_weapon_pickups: vec![],
        frame_spawns: vec![],
        capture_zones: vec![CaptureZoneSpawn {
            id: CapturePointId::B,
            title: "Foundry".into(),
            position: Vec3::ZERO,
            radius: 20.,
        }],
        unit_spawners: (0..6)
            .map(|i| UnitSpawner {
                name: format!("Spawner_MilitiaInf_{i:02}"),
                faction: if i == 5 {
                    Faction::OrbitalCrown
                } else {
                    Faction::ContinentalMilitia
                },
                unit: SpawnerUnitKind::Infantry,
                position: Vec3::new(10., 0., 1.275),
                yaw: 0.,
            })
            .collect(),
        foliage_trees: vec![],
        pilot_spawn: Vec3::ZERO,
        pilot_spawn_yaw: 0.,
        has_pilot_spawn: false,
    };
    let pilot =
        PilotTuning::from_ron_str(include_str!("../../../../../assets/tuning/pilot.ron")).unwrap();
    let sim = HeadlessSimulation::new(&scene, pilot);
    let mut d = SectorDirector::from_scene(&scene, SkirmishConfig::default());
    d.order_squad(CapturePointId::B);
    for (index, bot) in d.infantry.iter_mut().enumerate() {
        if index < 5 {
            bot.snap.position = formation_goal(bot, &d.zones[0]).unwrap();
        }
        bot.fire_cooldown = if index == 2 { 0. } else { 10. };
    }
    (sim, d)
}

fn step_lane(sim: &HeadlessSimulation, d: &mut SectorDirector) -> usize {
    let dispatcher = DefaultQueryDispatcher;
    let queries = sim.environment_query_pipeline(&dispatcher);
    d.step_infantry(
        FIXED_DT,
        |bot, zone| {
            sim.advance_infantry(&queries, bot, zone, FIXED_DT, true, &mut Traffic::default())
        },
        |start, end| sim.clear_infantry_shot(start, end, None),
    )
    .len()
}

#[test]
fn blocked_rifle_steps_to_a_spotted_lane_and_gives_it_up_on_new_orders() {
    let (sim, mut d) = firing_lane(20.);
    let start = d.infantry[2].snap.position;
    for tick in 0..64 {
        let prev = d.infantry[2].snap.position;
        let hits = step_lane(&sim, &mut d);
        let pos = d.infantry[2].snap.position;
        assert!(prev.distance(pos) <= INFANTRY_MOVE_SPEED * FIXED_DT + 1e-5);
        assert!(d.zones[0].contains(pos));
        if tick < 12 {
            assert_eq!(pos, start);
            assert_eq!(hits, 0);
        }
        if hits > 0 {
            assert!(start.distance(pos) > 0.6);
        }
    }
    assert!(d.infantry[5].snap.health < d.infantry[5].snap.max_health);
    assert!((start.distance(d.infantry[2].snap.position) - 1.2).abs() < 0.061);
    d.order_squad(CapturePointId::B);
    assert!(d.infantry[2].firing_post.is_some());
    d.order_squad(CapturePointId::A);
    assert!(d.infantry[2].firing_post.is_none());
    assert!(d.infantry[2].path.is_empty());
}

#[test]
fn firing_posts_respect_observers_mission_control_and_footing() {
    for case in ["no spotter", "mission", "network", "ledge"] {
        let ledge = case == "ledge";
        let (sim, mut d) = firing_lane(if ledge { 0.35 } else { 20. });
        let start = d.infantry[2].snap.position;
        match case {
            "mission" => d.scripted_objective = Some(CapturePointId::B),
            "network" => d.multiplayer_managed = true,
            "no spotter" => {
                for i in [0, 1, 3, 4] {
                    d.infantry[i].snap.alive = false;
                    d.infantry[i].snap.respawn_timer = 6.;
                }
            }
            _ => {}
        }
        for _ in 0..80 {
            assert_eq!(step_lane(&sim, &mut d), 0);
            let soldier = &d.infantry[2];
            if !ledge {
                assert!(soldier.firing_post.is_none(), "{case}");
            }
            assert!(soldier.snap.position.distance(start) <= 0.001, "{case}");
        }
    }
}

#[test]
fn concord_squad_keeps_the_other_rifles_in_formation_when_a_lane_is_blocked() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let scene = SectorScene::load_glb(assets.join("scenes/concord_valley.glb")).unwrap();
    let pilot = PilotTuning::load_ron(assets.join("tuning/pilot.ron")).unwrap();
    let mut sim = HeadlessSimulation::new(&scene, pilot);
    sim.enable_skirmish(&scene, SkirmishConfig::default());
    sim.issue_tactical_command(TacticalCommand::OrderSquadObjective(CapturePointId::B));
    for _ in 0..(30 * 60) {
        sim.step(PilotInput::default(), FIXED_DT);
        let mut posts = Vec::new();
        let mut fired = false;
        for bot in &sim.skirmish.as_ref().unwrap().infantry {
            if let Some(post) = bot.firing_post {
                let squad = (bot.snap.faction, bot.squad_id().unwrap());
                assert!(!posts.contains(&squad));
                posts.push(squad);
                fired |= bot.fire_cooldown > 0.8
                    && (bot.snap.position - post.position).with_y(0.).length() < 0.2;
            }
        }
        if fired {
            return;
        }
    }
    panic!("no squad opened a new firing lane at the Foundry");
}
