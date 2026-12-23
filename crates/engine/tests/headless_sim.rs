use std::path::PathBuf;

use orbital_rebellion_engine::{
    ColliderSpec, FIXED_DT, HeadlessSimulation, PilotInput, PilotTuning, SectorScene,
};

fn repo_path(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join(rel)
}

#[test]
fn loads_colonial_courtyard_glb_and_pilot_tuning() {
    let scene = SectorScene::load_glb(repo_path("assets/scenes/colonial_courtyard.glb"))
        .expect("colonial_courtyard.glb should load cleanly");
    let tuning = PilotTuning::load_ron(repo_path("assets/tuning/pilot.ron"))
        .expect("pilot.ron should load cleanly");

    assert!(!scene.meshes.is_empty(), "expected renderable courtyard meshes");
    assert!(
        scene
            .colliders
            .iter()
            .any(|c| matches!(c.spec, ColliderSpec::Cuboid { .. })),
        "expected tagged cuboid colliders"
    );
    assert!(
        scene
            .colliders
            .iter()
            .any(|c| matches!(c.spec, ColliderSpec::Trimesh { .. })),
        "expected tagged trimesh colliders (well / ramp)"
    );
    assert!(scene.has_pilot_spawn, "expected explicit pilot_spawn node extra");
    assert!(
        (scene.pilot_spawn.z - 12.0).abs() < 0.05 && scene.pilot_spawn.x.abs() < 0.05,
        "expected PilotSpawn near (0, 0.05, 12), got {:?}",
        scene.pilot_spawn
    );
    let floor = scene
        .meshes
        .iter()
        .find(|m| m.name == "CourtyardFloor")
        .expect("CourtyardFloor mesh should exist");
    let corner_diff = floor.vertices.iter().any(|v| {
        (glam::Vec3::from_array(v.outline_normal) - glam::Vec3::from_array(v.normal)).length()
            > 0.1
    });
    assert!(
        corner_diff,
        "expected averaged outline normals on hard-edged box corners"
    );
    assert!((tuning.walk_speed - 5.5).abs() < 1e-4);
    assert!((tuning.sprint_speed - 9.2).abs() < 1e-4);
    assert!(tuning.sprint_speed > tuning.walk_speed);
}

#[test]
fn pilot_lands_on_courtyard_floor_looks_and_sprints_faster_than_walk() {
    let scene = SectorScene::load_glb(repo_path("assets/scenes/colonial_courtyard.glb")).unwrap();
    let tuning = PilotTuning::load_ron(repo_path("assets/tuning/pilot.ron")).unwrap();

    let mut walk_sim = HeadlessSimulation::new(&scene, tuning.clone());
    // Settle onto the flagstone strip at spawn.
    for _ in 0..30 {
        walk_sim.step(PilotInput::default(), FIXED_DT);
    }
    let settled = walk_sim.snapshot();
    assert!(settled.grounded, "expected Pilot grounded after landing");
    assert!(
        settled.position.y >= -0.02 && settled.position.y <= 0.10,
        "expected Pilot feet on courtyard floor, got y={}",
        settled.position.y
    );

    // Apply mouse look delta and verify yaw/pitch clamping.
    walk_sim.step(
        PilotInput {
            look_delta_x: 100.0,
            look_delta_y: -10_000.0,
            ..PilotInput::default()
        },
        FIXED_DT,
    );
    let looked = walk_sim.snapshot();
    assert!(looked.yaw.abs() > 0.01, "expected yaw to respond to look input");
    assert!(
        looked.pitch <= std::f32::consts::FRAC_PI_2,
        "expected pitch clamped below straight up, got {}",
        looked.pitch
    );

    // Measure 1 second walking straight forward from spawn.
    let mut walk_sim = HeadlessSimulation::new(&scene, tuning.clone());
    for _ in 0..20 {
        walk_sim.step(PilotInput::default(), FIXED_DT);
    }
    let start_walk = walk_sim.snapshot().position;
    for _ in 0..60 {
        walk_sim.step(
            PilotInput {
                move_forward: 1.0,
                ..PilotInput::default()
            },
            FIXED_DT,
        );
    }
    let walked_dist = (start_walk.z - walk_sim.snapshot().position.z).abs();

    // Measure 1 second sprinting straight forward from spawn.
    let mut sprint_sim = HeadlessSimulation::new(&scene, tuning);
    for _ in 0..20 {
        sprint_sim.step(PilotInput::default(), FIXED_DT);
    }
    let start_sprint = sprint_sim.snapshot().position;
    for _ in 0..60 {
        sprint_sim.step(
            PilotInput {
                move_forward: 1.0,
                sprint: true,
                ..PilotInput::default()
            },
            FIXED_DT,
        );
    }
    let sprinted_dist = (start_sprint.z - sprint_sim.snapshot().position.z).abs();

    assert!(
        walked_dist > 4.8 && walked_dist < 6.2,
        "expected ~5.5m walk in 1s, got {walked_dist:.2}m"
    );
    assert!(
        sprinted_dist > walked_dist + 2.5 && sprinted_dist < 10.0,
        "expected ~9.2m sprint in 1s, got {sprinted_dist:.2}m (walk {walked_dist:.2}m)"
    );
}

