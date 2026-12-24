use super::*;
use crate::{DualScaleNavMaps, FIXED_DT, FrameModelKind, PilotTuning, SectorScene, SkirmishConfig};
use std::path::Path;

fn concord() -> SectorScene {
    SectorScene::load_glb(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/scenes/concord_valley.glb"),
    )
    .unwrap()
}

fn tuning() -> PilotTuning {
    PilotTuning::load_ron(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/tuning/pilot.ron"),
    )
    .unwrap()
}

fn maps() -> DualScaleNavMaps {
    let nav = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/nav");
    DualScaleNavMaps::load_files(
        nav.join("concord_valley_pilot.nav"),
        nav.join("concord_valley_frame.nav"),
    )
    .unwrap()
}

fn check_clearance(sim: &HeadlessSimulation, scene: &SectorScene, frame: FrameSnapshot) {
    let f = sim.frame_tuning();
    let pos = frame.position;
    let height = 2.0 * (f.capsule_half_height + f.capsule_radius);
    assert!((height - 7.0).abs() < 0.01);
    assert!(pos.y > -1.0 && pos.y < 0.75, "unexpected climb at {pos}");
    if (pos.x + 36.0).abs() < 10.3 {
        assert!(
            pos.z.abs() > 5.7 + f.capsule_radius,
            "under the roof at {pos}"
        );
    }
    let capsule = Capsule::new_y(f.capsule_half_height, f.capsule_radius);
    let pose = Pose::from_translation(Vector::new(pos.x, pos.y + height * 0.5, pos.z));
    let dispatcher = DefaultQueryDispatcher;
    let queries = sim.environment_query_pipeline(&dispatcher);
    if let Some((handle, _)) = queries.intersect_shape(pose, &capsule).next() {
        let index = sim
            .static_colliders
            .iter()
            .position(|&h| h == handle)
            .unwrap();
        panic!(
            "Frame {} overlaps {} at {pos}",
            frame.id, scene.colliders[index].name
        );
    }
    assert_eq!(sim.frame_combat_snapshot(frame.id).unwrap().position, pos);
}

#[test]
fn all_concord_hero_frames_reach_objectives_with_clearance() {
    let scene = concord();
    let mut sim = HeadlessSimulation::new(&scene, tuning()).with_nav_maps(maps());
    sim.enable_skirmish(&scene, SkirmishConfig::default());
    // Isolate navigation from combat, Infantry and early match termination.
    sim.set_extra_pilots(&[]);
    let director = sim.skirmish.as_mut().unwrap();
    director.infantry.clear();
    director.config.ticket_bleed_per_sec = 0.0;
    let goals: Vec<_> = director
        .bot_frames
        .iter()
        .map(|bot| {
            let zone = director
                .zones
                .iter()
                .find(|z| z.id == bot.objective)
                .unwrap();
            let index = sim
                .frames
                .iter()
                .position(|f| f.id == bot.frame_id)
                .unwrap();
            (index, zone.position, zone.radius)
        })
        .collect();
    assert_eq!(goals.len(), 7);
    for tick in 0..(32 * 60) {
        sim.step_skirmish(scene.pilot_spawn, FIXED_DT);
        if tick % 3 == 0 {
            for &(index, _, _) in &goals {
                check_clearance(&sim, &scene, sim.frames[index]);
            }
        }
    }
    for (index, goal, radius) in goals {
        let frame = sim.frames[index];
        assert!(
            frame.position.distance(goal) < radius,
            "Frame {} stuck at {} en route to {goal}",
            frame.id,
            frame.position
        );
    }
}

#[test]
fn knox_follows_the_pilot_around_the_low_bridge() {
    let scene = concord();
    for baked in [true, false] {
        let mut sim = HeadlessSimulation::new(&scene, tuning());
        if baked {
            sim.set_nav_maps(maps());
        }
        let start = Vec3::new(-52.0, 0.2, 0.0);
        let goal = Vec3::new(-20.0, 0.0, 0.0);
        let id = sim.spawn_frame(FrameModelKind::Minuteman, start, 0.0);
        sim.knox
            .transition_to_autonomous(crate::LanternCoreId(1), id, start);
        for _ in 0..(12 * 60) {
            sim.knox.tick_timers(FIXED_DT);
            sim.step_knox_autonomous(goal, true, FIXED_DT);
            let frame = *sim.frames.last().unwrap();
            check_clearance(&sim, &scene, frame);
            if frame.position.distance(goal) < 5.6 {
                break;
            }
        }
        let pos = sim.frames.last().unwrap().position;
        assert!(
            pos.distance(goal) < 5.6,
            "Knox stuck at {pos} with baked maps {baked}"
        );
    }
}

#[test]
fn autonomous_partner_detours_without_baked_maps() {
    let scene = concord();
    let mut sim = HeadlessSimulation::new(&scene, tuning());
    for (start, goal) in [
        (Vec3::new(-52.0, 0.2, 0.0), Vec3::new(-20.0, 0.0, 0.0)),
        (Vec3::new(66.0, 0.2, 8.0), Vec3::new(34.0, 0.0, 8.0)),
        (Vec3::new(0.0, 0.2, -20.0), Vec3::ZERO),
    ] {
        let id = sim.spawn_frame(FrameModelKind::Minuteman, start, 0.0);
        for _ in 0..(12 * 60) {
            sim.move_autonomous_frame(id, goal, FIXED_DT);
            let frame = *sim.frames.last().unwrap();
            check_clearance(&sim, &scene, frame);
            if frame.position.distance(goal) < 4.1 {
                break;
            }
        }
        let pos = sim.frames.last().unwrap().position;
        assert!(
            pos.distance(goal) < 4.1,
            "partner stuck at {pos} en route to {goal}"
        );
    }
}

#[test]
fn autonomous_frame_steps_onto_the_low_foundry_yard() {
    let scene = concord();
    let mut sim = HeadlessSimulation::new(&scene, tuning());
    let id = sim.spawn_frame(FrameModelKind::Minuteman, Vec3::new(24.0, 0.05, 0.0), 0.0);
    for _ in 0..240 {
        sim.move_autonomous_frame(id, Vec3::ZERO, FIXED_DT);
        let frame = *sim.frames.last().unwrap();
        check_clearance(&sim, &scene, frame);
        assert!(
            frame.position.z.abs() < 0.2,
            "unnecessary detour at {}",
            frame.position
        );
    }
    let frame = sim.frames.last().unwrap();
    assert!(frame.position.x < 4.1 && (0.15..0.25).contains(&frame.position.y));
}
