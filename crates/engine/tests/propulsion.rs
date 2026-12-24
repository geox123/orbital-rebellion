use FrameModelKind::{Minuteman, Spectre};
use glam::{Quat, Vec3, vec3};
use orbital_rebellion_engine::{
    ChassisPowerState, ColliderSpec, FIXED_DT, FrameEvent, FrameModelKind, FrameSnapshot,
    HeadlessSimulation, LanternCoreId, PilotInput, PilotTuning, SceneCollider, SectorScene,
};
use std::path::Path;

fn rig(kind: FrameModelKind, roof: bool) -> HeadlessSimulation {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let mut scene = SectorScene::load_glb(root.join("scenes/colonial_courtyard.glb")).unwrap();
    let slab = |y| SceneCollider {
        name: format!("slab {y}"),
        spec: ColliderSpec::Cuboid {
            center: vec3(0., y, 0.),
            rotation: Quat::IDENTITY,
            half_extents: vec3(80., 1., 80.),
        },
    };
    scene.colliders = vec![slab(-1.)];
    if roof {
        scene.colliders.push(slab(15.));
        scene.colliders.push(SceneCollider {
            name: "thin wall".into(),
            spec: ColliderSpec::Cuboid {
                center: vec3(3., 7., 0.),
                rotation: Quat::IDENTITY,
                half_extents: vec3(0.03, 7., 15.),
            },
        });
    }
    scene.frame_spawns.clear();
    scene.pilot_spawn = vec3(0., 0.05, 2.2);
    let mut sim = HeadlessSimulation::new(
        &scene,
        PilotTuning::load_ron(root.join("tuning/pilot.ron")).unwrap(),
    );
    let id = sim.spawn_frame(kind, Vec3::Y * 0.05, 0.);
    sim.set_frame_power(
        id,
        ChassisPowerState::Powered {
            core: LanternCoreId(1),
        },
    );
    for i in 0..16 {
        sim.step(
            PilotInput {
                interact: i == 5,
                ..Default::default()
            },
            FIXED_DT,
        );
    }
    assert!(sim.active_frame().unwrap().grounded);
    sim
}

fn run(sim: &mut HeadlessSimulation, n: usize, input: PilotInput) -> FrameSnapshot {
    for _ in 0..n {
        sim.step(input, FIXED_DT);
    }
    sim.active_frame().unwrap()
}

#[test]
fn a_held_boost_steers_then_brakes_without_repeated_launches() {
    let mut sim = rig(Minuteman, false);
    let ahead = PilotInput {
        sprint: true,
        move_forward: 1.,
        ..Default::default()
    };
    for _ in 0..120 {
        let f = run(&mut sim, 1, ahead);
        assert!(f.boosting() && f.velocity.z < -19.);
    }
    let side = PilotInput {
        sprint: true,
        move_right: 1.,
        ..Default::default()
    };
    let pivot = run(&mut sim, 1, side);
    assert!(pivot.velocity.x > 0. && pivot.velocity.z < -15.);
    let turned = run(&mut sim, 19, side);
    assert!(turned.velocity.x > 19. && turned.velocity.z.abs() < 0.01);
    let braking = run(&mut sim, 1, PilotInput::default());
    assert!(braking.velocity.x > 0. && braking.velocity.x < turned.velocity.x);
    let stopped = run(&mut sim, 10, PilotInput::default());
    assert!(!stopped.boosting() && stopped.velocity.x.abs() < 0.01);
    assert_eq!(
        sim.drain_frame_events()
            .into_iter()
            .filter(|e| matches!(e, FrameEvent::BoostDashed { .. }))
            .count(),
        1
    );
}

#[test]
fn tapping_still_hops_and_an_ordinary_frame_cannot_hover() {
    let lift = PilotInput {
        jump: true,
        ..Default::default()
    };
    let mut light = rig(Spectre, false);
    assert!(!run(&mut light, 1, lift).grounded);
    assert!(run(&mut light, 90, PilotInput::default()).grounded);
    let mut heavy = rig(Minuteman, false);
    let f = run(
        &mut heavy,
        40,
        PilotInput {
            sprint: true,
            move_forward: 1.,
            ..lift
        },
    );
    assert!(!f.flying() && !f.boosting() && f.position.y < 3.);
}

#[test]
fn spectre_climbs_hovers_boosts_and_lands() {
    let mut sim = rig(Spectre, false);
    let lift = PilotInput {
        jump: true,
        ..Default::default()
    };
    let top = run(&mut sim, 230, lift);
    assert!(
        top.flying() && (47.9..48.1).contains(&top.position.y),
        "{top:?}"
    );
    let hover = run(&mut sim, 30, PilotInput::default());
    assert!((hover.position.y - top.position.y).abs() < 0.01);
    let across = run(
        &mut sim,
        54,
        PilotInput {
            sprint: true,
            move_forward: 1.,
            ..Default::default()
        },
    );
    assert!(across.boosting() && across.position.z < -20. && across.position.y > 47.);
    let landing = run(
        &mut sim,
        225,
        PilotInput {
            crouch: true,
            ..Default::default()
        },
    );
    assert!(
        landing.grounded && !landing.flying() && landing.position.y < 0.2,
        "{landing:?}"
    );
}