#[test]
fn pilot_jumps_into_air_and_collides_solidly_with_perimeter_wall() {
    let scene = SectorScene::load_glb(repo_path("assets/scenes/colonial_courtyard.glb")).unwrap();
    let tuning = PilotTuning::load_ron(repo_path("assets/tuning/pilot.ron")).unwrap();
    let mut sim = HeadlessSimulation::new(&scene, tuning);

    // Settle on ground.
    for _ in 0..30 {
        sim.step(PilotInput::default(), FIXED_DT);
    }
    let ground_y = sim.snapshot().position.y;
    assert!(sim.snapshot().grounded);

    // Jump and track peak height and airborne status.
    let mut max_y = ground_y;
    let mut saw_airborne = false;
    sim.step(
        PilotInput {
            jump: true,
            ..PilotInput::default()
        },
        FIXED_DT,
    );
    for _ in 0..90 {
        sim.step(PilotInput::default(), FIXED_DT);
        let snap = sim.snapshot();
        max_y = max_y.max(snap.position.y);
        if !snap.grounded {
            saw_airborne = true;
        }
    }
    assert!(saw_airborne, "expected Pilot to become airborne during jump");
    assert!(
        max_y > ground_y + 1.0,
        "expected jump apex > 1.0m above ground ({ground_y:.2}), got {max_y:.2}"
    );
    assert!(sim.snapshot().grounded, "expected Pilot to land back on ground");

    // Strafe west into the clear north-south corridor (x around -11.4m), then sprint into WallNorth (z = -20.0).
    for _ in 0..130 {
        sim.step(
            PilotInput {
                move_right: -1.0,
                ..PilotInput::default()
            },
            FIXED_DT,
        );
    }
    assert!(
        sim.snapshot().position.x < -10.5 && sim.snapshot().position.x > -13.5,
        "expected Pilot in clear west corridor, got x={:.2}",
        sim.snapshot().position.x
    );
    for _ in 0..300 {
        sim.step(
            PilotInput {
                move_forward: 1.0,
                sprint: true,
                ..PilotInput::default()
            },
            FIXED_DT,
        );
    }
    let against_wall = sim.snapshot();
    assert!(
        against_wall.position.z > -19.8,
        "expected WallNorth inner face at z=-20.0 to stop Pilot (radius 0.35), got z={:.3}",
        against_wall.position.z
    );
}

#[test]
fn live_reload_updates_tuning_in_place_and_resets_courtyard_preserving_pilot_pose() {
    let scene = SectorScene::load_glb(repo_path("assets/scenes/colonial_courtyard.glb")).unwrap();
    let tuning = PilotTuning::load_ron(repo_path("assets/tuning/pilot.ron")).unwrap();
    let mut sim = HeadlessSimulation::new(&scene, tuning.clone());

    for _ in 0..30 {
        sim.step(PilotInput::default(), FIXED_DT);
    }
    sim.step(
        PilotInput {
            look_delta_x: 150.0,
            look_delta_y: -80.0,
            ..PilotInput::default()
        },
        FIXED_DT,
    );
    let before = sim.snapshot();

    // Hot-reload faster walk speed in-place without recreating simulation.
    let mut faster = tuning;
    faster.walk_speed = 11.0;
    sim.update_tuning(faster);

    // Reload courtyard colliders and confirm Pilot pose/camera orientation is preserved.
    sim.reload_scene(&scene);
    let after_reload = sim.snapshot();
    assert!((after_reload.position - before.position).length() < 1e-4);
    assert!((after_reload.yaw - before.yaw).abs() < 1e-4);
    assert!((after_reload.pitch - before.pitch).abs() < 1e-4);

    // Move straight ahead for 0.5s (30 ticks) along yaw; distance should reflect new 11.0 m/s speed (~5.5m).
    let start_pos = sim.snapshot().position;
    for _ in 0..30 {
        sim.step(
            PilotInput {
                move_forward: 1.0,
                ..PilotInput::default()
            },
            FIXED_DT,
        );
    }
    let moved_dist = (sim.snapshot().position - start_pos).length();
    assert!(
        moved_dist > 4.8 && moved_dist < 6.2,
        "expected ~5.5m walk in 0.5s with reloaded walk_speed=11.0, got {moved_dist:.2}m"
    );
}
