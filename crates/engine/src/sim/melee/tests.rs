use super::*;
use glam::vec3;
use std::f32::consts::PI;
use std::path::Path;

fn setup() -> (SectorScene, HeadlessSimulation) {
    with_chassis(FrameModelKind::IronwallSapper)
}

fn with_chassis(kind: FrameModelKind) -> (SectorScene, HeadlessSimulation) {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let mut scene = SectorScene::load_glb(assets.join("scenes/colonial_courtyard.glb")).unwrap();
    scene
        .frame_spawns
        .iter_mut()
        .find(|s| s.position.x == 9.)
        .unwrap()
        .kind = kind;
    let pilot = PilotTuning::load_ron(assets.join("tuning/pilot.ron")).unwrap();
    let mut sim = HeadlessSimulation::new(&scene, pilot);
    sim.set_pilot_pose(vec3(8., 0.05, 18.), 0., 0.);
    sim.step(
        PilotInput {
            interact: true,
            ..Default::default()
        },
        FIXED_DT,
    );
    assert_eq!(sim.active_frame().unwrap().kind, kind);
    (scene, sim)
}

fn coast(sim: &mut HeadlessSimulation, n: usize) {
    for _ in 0..n {
        sim.step(PilotInput::default(), FIXED_DT)
    }
}

fn tap(sim: &mut HeadlessSimulation, input: PilotInput) {
    sim.set_melee_input(false, true);
    sim.step(input, FIXED_DT);
}

#[test]
fn assault_tap_draws_once_connects_with_the_frame_and_stows_before_firing() {
    for kind in [FrameModelKind::Minuteman, FrameModelKind::Vanguard] {
        let (_, mut sim) = with_chassis(kind);
        let id = sim.active_frame().unwrap().id;
        let target = sim.spawn_frame(FrameModelKind::Aegis, vec3(9., 0.055, 14.8), PI);
        let initial = sim.frame_combat_snapshot(id).unwrap().primary_weapon;
        for tick in 1..=98 {
            sim.set_melee_input(false, tick == 1);
            sim.step(
                PilotInput {
                    fire: tick % 2 == 1,
                    ..Default::default()
                },
                FIXED_DT,
            );
            let lift = match tick {
                1..=24 => tick as f32 / 24.,
                25..=72 => 1.,
                _ => (98 - tick) as f32 / 26.,
            };
            if tick < 98 {
                let (owner, actual) = sim.belt_tool_pose().unwrap();
                assert_eq!(owner, id);
                assert!((actual - lift).abs() < 1e-5, "{kind:?} {tick} {actual}");
            }
            assert!(sim.active_tracers().is_empty());
            let hits = sim.drain_melee_hits();
            assert_eq!(hits.len(), usize::from(tick == 38), "{kind:?} {tick}");
            if tick == 38 {
                assert_eq!(sim.melee_pose().unwrap().phase, 0.50);
                assert!(sim.stagger(target) > 0.);
                assert!(!hits[0].blocked);
            }
        }
        let defender = sim.frames().into_iter().find(|f| f.id == target).unwrap();
        assert!(defender.hull < defender.max_hull);
        assert!(sim.belt_tool_pose().is_none() && sim.melee_pose().is_none());
        assert_eq!(
            sim.frame_combat_snapshot(id).unwrap().primary_weapon,
            initial
        );
        sim.step(
            PilotInput {
                fire: true,
                ..Default::default()
            },
            FIXED_DT,
        );
        assert_eq!(sim.active_tracers().len(), 1);
    }
}

#[test]
fn combo_keeps_the_tool_drawn_and_a_late_tap_reverses_holstering() {
    let (_, mut sim) = with_chassis(FrameModelKind::Minuteman);
    for tick in 1..=144 {
        sim.set_melee_input(false, matches!(tick, 1 | 41 | 72));
        coast(&mut sim, 1);
        if (24..=144).contains(&tick) {
            assert_eq!(sim.belt_tool_pose().unwrap().1, 1.);
        }
        if let Some(kind) = match tick {
            38 => Some(MeleeKind::Swing),
            69 => Some(MeleeKind::Return),
            105 => Some(MeleeKind::Finisher),
            _ => None,
        } {
            let pose = sim.melee_pose().unwrap();
            assert_eq!((pose.kind, pose.phase), (kind, 0.50));
        }
    }
    coast(&mut sim, 13);
    assert!((sim.belt_tool_pose().unwrap().1 - 0.50).abs() < 1e-5);
    tap(&mut sim, PilotInput::default());
    assert!((sim.belt_tool_pose().unwrap().1 - (0.5 + 1. / 24.)).abs() < 1e-5);
    coast(&mut sim, 11);
    assert_eq!(sim.belt_tool_pose().unwrap().1, 1.);
    assert_eq!(sim.melee_pose().unwrap().phase, 0.);
}