#[test]
fn a_roof_blocks_ascent_and_ejection_disengages_thrust() {
    let mut sim = rig(Spectre, true);
    let f = run(
        &mut sim,
        120,
        PilotInput {
            jump: true,
            ..Default::default()
        },
    );
    assert!(f.flying() && (6.7..=7.05).contains(&f.position.y), "{f:?}");
    sim.step(
        PilotInput {
            eject: true,
            ..Default::default()
        },
        FIXED_DT,
    );
    assert!(!sim.frames().iter().find(|b| b.id == f.id).unwrap().flying());
}

#[test]
fn every_frame_can_dash_in_all_26_air_directions_at_one_speed() {
    for kind in FrameModelKind::ROSTER_ALL
        .into_iter()
        .chain([FrameModelKind::Prototype])
    {
        let mut sim = rig(kind, false);
        let f = sim.active_frame().unwrap();
        let speed = sim.frame_variants().spec(kind).dash_speed;
        for x in -1..=1 {
            for y in -1..=1 {
                for z in -1..=1 {
                    let axes = vec3(x as f32, y as f32, z as f32);
                    if axes == Vec3::ZERO {
                        continue;
                    }
                    sim.set_frame_pose(f.id, Vec3::Y * 22., 0.);
                    let start = run(&mut sim, 1, PilotInput::default());
                    let burst = run(
                        &mut sim,
                        1,
                        PilotInput {
                            move_right: axes.x,
                            move_forward: -axes.z,
                            jump: y == 1,
                            crouch: y == -1,
                            sprint: true,
                            ..Default::default()
                        },
                    );
                    let expected = axes.normalize() * speed;
                    assert!(
                        burst.air_dashing() && burst.velocity.distance(expected) < 0.001,
                        "{kind:?} {axes:?} got {:?}",
                        burst.velocity
                    );
                    assert!(
                        (burst.position - start.position).distance(expected * FIXED_DT) < 0.001
                    );
                }
            }
        }
    }
}

#[test]
fn takeoff_keeps_the_air_charge_and_a_new_press_redirects_a_ground_dash() {
    let mut sim = rig(Minuteman, false);
    let forward = PilotInput {
        sprint: true,
        move_forward: 1.,
        ..Default::default()
    };
    run(&mut sim, 4, forward);
    run(
        &mut sim,
        1,
        PilotInput {
            jump: true,
            ..forward
        },
    );
    let hop = run(&mut sim, 2, forward);
    assert!(hop.dash_cooldown > 0. && hop.dash_ready() && !hop.air_dashing());
    // Release and press between fixed updates while turning 90 degrees.
    let turn = -std::f32::consts::FRAC_PI_2 / sim.tuning().mouse_sensitivity;
    let dash = run(
        &mut sim,
        1,
        PilotInput {
            dash_pressed: true,
            move_forward: -1.,
            look_delta_x: turn,
            ..forward
        },
    );
    assert!(dash.air_dashing() && dash.velocity.x > 19. && dash.velocity.z.abs() < 0.001);
    let tracking = run(
        &mut sim,
        1,
        PilotInput {
            look_delta_x: -turn,
            ..Default::default()
        },
    );
    assert!(tracking.yaw.abs() < 0.001 && tracking.velocity.distance(dash.velocity) < 0.001);
    let after = run(&mut sim, 15, PilotInput::default());
    assert!(!after.dash_ready() && !after.air_dashing() && after.velocity.y < 0.);
    let spent = run(&mut sim, 1, forward);
    assert!(!spent.air_dashing());
    assert_eq!(
        sim.drain_frame_events()
            .into_iter()
            .filter(|e| matches!(e, FrameEvent::BoostDashed { .. }))
            .count(),
        2
    );
    assert!(run(&mut sim, 68, PilotInput::default()).grounded);
    run(
        &mut sim,
        1,
        PilotInput {
            jump: true,
            ..Default::default()
        },
    );
    assert!(run(&mut sim, 1, forward).air_dashing());
}

#[test]
fn neutral_press_follows_the_sights_and_a_roof_stops_the_burst() {
    let mut sim = rig(Minuteman, true);
    let pitch = -std::f32::consts::FRAC_PI_4 / sim.tuning().mouse_sensitivity;
    let id = sim.active_frame().unwrap().id;
    sim.set_frame_pose(id, Vec3::Y * 4., 0.);
    run(&mut sim, 1, PilotInput::default());
    let aim = run(
        &mut sim,
        1,
        PilotInput {
            dash_pressed: true,
            look_delta_y: pitch,
            ..Default::default()
        },
    );
    assert!(
        aim.air_dashing() && aim.velocity.y > 13. && (aim.velocity.z + aim.velocity.y).abs() < 0.01
    );
    sim.set_frame_pose(id, Vec3::Y * 5., 0.);
    run(&mut sim, 1, PilotInput::default());
    let up = run(
        &mut sim,
        1,
        PilotInput {
            jump: true,
            sprint: true,
            ..Default::default()
        },
    );
    assert!(up.velocity.y > 19. && up.velocity.z.abs() < 0.01);
    let roof = run(&mut sim, 10, PilotInput::default());
    assert!(!roof.air_dashing() && roof.position.y < 7. && roof.velocity.y < 0.);
}

