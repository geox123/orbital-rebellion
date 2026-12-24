use super::*;
use crate::TacticalCommand::OrderSquadObjective;
use std::path::Path;

fn concord() -> HeadlessSimulation {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let scene = SectorScene::load_glb(assets.join("scenes/concord_valley.glb")).unwrap();
    let tuning = PilotTuning::load_ron(assets.join("tuning/pilot.ron")).unwrap();
    let mut sim = HeadlessSimulation::new(&scene, tuning);
    sim.enable_skirmish(&scene, SkirmishConfig::default());
    sim.issue_tactical_command(OrderSquadObjective(CapturePointId::B));
    sim
}

#[test]
fn a_second_order_keeps_one_shield_with_the_column_in_both_directions() {
    use crate::{DualScaleNavMaps, TacticalCommand::OrderSquadObjective};
    use CapturePointId::{A, C};
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let scene = SectorScene::load_glb(assets.join("scenes/concord_valley.glb")).unwrap();
    let nav = DualScaleNavMaps::load_files(
        assets.join("nav/concord_valley_pilot.nav"),
        assets.join("nav/concord_valley_frame.nav"),
    )
    .unwrap();
    for (pilot_faction, home, target) in [
        (Faction::OrbitalCrown, C, A),
        (Faction::ContinentalMilitia, A, C),
    ] {
        let tuning = PilotTuning::load_ron(assets.join("tuning/pilot.ron")).unwrap();
        let mut sim = HeadlessSimulation::new(&scene, tuning).with_nav_maps(nav.clone());
        sim.enable_skirmish(
            &scene,
            SkirmishConfig {
                pilot_faction,
                ..Default::default()
            },
        );
        sim.issue_tactical_command(OrderSquadObjective(home));
        for _ in 0..1800 {
            sim.step(PilotInput::default(), FIXED_DT);
        }
        sim.issue_tactical_command(OrderSquadObjective(target));
        let start = sim.skirmish.as_ref().unwrap().ai_tick_counter;
        let (mut ticks, mut combined, mut spearhead) = (0, false, false);
        for tick in 0..1200 {
            if tick == 150 {
                sim.issue_tactical_command(OrderSquadObjective(target));
            }
            sim.step(PilotInput::default(), FIXED_DT);
            let report = sim.squad_report().unwrap();
            spearhead |= tick < 8 * 60 && report.frames_in_zone > 0;
            combined |= report.in_zone >= 5 && report.frames_in_zone >= 2;
            let d = sim.skirmish.as_ref().unwrap();
            let mut leaders = d
                .bot_frames
                .iter()
                .filter(|b| b.faction == pilot_faction && b.escort.active());
            if let Some(b) = leaders.next() {
                assert!(leaders.next().is_none());
                assert_eq!(b.escort.followers, [None; 2]);
                assert_eq!(b.covering_move(d.ai_tick_counter), Some(start));
                assert!(b.covering_move(start + 25 * 60).is_none());
                let i = sim.frames.iter().position(|f| f.id == b.frame_id).unwrap();
                ticks += usize::from(
                    raised_shield(&sim.frame_combats[i]) && sim.frames[i].velocity.length() > 1.,
                );
            }
        }
        assert!(
            spearhead && combined && ticks >= 120,
            "{pilot_faction:?} early Frame {spearhead}, arrival {combined}, covered {ticks}"
        );
    }
}

#[test]
fn cover_is_directional_and_ends_at_the_boot() {
    let mut sim = concord();
    let i = sim
        .frames
        .iter()
        .position(|f| f.kind == FrameModelKind::Minuteman)
        .unwrap();
    let pos = Vec3::new(0., 0., 120.);
    sim.frames[i].position = pos;
    sim.frames[i].grounded = true;
    sim.frames[i].yaw = 0.;
    let leg = pos + Vec3::new(0.95, 1.25, 0.);
    let a = leg - Vec3::Z * 5.;
    let b = leg + Vec3::Z * 5.;
    assert!(sim.legs_block_shot(a, b));
    assert!(sim.legs_block_shot(b, a));
    assert!(!sim.legs_block_shot(a, leg - Vec3::Z));
    assert!(!sim.legs_block_shot(a - Vec3::X, b - Vec3::X));
    assert!(!sim.legs_block_shot(a + Vec3::X, b + Vec3::X));
    assert!(!sim.legs_block_shot(a + Vec3::Y * 3., b + Vec3::Y * 3.));
    sim.frames[i].grounded = false;
    assert!(!sim.legs_block_shot(a, b));
}