#[test]
fn losing_the_tool_arm_cancels_contact_but_the_other_arm_is_optional() {
    for (kind, tool, spare) in [
        (
            FrameModelKind::Minuteman,
            LimbSocket::RightArm,
            LimbSocket::LeftArm,
        ),
        (
            FrameModelKind::Vanguard,
            LimbSocket::LeftArm,
            LimbSocket::RightArm,
        ),
    ] {
        let (_, mut sim) = with_chassis(kind);
        let id = sim.active_frame().unwrap().id;
        sim.spawn_frame(FrameModelKind::Aegis, vec3(9., 0.055, 14.8), PI);
        sim.damage_frame_limb(id, spare, 10_000.);
        tap(&mut sim, PilotInput::default());
        coast(&mut sim, 37);
        assert_eq!(sim.drain_melee_hits().len(), 1);
        tap(&mut sim, PilotInput::default());
        coast(&mut sim, 25);
        sim.damage_frame_limb(id, tool, 10_000.);
        assert!(sim.melee_pose().is_none() && sim.belt_tool_pose().is_none());
        tap(&mut sim, PilotInput::default());
        coast(&mut sim, 40);
        assert!(sim.melee_pose().is_none() && sim.belt_tool_pose().is_none());
        assert!(sim.drain_melee_hits().is_empty());
    }
}

#[test]
fn shield_bash_waits_for_the_axe_to_return_and_grafting_cancels_the_draw() {
    let (_, mut sim) = with_chassis(FrameModelKind::Vanguard);
    let id = sim.active_frame().unwrap().id;
    tap(&mut sim, PilotInput::default());
    coast(&mut sim, 56);
    tap(
        &mut sim,
        PilotInput {
            shield_block: true,
            ..Default::default()
        },
    );
    assert!(!sim.frame_combat_snapshot(id).unwrap().shield_raised);
    coast(&mut sim, 25);
    assert!(sim.belt_tool_pose().is_none());
    assert_eq!(sim.melee_pose().unwrap().kind, MeleeKind::Bash);
    coast(&mut sim, 1);
    assert!(sim.frame_combat_snapshot(id).unwrap().shield_raised);
    coast(&mut sim, 27);
    tap(&mut sim, PilotInput::default());
    coast(&mut sim, 12);
    assert!(sim.belt_tool_pose().is_some());
    sim.step(
        PilotInput {
            graft: true,
            ..Default::default()
        },
        FIXED_DT,
    );
    assert!(sim.melee_pose().is_none() && sim.belt_tool_pose().is_none());
}

#[test]
fn eject_down_reload_and_network_authority_clear_the_draw() {
    for interrupt in ["eject", "down", "reload", "network"] {
        let (scene, mut sim) = with_chassis(FrameModelKind::Minuteman);
        tap(&mut sim, PilotInput::default());
        coast(&mut sim, 27);
        assert!(sim.belt_tool_pose().is_some());
        match interrupt {
            "eject" => sim.step(
                PilotInput {
                    eject: true,
                    ..Default::default()
                },
                FIXED_DT,
            ),
            "down" => sim.damage_frame(sim.active_frame().unwrap().id, 10_000.),
            "reload" => sim.reload_scene(&scene),
            "network" => {
                sim.enable_skirmish(&scene, SkirmishConfig::default());
                sim.skirmish.as_mut().unwrap().multiplayer_managed = true;
                coast(&mut sim, 1);
            }
            _ => unreachable!(),
        }
        assert!(
            sim.melee_pose().is_none() && sim.belt_tool_pose().is_none(),
            "{interrupt}"
        );
    }
}