#[test]
fn a_dive_ends_on_contact_and_spectre_recharges_without_landing() {
    let mut sim = rig(Spectre, false);
    run(
        &mut sim,
        65,
        PilotInput {
            jump: true,
            ..Default::default()
        },
    );
    let right = PilotInput {
        sprint: true,
        move_right: 1.,
        ..Default::default()
    };
    let first = run(&mut sim, 1, right);
    assert!(first.flying() && first.air_dashing());
    let hover = run(&mut sim, 25, PilotInput::default());
    assert!(hover.flying() && !hover.dash_ready() && !hover.air_dashing());
    assert!(!run(&mut sim, 1, right).air_dashing());
    assert!(run(&mut sim, 70, PilotInput::default()).dash_ready());
    let down = run(
        &mut sim,
        1,
        PilotInput {
            sprint: true,
            crouch: true,
            ..Default::default()
        },
    );
    assert!(down.air_dashing() && down.velocity.y < -25.);
    let stopped = run(&mut sim, 22, PilotInput::default());
    assert!(stopped.flying() && stopped.velocity.y.abs() < 0.01);
    let mut sim = rig(Minuteman, false);
    run(
        &mut sim,
        1,
        PilotInput {
            jump: true,
            ..Default::default()
        },
    );
    run(&mut sim, 12, PilotInput::default());
    let down = run(
        &mut sim,
        1,
        PilotInput {
            sprint: true,
            crouch: true,
            ..Default::default()
        },
    );
    assert!(down.air_dashing() && down.velocity.y < -19.);
    let landed = run(&mut sim, 6, PilotInput::default());
    assert!(landed.grounded && !landed.air_dashing() && landed.position.y > -0.01);
}

#[test]
fn ground_taps_launch_in_eight_directions_at_the_same_speed() {
    let mut sim = rig(Minuteman, false);
    let speed = sim.frame_variants().spec(Minuteman).dash_speed;
    for x in -1..=1 {
        for z in -1..=1 {
            let axes = vec3(x as f32, 0., z as f32);
            if axes == Vec3::ZERO {
                continue;
            }
            let burst = run(
                &mut sim,
                1,
                PilotInput {
                    dash_pressed: true,
                    move_right: axes.x,
                    move_forward: -axes.z,
                    ..Default::default()
                },
            );
            assert!(burst.boosting() && burst.grounded && !burst.air_dashing());
            assert!(burst.velocity.with_y(0.).distance(axes.normalize() * speed) < 0.001);
            run(&mut sim, 120, PilotInput::default());
        }
    }
}

#[test]
fn a_thin_wall_stops_a_head_on_air_dash_but_allows_a_glancing_slide() {
    for forward in [0., 1.] {
        let mut sim = rig(Spectre, true);
        sim.set_frame_pose(sim.active_frame().unwrap().id, Vec3::Y * 3., 0.);
        run(&mut sim, 1, PilotInput::default());
        let start = run(
            &mut sim,
            1,
            PilotInput {
                dash_pressed: true,
                move_right: 1.,
                move_forward: forward,
                ..Default::default()
            },
        );
        assert!(start.air_dashing());
        let hit = run(&mut sim, 7, PilotInput::default());
        assert!(hit.position.x > 0.8 && hit.position.x < 2.5, "{hit:?}");
        if forward == 0. {
            assert!(!hit.air_dashing() && !hit.dash_ready() && hit.velocity.y < 0.);
        } else {
            assert!(hit.air_dashing() && hit.position.z < -2.);
        }
    }
}

#[test]
fn ejecting_during_a_vertical_dash_cuts_thrust_on_the_abandoned_frame() {
    let mut sim = rig(Minuteman, false);
    let lift = PilotInput {
        jump: true,
        ..Default::default()
    };
    run(&mut sim, 10, lift);
    let up = run(
        &mut sim,
        1,
        PilotInput {
            dash_pressed: true,
            ..lift
        },
    );
    assert!(up.air_dashing() && up.velocity.y > 19.);
    sim.step(
        PilotInput {
            eject: true,
            ..Default::default()
        },
        FIXED_DT,
    );
    let free = sim.frames().into_iter().find(|f| f.id == up.id).unwrap();
    assert!(!free.boosting() && free.velocity.y <= 0.);
    assert!(sim.drain_frame_events().into_iter().any(|e| {
        matches!(e, FrameEvent::PilotEjected { launch_velocity, .. } if launch_velocity.y > 0.)
    }));
}