#[test]
fn an_opening_escort_stays_close_then_releases_and_rejoins_the_order() {
    let mut sim = concord();
    let mut covered_ticks = [0; 2];
    let mut last_pair = Vec::new();
    for tick in 0..180 {
        sim.step(PilotInput::default(), FIXED_DT);
        let d = sim.skirmish.as_ref().unwrap();
        let plan = sim.escort_plan(d);
        if tick > OPENING_TICKS {
            assert!(plan.slots.is_empty());
        }
        let mut pair = Vec::new();
        let mut covered = [false; 2];
        for (i, &(id, target)) in plan.slots.iter().enumerate() {
            assert!(plan.slots[..i].iter().all(|(other, _)| *other != id));
            let b = d.infantry.iter().find(|b| b.snap.id == id).unwrap();
            // Recomputing after the tick can include a soldier who just
            // entered reach. Only count settled followers on the actual lane.
            if !b.path.is_empty() || b.snap.position.distance(target) > 0.35 {
                continue;
            }
            let from = b.snap.position + Vec3::Y * 1.25;
            let protected = d
                .bot_frames
                .iter()
                .filter(|f| f.escort.active() && f.faction == b.snap.faction)
                .any(|f| {
                    let frame = sim.frames.iter().find(|c| c.id == f.frame_id).unwrap();
                    let forward = yaw_basis(frame.yaw).0;
                    frame.position.distance(b.snap.position) < 4.
                        && sim.legs_block_shot(from + forward * 6., from)
                });
            if protected {
                pair.push(id);
                covered[usize::from(b.snap.faction == Faction::OrbitalCrown)] = true;
            }
        }
        if !pair.is_empty() {
            last_pair = pair;
        }
        for (count, protected) in covered_ticks.iter_mut().zip(covered) {
            *count += i32::from(protected);
        }
    }
    assert!(
        covered_ticks.iter().all(|&count| count >= 30),
        "only {covered_ticks:?} ticks behind a moving Frame"
    );
    let d = sim.skirmish.as_ref().unwrap();
    assert!(last_pair.iter().all(|id| {
        let b = d.infantry.iter().find(|b| b.snap.id == *id).unwrap();
        b.snap.objective == CapturePointId::B && !b.path.is_empty()
    }));
}

#[test]
fn orders_scatter_and_external_control_take_priority_over_following() {
    let mut sim = concord();
    let idx = (0..60)
        .find_map(|_| {
            sim.step(PilotInput::default(), FIXED_DT);
            let d = sim.skirmish.as_ref().unwrap();
            d.bot_frames
                .iter()
                .position(|b| b.escort.active() && b.objective == CapturePointId::B)
        })
        .expect("no escort established on the approach to B");
    let mut d = sim.skirmish.take().unwrap();
    assert!(sim.escort_guard(&d, idx, FIXED_DT).is_some());
    d.multiplayer_managed = true;
    assert!(sim.escort_guard(&d, idx, FIXED_DT).is_none());
    d.multiplayer_managed = false;
    d.scripted_objective = Some(CapturePointId::B);
    assert!(sim.escort_guard(&d, idx, FIXED_DT).is_none());
    d.scripted_objective = None;
    for bot in &mut d.infantry {
        bot.snap.objective = CapturePointId::C;
    }
    assert!(sim.escort_guard(&d, idx, FIXED_DT).is_none());
    for bot in &mut d.infantry {
        bot.snap.objective = CapturePointId::B;
        bot.scatter = Some(crate::skirmish::Scatter {
            remaining: 1.,
            direction: Vec3::X,
            fall_speed: 0.,
        });
    }
    assert!(sim.escort_guard(&d, idx, FIXED_DT).is_none());
}