#[test]
fn full_charge_holds_the_front_wall_until_contact_then_dashes_through_rear() {
    let (_, mut sim) = setup();
    for t in 0..56 {
        sim.set_melee_input(true, t == 0);
        sim.step(PilotInput::default(), FIXED_DT);
    }
    let pose = sim.melee_pose().unwrap();
    assert!(pose.charging && pose.charge >= 0.999 && pose.phase == 0.30);
    coast(&mut sim, 5);
    assert!(sim.broken_cover().is_empty());
    coast(&mut sim, 1);
    assert_eq!(sim.melee_pose().unwrap().phase, 0.50);
    assert_eq!(sim.broken_cover().len(), 1);
    assert_eq!(sim.broken_cover()[0].name, "BreachHouseFront");
    let hits = sim.drain_melee_hits();
    assert_eq!(hits.len(), 1);
    assert!(hits[0].breached && hits[0].power > 1.);
    coast(&mut sim, 16);
    for i in 0..23 {
        sim.step(
            PilotInput {
                move_forward: 1.,
                ..Default::default()
            },
            FIXED_DT,
        );
        assert!(sim.broken_cover().len() == 1, "t+{i}");
    }
    tap(
        &mut sim,
        PilotInput {
            move_forward: 1.,
            sprint: true,
            ..Default::default()
        },
    );
    assert!(sim.melee_pose().unwrap().boosted);
    for _ in 0..15 {
        sim.step(
            PilotInput {
                move_forward: 1.,
                ..Default::default()
            },
            FIXED_DT,
        );
    }
    assert_eq!(
        sim.broken_cover().len(),
        3,
        "{:?}",
        sim.active_frame().unwrap().position
    );
    assert_eq!(sim.broken_cover()[1].name, "BreachHouseBack");
    assert_eq!(sim.broken_cover()[2].name, "BreachHouseRoof");
    assert_eq!(sim.drain_melee_hits().len(), 1);
}

#[test]
fn every_frame_can_power_through_an_intact_wall_at_full_charge() {
    let (mut scene, mut sim) = setup();
    for kind in FrameModelKind::ROSTER_ALL {
        scene
            .frame_spawns
            .iter_mut()
            .find(|s| s.position.x == 9.)
            .unwrap()
            .kind = kind;
        sim.reload_scene(&scene);
        sim.set_pilot_pose(vec3(8., 0.05, 18.), 0., 0.);
        sim.step(
            PilotInput {
                interact: true,
                ..Default::default()
            },
            FIXED_DT,
        );
        assert_eq!(sim.active_frame().unwrap().kind, kind);
        for n in 0..48 {
            sim.set_melee_input(true, n == 0);
            coast(&mut sim, 1);
        }
        assert!(sim.broken_cover().is_empty());
        coast(&mut sim, 6);
        assert_eq!(sim.broken_cover().len(), 1, "{kind:?}");
        assert_eq!(sim.broken_cover()[0].name, "BreachHouseFront");
        assert!(sim.drain_melee_hits()[0].breached);
    }
}

#[test]
fn lunge_stops_short_of_a_guard_and_cannot_fire_through_the_strike() {
    let (_, mut sim) = setup();
    let target = sim.spawn_frame(FrameModelKind::Aegis, vec3(9., 0.055, 14.8), PI);
    sim.set_frame_shield_raised(target, true);
    tap(
        &mut sim,
        PilotInput {
            sprint: true,
            fire: true,
            ..Default::default()
        },
    );
    coast(&mut sim, 13);
    assert!(sim.active_frame().unwrap().position.z > 17.6);
    assert!(sim.active_tracers().is_empty());
    let hits = sim.drain_melee_hits();
    assert_eq!(hits.len(), 1);
    assert!(hits[0].blocked);
    assert_eq!(sim.stagger(target), 0.);
    assert!(sim.broken_cover().is_empty());
}

#[test]
fn quick_attack_buffers_a_return_and_finisher_then_resets() {
    let (_, mut sim) = setup();
    tap(&mut sim, PilotInput::default());
    coast(&mut sim, 13);
    assert_eq!(sim.melee_pose().unwrap().phase, 0.50);
    tap(&mut sim, PilotInput::default());
    coast(&mut sim, 19);
    assert_eq!(sim.melee_pose().unwrap().kind, MeleeKind::Return);
    coast(&mut sim, 12);
    tap(&mut sim, PilotInput::default());
    coast(&mut sim, 17);
    assert_eq!(sim.melee_pose().unwrap().kind, MeleeKind::Finisher);
    coast(&mut sim, 77);
    assert!(sim.melee_pose().is_none());
    tap(&mut sim, PilotInput::default());
    assert_eq!(sim.melee_pose().unwrap().kind, MeleeKind::Swing);
}

