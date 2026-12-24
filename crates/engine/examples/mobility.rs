//! Reproduce the solo measurements in docs/IBO_MOBILITY.md on an empty, flat lane.
use glam::{Quat, Vec3};
use orbital_rebellion_engine::{
    ChassisPowerState, ColliderSpec, FIXED_DT, FrameModelKind, FrameTuning, FrameVariantCatalog,
    HeadlessSimulation, LanternCoreId, PilotInput, PilotTuning, SceneCollider, SectorScene,
};
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let tuning = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/tuning");
    let pilot = PilotTuning::load_ron(tuning.join("pilot.ron"))?;
    let frame = FrameTuning::load_ron(tuning.join("frame.ron"))?;
    let variants = FrameVariantCatalog::load_ron(tuning.join("frame_variants.ron"))?;
    let scene = SectorScene {
        colliders: vec![SceneCollider {
            name: "lane".into(),
            spec: ColliderSpec::Cuboid {
                center: -Vec3::Y,
                rotation: Quat::IDENTITY,
                half_extents: Vec3::new(10.0, 1.0, 100.0),
            },
        }],
        pilot_spawn: Vec3::new(0.0, 0.05, 2.2),
        pilot_spawn_yaw: 0.0,
        has_pilot_spawn: true,
        meshes: vec![],
        grapple_anchors: vec![],
        target_dummies: vec![],
        weapon_pickups: vec![],
        frame_weapon_pickups: vec![],
        frame_spawns: vec![],
        capture_zones: vec![],
        unit_spawners: vec![],
        foliage_trees: vec![],
    };

    println!(
        "Frame | walk m/s | boost m/s | dash ticks | dash m | 7 m s | 20 m s | 36 m s | hop m"
    );
    for (kind, overdrive) in FrameModelKind::ROSTER_ALL
        .into_iter()
        .map(|kind| (kind, false))
        .chain([
            (FrameModelKind::Prototype, false),
            (FrameModelKind::Prototype, true),
        ])
    {
        let mut sim = HeadlessSimulation::with_frame_tuning(&scene, pilot.clone(), frame.clone())
            .with_frame_variants(variants.clone());
        let id = sim.spawn_frame(kind, Vec3::Y * 0.05, 0.0);
        sim.set_frame_power(
            id,
            ChassisPowerState::Powered {
                core: LanternCoreId(1),
            },
        );
        for tick in 0..16 {
            sim.step(
                PilotInput {
                    interact: tick == 5,
                    ..Default::default()
                },
                FIXED_DT,
            );
        }
        let start = sim.active_frame().expect("board the test Frame");
        assert!(start.grounded);
        let mut first_dash_ticks = 0;
        let mut dash = 0.0;
        let mut boost = 0.0;
        let walk = variants.spec(kind).walk_speed
            * if overdrive {
                orbital_rebellion_engine::ReactorOverdriveState::SPEED_MULT
            } else {
                1.
            };
        let mut height = None;
        let mut split = None;
        let mut ticks = 0;
        loop {
            sim.step(
                PilotInput {
                    move_forward: 1.0,
                    sprint: true,
                    activate_overdrive: overdrive && ticks == 0,
                    ..Default::default()
                },
                FIXED_DT,
            );
            let current = sim.active_frame().unwrap();
            let distance = start.position.z - current.position.z;
            if current.dash_remaining > 0.0 && first_dash_ticks == ticks {
                first_dash_ticks += 1;
                dash = distance;
                boost = -current.velocity.z;
            }
            ticks += 1;
            if distance >= 7.0 {
                height.get_or_insert(ticks as f32 * FIXED_DT);
            }
            if distance >= 20.0 {
                split.get_or_insert(ticks as f32 * FIXED_DT);
            }
            if distance >= 36.0 {
                break;
            }
            assert!(ticks < 600, "failed to cross the lane");
        }
        let base = sim.active_frame().unwrap().position.y;
        let mut hop = 0.0_f32;
        for tick in 0..120 {
            sim.step(
                PilotInput {
                    jump: tick == 0,
                    ..Default::default()
                },
                FIXED_DT,
            );
            hop = hop.max(sim.active_frame().unwrap().position.y - base);
        }
        let label = if overdrive { " + Overdrive" } else { "" };
        let one = height.unwrap();
        let short = split.unwrap();
        let long = ticks as f32 * FIXED_DT;
        println!(
            "{kind:?}{label} | {walk:.2} | {boost:.3} | {first_dash_ticks} | {dash:.3} | {one:.2} | {short:.2} | {long:.2} | {hop:.2}"
        );
    }
    Ok(())
}