#[test]
fn both_slots_stay_within_a_running_step_through_left_and_right_turns() {
    for kind in [FrameModelKind::Minuteman, FrameModelKind::Vanguard] {
        for route in [Vec3::X, -Vec3::X] {
            let mut yaw = 0.;
            let desired = (-route.x).atan2(-route.z);
            let mut alignment = 0.;
            for tick in 0..120 {
                let planned = route * Escort::PACE * FIXED_DT;
                let turn = Escort {
                    start_yaw: yaw,
                    yaw: escort_yaw(kind, yaw, desired, planned, FIXED_DT),
                    ..Default::default()
                };
                let step = if tick < 12 { Vec3::ZERO } else { planned };
                let next = turn.facing(kind, step, FIXED_DT);
                for (a, b) in offsets(yaw, kind).into_iter().zip(offsets(next, kind)) {
                    assert!((step + b - a).length() <= RUN_SPEED * FIXED_DT + 1e-5);
                }
                let dot = yaw_basis(next).0.dot(route);
                assert!(dot + 1e-5 >= alignment);
                alignment = dot;
                yaw = next;
            }
            assert!(alignment > 0.999);
        }
    }
}

#[test]
fn a_passerby_cannot_steal_a_lane_and_new_orders_cancel_the_run() {
    let mut sim = concord();
    for _ in 0..60 {
        sim.step(PilotInput::default(), FIXED_DT);
    }
    let mut d = sim.skirmish.take().unwrap();
    let idx = d
        .bot_frames
        .iter()
        .position(|b| b.escort.active() && b.faction == d.config.pilot_faction)
        .unwrap();
    let bot = &d.bot_frames[idx];
    let f = sim.frames.iter().find(|f| f.id == bot.frame_id).unwrap();
    let lane = bot
        .escort
        .followers
        .iter()
        .position(Option::is_some)
        .unwrap();
    let id = bot.escort.followers[lane].unwrap();
    let aim = f.position + offsets(f.yaw, f.kind)[lane];
    let rifleman = d.infantry.iter_mut().find(|b| b.snap.id == id).unwrap();
    assert!(rifleman.rejoin_distance > 0.);
    rifleman.snap.position = aim - yaw_basis(f.yaw).0 * 1.;
    let passerby = d
        .infantry
        .iter_mut()
        .find(|b| {
            b.snap.faction == bot.faction
                && b.snap.objective == bot.objective
                && !bot.escort.followers.contains(&Some(b.snap.id))
        })
        .unwrap();
    passerby.snap.position = aim;
    let closer_id = passerby.snap.id;
    assert_eq!(
        sim.escort_guard(&d, idx, FIXED_DT).unwrap().followers[lane],
        Some(id)
    );
    d.infantry
        .iter_mut()
        .find(|b| b.snap.id == id)
        .unwrap()
        .snap
        .alive = false;
    assert_eq!(
        sim.escort_guard(&d, idx, FIXED_DT).unwrap().followers[lane],
        Some(closer_id)
    );
    d.order_squad(CapturePointId::C);
    assert!(!d.bot_frames[idx].escort.active());
    assert!(
        d.infantry
            .iter()
            .filter(|b| b.snap.faction == d.config.pilot_faction)
            .all(|b| b.rejoin_distance == 0.)
    );
}

