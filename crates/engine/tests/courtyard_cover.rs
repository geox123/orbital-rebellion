use std::path::Path;

use glam::{Vec3, vec3};
use orbital_rebellion_engine::{
    CameraMode, FIXED_DT, FrameModelKind, HeadlessSimulation, PilotInput, PilotTuning, SectorScene,
    SkirmishConfig,
};

fn courtyard(lane: f32) -> (SectorScene, HeadlessSimulation) {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let mut scene = SectorScene::load_glb(assets.join("scenes/colonial_courtyard.glb")).unwrap();
    scene
        .frame_spawns
        .retain(|s| s.kind == FrameModelKind::Minuteman);
    // Start on the crate side of the new breaching house.
    let z = if lane > 0. { 4.8 } else { 8. };
    scene.frame_spawns[0].position = vec3(lane, 0.055, z);
    let tuning = PilotTuning::load_ron(assets.join("tuning/pilot.ron")).unwrap();
    let sim = HeadlessSimulation::new(&scene, tuning);
    (scene, sim)
}

fn board(sim: &mut HeadlessSimulation) {
    let pos = sim.frames()[0].position;
    sim.set_pilot_pose(pos + vec3(0., 0.06, 2.), 0., 0.);
    sim.step(
        PilotInput {
            interact: true,
            ..Default::default()
        },
        FIXED_DT,
    );
    assert!(sim.active_frame().is_some());
}

fn walk_forward(sim: &mut HeadlessSimulation, ticks: u32) {
    for _ in 0..ticks {
        sim.step(
            PilotInput {
                move_forward: 1.,
                ..Default::default()
            },
            FIXED_DT,
        );
    }
}

fn fire_at(sim: &mut HeadlessSimulation, target: Vec3) {
    let frame = sim.active_frame().unwrap();
    let cam = sim
        .compute_frame_camera(frame.id, 0., 0., CameraMode::FirstPersonCockpit)
        .unwrap();
    let pitch = (target - cam.position).normalize().y.asin();
    sim.sync_pilot_pose_keep_state(frame.position, 0., pitch);
    let toggle = sim.snapshot().camera_mode != CameraMode::FirstPersonCockpit;
    sim.step(
        PilotInput {
            toggle_camera: toggle,
            fire: true,
            ..Default::default()
        },
        FIXED_DT,
    );
}

fn approach_east_stack(sim: &mut HeadlessSimulation) -> f32 {
    sim.set_pilot_pose(vec3(9.6, 0.06, 2.65), 0., 0.);
    walk_forward(sim, 60);
    sim.snapshot().position.z
}

#[test]
fn frame_weapon_removes_the_stack_for_pilots_and_reload_restores_it() {
    let (scene, mut sim) = courtyard(9.6);
    assert!(approach_east_stack(&mut sim) > -0.08);
    assert!(sim.broken_cover().is_empty());
    board(&mut sim);
    fire_at(&mut sim, vec3(9.6, 0.48, -0.9));
    let broken = sim.broken_cover();
    assert_eq!(broken.len(), 2, "Trace {:?}", sim.active_tracers());
    assert!(
        broken
            .iter()
            .all(|c| c.age == 0. && c.name.starts_with("CrateEast"))
    );
    assert!(
        broken
            .iter()
            .any(|c| c.center.distance(vec3(9.6, 0.55, -0.9)) < 0.01)
    );
    assert!(sim.active_tracers().last().unwrap().hit_target);
    let z = approach_east_stack(&mut sim);
    assert!(
        (-1.9..-1.2).contains(&z),
        "Expected passage to the stone wall, stopped at {z}"
    );
    assert!((sim.broken_cover()[0].age - 1.).abs() < 0.001);
    sim.reload_scene(&scene);
    assert!(sim.broken_cover().is_empty());
    assert!(approach_east_stack(&mut sim) > -0.08);
}

#[test]
fn upper_crate_breaks_independently_and_the_remaining_one_still_blocks() {
    let (_, mut sim) = courtyard(9.6);
    board(&mut sim);
    fire_at(&mut sim, vec3(9.6, 1.48, -0.9));
    assert_eq!(
        sim.broken_cover().len(),
        1,
        "Trace {:?}",
        sim.active_tracers()
    );
    assert_eq!(sim.broken_cover()[0].name, "CrateEastB");
    assert!(approach_east_stack(&mut sim) > -0.08);
}

#[test]
fn walking_frame_crushes_wood_on_contact_and_stops_at_stone() {
    let (_, mut sim) = courtyard(-9.8);
    board(&mut sim);
    walk_forward(&mut sim, 25);
    assert!(sim.broken_cover().is_empty());
    walk_forward(&mut sim, 100);
    assert!(sim.broken_cover().iter().any(|c| c.name == "CrateWestA"));
    let z = sim.active_frame().unwrap().position.z;
    assert!((-1.4..-0.21).contains(&z), "Stopped at {z}");
}

#[test]
fn skirmish_never_removes_unreplicated_colliders() {
    let (scene, mut sim) = courtyard(9.6);
    sim.enable_skirmish(&scene, SkirmishConfig::default());
    sim.set_extra_pilots(&[]);
    board(&mut sim);
    fire_at(&mut sim, vec3(9.6, 0.48, -0.9));
    walk_forward(&mut sim, 120);
    assert!(sim.broken_cover().is_empty());
    assert!(sim.active_frame().unwrap().position.z > 0.);
}