#[test]
fn a_wall_protects_the_target_behind_it_and_a_miss_causes_no_false_hit() {
    let (_, mut sim) = setup();
    sim.set_frame_pose(sim.active_frame().unwrap().id, vec3(9., 0.05, 15.), 0.);
    let target = sim.spawn_frame(FrameModelKind::Vanguard, vec3(9., 0.05, 11.5), PI);
    tap(&mut sim, PilotInput::default());
    coast(&mut sim, 34);
    let hits = sim.drain_melee_hits();
    assert_eq!(hits.len(), 1);
    assert!(hits[0].breached);
    assert_eq!(sim.stagger(target), 0.);
    sim.sync_pilot_pose_keep_state(sim.snapshot().position, PI / 2., 0.);
    sim.set_frame_pose(sim.active_frame().unwrap().id, vec3(9., 0.05, 15.), PI / 2.);
    tap(&mut sim, PilotInput::default());
    coast(&mut sim, 34);
    assert!(sim.drain_melee_hits().is_empty());
}

#[test]
fn bash_respects_shield_facing_but_staggers_even_on_block() {
    let mut received = Vec::new();
    for (yaw, blocked) in [(PI, true), (0., false)] {
        let (_, mut sim) = setup();
        let target = sim.spawn_frame(FrameModelKind::Aegis, vec3(9., 0.055, 14.8), yaw);
        sim.set_frame_shield_raised(target, true);
        tap(
            &mut sim,
            PilotInput {
                shield_block: true,
                ..Default::default()
            },
        );
        assert_eq!(sim.melee_pose().unwrap().kind, MeleeKind::Bash);
        coast(&mut sim, 8);
        let hits = sim.drain_melee_hits();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].blocked, blocked);
        assert!(sim.stagger(target) > 0.);
        let frame = sim.frames.iter().find(|f| f.id == target).unwrap();
        received.push(frame.max_hull - frame.hull);
        coast(&mut sim, 36);
        assert_eq!(sim.stagger(target), 0.);
    }
    assert!(received[0] > 0. && received[0] < received[1] * 0.5);
}

#[test]
fn plunge_releases_once_on_landing() {
    let (_, mut sim) = setup();
    tap(
        &mut sim,
        PilotInput {
            jump: true,
            ..Default::default()
        },
    );
    assert_eq!(sim.melee_pose().unwrap().kind, MeleeKind::Plunge);
    let mut count = 0;
    for _ in 0..65 {
        coast(&mut sim, 1);
        if !sim.drain_melee_hits().is_empty() {
            assert!(sim.active_frame().unwrap().grounded);
            assert_eq!(sim.melee_pose().unwrap().phase, 0.50);
            count += 1;
        }
    }
    assert_eq!(count, 1);
    assert_eq!(sim.broken_cover().len(), 1);
}

#[test]
fn arm_loss_ejection_and_reload_cancel_attacks_and_network_sessions_ignore_them() {
    let (scene, mut sim) = setup();
    tap(&mut sim, PilotInput::default());
    sim.damage_frame_limb(sim.active_frame().unwrap().id, LimbSocket::RightArm, 10000.);
    coast(&mut sim, 15);
    assert!(sim.melee_pose().is_none());
    assert!(sim.broken_cover().is_empty());
    tap(
        &mut sim,
        PilotInput {
            shield_block: true,
            ..Default::default()
        },
    );
    assert_eq!(sim.melee_pose().unwrap().kind, MeleeKind::Bash);
    sim.step(
        PilotInput {
            eject: true,
            ..Default::default()
        },
        FIXED_DT,
    );
    assert!(sim.melee_pose().is_none());
    sim.reload_scene(&scene);
    assert!(sim.drain_melee_hits().is_empty());

    let (scene, mut sim) = setup();
    sim.enable_skirmish(&scene, SkirmishConfig::default());
    sim.skirmish.as_mut().unwrap().multiplayer_managed = true;
    tap(&mut sim, PilotInput::default());
    assert!(sim.melee_pose().is_none());
    coast(&mut sim, 34);
    assert!(sim.broken_cover().is_empty());
}