#[test]
fn a_released_rifleman_recovers_only_the_lost_ground() {
    let mut sim = concord();
    for _ in 0..OPENING_TICKS {
        sim.step(PilotInput::default(), FIXED_DT);
    }
    let d = sim.skirmish.as_ref().unwrap();
    let rifleman = d
        .infantry
        .iter()
        .filter(|b| b.snap.faction == d.config.pilot_faction)
        .max_by(|a, b| a.rejoin_distance.total_cmp(&b.rejoin_distance))
        .unwrap();
    let mut last = rifleman.snap.position;
    let id = rifleman.snap.id;
    let lost = rifleman.rejoin_distance;
    assert!(lost > 2. && lost <= 4. * (RUN_SPEED - INFANTRY_MOVE_SPEED));
    let mut recovered = 0.;
    for _ in 0..250 {
        sim.step(PilotInput::default(), FIXED_DT);
        let b = sim
            .skirmish
            .as_ref()
            .unwrap()
            .infantry
            .iter()
            .find(|b| b.snap.id == id)
            .unwrap();
        let step = (b.snap.position - last).with_y(0.).length();
        assert!(step <= RUN_SPEED * FIXED_DT + 1e-5);
        recovered += (step - INFANTRY_MOVE_SPEED * FIXED_DT).max(0.);
        last = b.snap.position;
    }
    assert!(
        (recovered - lost).abs() < 0.01,
        "recovered {recovered} of {lost} m"
    );
}

#[test]
fn a_guard_can_fire_forward_without_turning_the_lane_toward_a_flanker() {
    let mut sim = concord();
    for _ in 0..60 {
        sim.step(PilotInput::default(), FIXED_DT);
    }
    let d = sim.skirmish.as_mut().unwrap();
    for bot in &mut d.bot_frames {
        bot.fire_cooldown = 5.;
    }
    let guard = d
        .bot_frames
        .iter_mut()
        .find(|b| b.escort.active() && b.faction == d.config.pilot_faction)
        .unwrap();
    let id = guard.frame_id;
    guard.fire_cooldown = 0.;
    let enemy = d
        .bot_frames
        .iter()
        .find(|b| b.faction != d.config.pilot_faction)
        .unwrap()
        .frame_id;
    let pos = Vec3::new(0., 0.05, 80.);
    let yaw = std::f32::consts::PI;
    sim.set_frame_pose(id, pos, yaw);
    sim.set_frame_pose(enemy, pos + Vec3::X * 18., 0.);
    let hp = |sim: &HeadlessSimulation| sim.frames.iter().find(|f| f.id == enemy).unwrap().hull;
    let before = hp(&sim);
    sim.fire_bot_frames();
    assert_eq!(hp(&sim), before);
    let idx = sim.frames.iter().position(|f| f.id == id).unwrap();
    assert_eq!(sim.frames[idx].yaw, yaw);
    sim.set_frame_pose(enemy, pos + Vec3::new(3., 0., 18.), 0.);
    sim.skirmish
        .as_mut()
        .unwrap()
        .bot_frames
        .iter_mut()
        .find(|b| b.frame_id == id)
        .unwrap()
        .fire_cooldown = 0.;
    sim.fire_bot_frames();
    assert!(hp(&sim) < before);
    assert_eq!(sim.frames[idx].yaw, yaw);
    assert_eq!(sim.frame_combats[idx].yaw, yaw);
}

#[test]
fn crossing_the_centerline_briefly_does_not_swap_sides() {
    let mut sim = concord();
    for _ in 0..60 {
        sim.step(PilotInput::default(), FIXED_DT);
    }
    let mut d = sim.skirmish.take().unwrap();
    let idx = d
        .bot_frames
        .iter()
        .position(|b| b.faction == d.config.pilot_faction && b.escort.active())
        .unwrap();
    let bot = &mut d.bot_frames[idx];
    let f = sim.frames.iter().find(|f| f.id == bot.frame_id).unwrap();
    let id = bot.escort.followers.into_iter().flatten().next().unwrap();
    let (forward, side) = yaw_basis(f.yaw);
    bot.escort.followers = [None, Some(id)];
    for b in &mut d.infantry {
        if b.snap.id == id {
            b.snap.position = f.position - forward * TRAIL - side * 0.05;
        } else {
            b.snap.alive = false;
        }
    }
    let escort = sim.escort_guard(&d, idx, FIXED_DT).unwrap();
    assert_eq!(escort.followers, [None, Some(id)]);
}
