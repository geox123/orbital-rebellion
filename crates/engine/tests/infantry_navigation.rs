use glam::{Quat, Vec3, vec3};
use orbital_rebellion_engine::{
    CapturePointId, CaptureZoneSpawn, ColliderSpec, DualScaleNavMaps, FIXED_DT, Faction,
    HeadlessSimulation, PilotInput, PilotTuning, SceneCollider, SectorScene, SkirmishConfig,
    SpawnerUnitKind, TacticalCommand, UnitSpawner,
};
use std::path::Path;

fn pilot_tuning() -> PilotTuning {
    PilotTuning::from_ron_str(include_str!("../../../assets/tuning/pilot.ron")).unwrap()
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

fn course(colliders: Vec<SceneCollider>) -> SectorScene {
    SectorScene {
        meshes: vec![],
        colliders,
        grapple_anchors: vec![],
        target_dummies: vec![],
        weapon_pickups: vec![],
        frame_weapon_pickups: vec![],
        frame_spawns: vec![],
        capture_zones: vec![CaptureZoneSpawn {
            id: CapturePointId::B,
            title: "Yard".into(),
            position: vec3(11., 0., 0.),
            radius: 5.,
        }],
        unit_spawners: vec![UnitSpawner {
            name: "Runner".into(),
            unit: SpawnerUnitKind::Infantry,
            faction: Faction::ContinentalMilitia,
            position: vec3(-11., 0.2, 0.),
            yaw: 0.,
        }],
        foliage_trees: vec![],
        pilot_spawn: vec3(-12., 0.05, 5.),
        pilot_spawn_yaw: 0.,
        has_pilot_spawn: true,
    }
}

#[test]
fn infantry_detour_without_a_baked_map_and_obey_a_new_order() {
    let mut scene = course(vec![
        block("Land", vec3(0., -0.5, 0.), vec3(18., 0.5, 15.)),
        block("Wall", vec3(0., 2.5, 0.), vec3(0.15, 2.5, 5.)),
        block("Low wing", vec3(3., 1.48, 5.), vec3(2., 0.16, 3.)),
    ]);
    scene.capture_zones.push(CaptureZoneSpawn {
        id: CapturePointId::A,
        title: "Gate".into(),
        position: vec3(-11., 0., 0.),
        radius: 5.,
    });
    let mut sim = HeadlessSimulation::new(&scene, pilot_tuning());
    sim.enable_skirmish(&scene, SkirmishConfig::default());
    for zone in [CapturePointId::B, CapturePointId::A] {
        if zone == CapturePointId::A {
            sim.issue_tactical_command(TacticalCommand::OrderSquadObjective(zone));
        }
        let mut detoured = false;
        for _ in 0..440 {
            sim.step(PilotInput::default(), FIXED_DT);
            let pos = sim.skirmish_snapshot().unwrap().infantry[0].position;
            assert!(pos.y.abs() < 0.03, "Unexpected elevation at {pos}");
            assert!(
                pos.x.abs() >= 0.54 || pos.z.abs() >= 5.39,
                "Intersected wall at {pos}"
            );
            assert!(
                (pos.x - 3.).abs() > 2. || (pos.z - 5.).abs() > 3.,
                "Intersected wing at {pos}"
            );
            detoured |= pos.z.abs() > 5.;
        }
        let snap = sim.skirmish_snapshot().unwrap();
        let target = snap.zones.iter().find(|z| z.id == zone).unwrap();
        let pos = snap.infantry[0].position;
        assert!(
            detoured && (pos - target.position).length() < target.radius,
            "Failed to reach {zone:?} from the other side of the wall, stopped at {pos}"
        );
    }
}

#[test]
fn infantry_stop_before_unsupported_or_underground_terrain() {
    let scene = course(vec![
        block("Bank", vec3(-9., -0.5, 0.), vec3(7., 0.5, 15.)),
        block("Pit", vec3(7., -3.5, 0.), vec3(9., 0.5, 15.)),
    ]);
    let mut sim = HeadlessSimulation::new(&scene, pilot_tuning());
    sim.enable_skirmish(&scene, SkirmishConfig::default());
    for _ in 0..240 {
        sim.step(PilotInput::default(), FIXED_DT);
        let p = sim.skirmish_snapshot().unwrap().infantry[0].position;
        assert!(p.y.abs() < 0.03 && p.x <= -1.998, "Lost the bank at {p}");
    }
}

#[test]
fn concord_infantry_cross_the_valley_without_entering_hulls_or_climbing_wings() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let mut scene = SectorScene::load_glb(assets.join("scenes/concord_valley.glb")).unwrap();
    let nav = DualScaleNavMaps::load_files(
        assets.join("nav/concord_valley_pilot.nav"),
        assets.join("nav/concord_valley_frame.nav"),
    )
    .unwrap();
    scene.frame_spawns.clear();
    // Isolate traversal from fire and respawns. From Crown spawns, getting
    // to the bridge requires going around the carrier and through the mill.
    scene
        .unit_spawners
        .retain(|sp| sp.unit == SpawnerUnitKind::Infantry && sp.faction == Faction::OrbitalCrown);
    let mut sim = HeadlessSimulation::new(&scene, pilot_tuning()).with_nav_maps(nav);
    sim.enable_skirmish(
        &scene,
        SkirmishConfig {
            pilot_faction: Faction::OrbitalCrown,
            starting_tickets: 10000.,
            ..Default::default()
        },
    );
    let mut snap = sim.skirmish_snapshot().unwrap();
    assert!(!snap.infantry.is_empty());
    for objective in [CapturePointId::A, CapturePointId::C] {
        sim.issue_tactical_command(TacticalCommand::OrderSquadObjective(objective));
        let goal = snap
            .zones
            .iter()
            .find(|z| z.id == objective)
            .unwrap()
            .clone();
        for _ in 0..1650 {
            sim.step(PilotInput::default(), FIXED_DT);
            let next = sim.skirmish_snapshot().unwrap();
            for (prev, bot) in snap.infantry.iter().zip(&next.infantry) {
                let p = bot.position;
                assert!(
                    (-1.0..0.66).contains(&p.y),
                    "Bot {} left the terrain at {p}",
                    bot.id
                );
                let delta = p - prev.position;
                assert!(delta.with_y(0.).length() < 0.092 && delta.y.abs() < 0.61);
                for sc in &scene.colliders {
                    if let ColliderSpec::Cuboid {
                        center,
                        rotation,
                        half_extents,
                    } = &sc.spec
                    {
                        for height in [0.73, 1.34, 1.73] {
                            let local = rotation.inverse() * (p + Vec3::Y * height - *center);
                            assert!(
                                !local.abs().cmplt(*half_extents).all(),
                                "Bot {} intersects {} at {p}",
                                bot.id,
                                sc.name
                            );
                        }
                    }
                }
            }
            snap = next;
        }
        let blocked: Vec<_> = snap
            .infantry
            .iter()
            .filter(|bot| (bot.position - goal.position).with_y(0.).length() > goal.radius)
            .map(|bot| (bot.id, bot.position))
            .collect();
        assert!(
            blocked.is_empty(),
            "Infantry failed to reach {objective:?}: {blocked:?}"
        );
    }
}
