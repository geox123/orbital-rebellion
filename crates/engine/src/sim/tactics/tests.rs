mod overwatch;
mod reserves;

use super::REASSESS_TICKS;
use crate::CapturePointId::{self, A, B, C};
use crate::Faction::{ContinentalMilitia, OrbitalCrown};
use crate::TacticalCommand::OrderSquadObjective;
use crate::{
    ColliderSpec, FIXED_DT, Faction, FrameEvent, FrameModelKind, HeadlessSimulation, LimbSocket,
    PilotInput, PilotTuning, SceneCollider, SectorScene, SkirmishConfig, SpawnerUnitKind,
    UnitSpawner,
};
use glam::{Quat, Vec3, vec3};
use std::{f32::consts::PI, path::Path};

fn tuning() -> PilotTuning {
    PilotTuning::from_ron_str(include_str!("../../../../../assets/tuning/pilot.ron")).unwrap()
}

fn concord(pilot_faction: Faction) -> HeadlessSimulation {
    let scene = SectorScene::load_glb(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/scenes/concord_valley.glb"),
    )
    .unwrap();
    let mut sim = HeadlessSimulation::new(&scene, tuning());
    sim.enable_skirmish(
        &scene,
        SkirmishConfig {
            pilot_faction,
            ..Default::default()
        },
    );
    sim
}

fn assigned(sim: &HeadlessSimulation, faction: Faction, zone: CapturePointId) -> (usize, usize) {
    let d = sim.skirmish.as_ref().unwrap();
    let infantry = d
        .infantry
        .iter()
        .filter(|i| i.snap.faction == faction && i.snap.objective == zone);
    let frames = d
        .bot_frames
        .iter()
        .filter(|b| b.faction == faction && b.objective == zone);
    (infantry.count(), frames.count())
}

#[test]
fn ordered_frames_pass_oncoming_traffic_and_reach_separate_posts_at_the_carrier() {
    let mut sim = concord(ContinentalMilitia);
    sim.issue_tactical_command(OrderSquadObjective(C));
    let diameter = 2. * sim.frame_tuning.capsule_radius;
    let mut pending = false;
    for _ in 0..840 {
        sim.step(PilotInput::default(), FIXED_DT);
        for bot in &sim.skirmish.as_ref().unwrap().bot_frames {
            if bot.evasion.committed() {
                pending |= !bot.evasion.maneuvering();
                assert!(!bot.coordination.busy(), "assigned during a dodge: {bot:?}");
            }
        }
        let frames = sim.bot_frames_snapshot();
        for (id, _, _, pos) in frames.iter().filter(|b| b.1 == ContinentalMilitia) {
            for (other, _, _, at) in &frames {
                assert!(
                    *other == *id || at.distance(*pos) >= diameter - 0.05,
                    "overlapping Frames {id} and {other} near {pos:?}"
                );
            }
        }
    }
    assert!(pending, "the approach must exercise delayed evasion");
    let d = sim.skirmish.as_ref().unwrap();
    for (index, bot) in d.bot_frames.iter().enumerate() {
        if bot.faction == ContinentalMilitia {
            let frame = sim.frames.iter().find(|f| f.id == bot.frame_id).unwrap();
            let (post, tolerance) = d.frame_post(index).unwrap();
            assert!(
                !frame.ground_boost && (frame.position - post).with_y(0.).length() <= tolerance,
                "missed {post:?} at tick 840: {frame:?}, {bot:?}"
            );
        }
    }
}

fn plan_at(sim: &mut HeadlessSimulation, pilot: Vec3) {
    let mut director = sim.skirmish.take().unwrap();
    director.plan_assault(sim, pilot);
    sim.skirmish = Some(director);
}

#[test]
fn crown_reassesses_the_pilots_foothold_then_reclaims_lost_ground() {
    let mut sim = concord(ContinentalMilitia);
    sim.issue_tactical_command(OrderSquadObjective(C));
    sim.step(PilotInput::default(), FIXED_DT);
    assert_eq!(assigned(&sim, OrbitalCrown, B), (10, 2));
    let d = sim.skirmish.as_mut().unwrap();
    d.zones.iter_mut().find(|z| z.id == A).unwrap().owner = Some(ContinentalMilitia);
    let carrier = d.zone_pos(C).unwrap();
    d.ai_tick_counter = REASSESS_TICKS - 1;
    plan_at(&mut sim, carrier);
    assert_eq!(assigned(&sim, OrbitalCrown, B), (10, 2));

    // The assault joins the defenders at C only at the next decision.
    let d = sim.skirmish.as_mut().unwrap();
    d.ai_tick_counter += 1;
    plan_at(&mut sim, carrier);
    assert_eq!(assigned(&sim, OrbitalCrown, C), (15, 3));
    let d = sim.skirmish.as_mut().unwrap();
    d.ai_tick_counter += REASSESS_TICKS;
    d.pilot_downed = true;
    plan_at(&mut sim, carrier);
    assert_eq!(assigned(&sim, OrbitalCrown, A), (10, 2));
    assert_eq!(assigned(&sim, ContinentalMilitia, C), (20, 3));
}

#[test]
fn mission_waves_override_reassessment_and_respect_the_crown_pilots_orders() {
    let mut sim = concord(OrbitalCrown);
    sim.issue_tactical_command(OrderSquadObjective(A));
    sim.deploy_enemy_reserves(A, B, 1, 1);
    let d = sim.skirmish.as_mut().unwrap();
    let carrier = d.zone_pos(C).unwrap();
    plan_at(&mut sim, carrier);
    assert_eq!(assigned(&sim, ContinentalMilitia, B), (5, 1));
    assert_eq!(assigned(&sim, ContinentalMilitia, A), (15, 2));
    assert_eq!(assigned(&sim, OrbitalCrown, A), (20, 4));
    sim.issue_tactical_command(OrderSquadObjective(C));
    sim.deploy_enemy_reserves(A, B, 3, 2);
    assert_eq!(assigned(&sim, ContinentalMilitia, B), (15, 2));
    assert_eq!(assigned(&sim, ContinentalMilitia, A), (5, 1));
    assert_eq!(assigned(&sim, OrbitalCrown, C), (20, 4));
}

#[test]
fn disarming_the_assault_frame_clears_the_threat_until_reinforcements_arrive() {
    let mut sim = concord(ContinentalMilitia);
    sim.deploy_enemy_reserves(C, B, 1, 1);
    let lead = sim.nearest_assault_frame(B).unwrap();
    sim.damage_frame_limb(lead.id, LimbSocket::RightArm, 5_000.);
    assert!(!sim.frame_combat_snapshot(lead.id).unwrap().downed);
    assert!(sim.nearest_assault_frame(B).is_none());
    sim.deploy_enemy_reserves(C, B, 2, 2);
    assert_ne!(sim.nearest_assault_frame(B).unwrap().id, lead.id);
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

fn bot(kind: FrameModelKind, x: f32, z: f32) -> UnitSpawner {
    let militia = kind == FrameModelKind::Minuteman;
    UnitSpawner {
        name: format!("{kind:?} {x} {z}"),
        unit: SpawnerUnitKind::Frame(kind),
        faction: if militia {
            Faction::ContinentalMilitia
        } else {
            Faction::OrbitalCrown
        },
        position: vec3(x, 0.05, z),
        yaw: if militia { PI } else { 0. },
    }
}

// No capture zones, so the firing lanes stay fixed as the simulation runs.
fn yard(others: &[UnitSpawner], wall: bool) -> HeadlessSimulation {
    firing_lane(FrameModelKind::Arbalest, others, wall)
}

fn firing_lane(kind: FrameModelKind, others: &[UnitSpawner], wall: bool) -> HeadlessSimulation {
    let mut barriers = Vec::new();
    if wall {
        barriers.push(block("Wall", vec3(0., 4., -12.), vec3(3., 4., 0.3)));
    }
    range_with_cover(kind, others, barriers)
}

fn range_with_cover(
    kind: FrameModelKind,
    others: &[UnitSpawner],
    mut colliders: Vec<SceneCollider>,
) -> HeadlessSimulation {
    colliders.insert(0, block("Floor", vec3(0., -0.5, 0.), vec3(50., 0.5, 50.)));
    let mut unit_spawners = vec![bot(kind, 0., 0.)];
    unit_spawners.extend_from_slice(others);
    let scene = SectorScene {
        colliders,
        unit_spawners,
        pilot_spawn: vec3(1.8, 0.05, -24.),
        pilot_spawn_yaw: PI,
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
    let mut sim = HeadlessSimulation::new(&scene, tuning());
    sim.enable_skirmish(&scene, SkirmishConfig::default());
    // Silence everyone except the first shooter.
    for frame in &mut sim.skirmish.as_mut().unwrap().bot_frames[1..] {
        frame.fire_cooldown = 60.;
    }
    sim
}

// The two riflemen can see each other even with a wall between them and
// the Arbalest. Use an actual volley to create the report for the Frame.
fn rifle_lane(wall: bool, enemy_frame: bool) -> HeadlessSimulation {
    let rifle = |faction, x| UnitSpawner {
        name: format!("{faction:?} rifle"),
        unit: SpawnerUnitKind::Infantry,
        faction,
        position: vec3(x, 0.05, -21.),
        yaw: 0.,
    };
    let mut others = vec![rifle(ContinentalMilitia, 0.), rifle(OrbitalCrown, 6.)];
    if enemy_frame {
        others.push(bot(FrameModelKind::Minuteman, -8., -24.));
    }
    let mut sim = yard(&others, wall);
    let d = sim.skirmish.as_mut().unwrap();
    d.bot_frames[0].fire_cooldown = 0.;
    d.bot_frames[0].reassigned = Some(300);
    d.infantry[1].snap.objective = d.bot_frames[0].objective;
    d.infantry[0].fire_cooldown = 0.;
    d.ai_tick_counter = 389;
    sim
}

fn reported_lane(wall: bool, enemy_frame: bool) -> HeadlessSimulation {
    let mut sim = rifle_lane(wall, enemy_frame);
    let d = sim.skirmish.as_mut().unwrap();
    let shots = d.step_infantry(FIXED_DT, |_, _| {}, |_, _| true);
    assert_eq!(shots.len(), 1);
    let report = d.infantry[0].rifle_contact.unwrap();
    assert_eq!(report.tick, d.ai_tick_counter);
    assert_eq!(report.muzzle, shots[0].start);
    assert_eq!(report.victim, shots[0].end);
    assert_eq!(report.objective, d.bot_frames[0].objective);
    d.ai_tick_counter += 10;
    sim
}

#[test]
fn counterfire_waits_for_an_actual_shot_and_respects_weapon_recovery() {
    let mut blocked = rifle_lane(false, false);
    let d = blocked.skirmish.as_mut().unwrap();
    let shots = d.step_infantry(FIXED_DT, |_, _| {}, |_, _| false);
    assert!(shots.is_empty() && d.infantry[0].rifle_contact.is_none());
    d.ai_tick_counter += 10;
    blocked.fire_bot_frames();
    assert!(blocked.active_tracers().is_empty());

    let mut sim = reported_lane(false, false);
    sim.fire_bot_frames();
    let d = sim.skirmish.as_ref().unwrap();
    let rifle = &d.infantry[0].snap;
    assert!(rifle.health < rifle.max_health);
    assert!(d.bot_frames[0].fire_cooldown > 0.);
    let (_, muzzle, _) = sim.frame_primary_weapon_info(sim.frames[0].id).unwrap();
    sim.fire_bot_frames();
    let [tracer] = sim.active_tracers() else {
        panic!("expected a single shot")
    };
    assert!(tracer.hit_target && tracer.start.distance(muzzle) < 0.01);
}

#[test]
fn counterfire_rejects_unrelated_or_expired_reports_and_external_orders() {
    #[track_caller]
    fn check(change: fn(&mut crate::skirmish::SectorDirector)) {
        let mut sim = reported_lane(false, false);
        change(sim.skirmish.as_mut().unwrap());
        sim.fire_bot_frames();
        assert!(sim.active_tracers().is_empty());
    }

    check(|d| d.ai_tick_counter = 391);
    check(|d| d.ai_tick_counter = 500);
    check(|d| d.bot_frames[0].reassigned = Some(395));
    check(|d| d.bot_frames[0].objective = C);
    check(|d| d.bot_frames[0].reassigned = None);
    check(|d| d.infantry[0].snap.position.x -= 10.);
    check(|d| d.infantry[0].snap.faction = OrbitalCrown);
    check(|d| d.scripted_objective = Some(A));
    let mut network = reported_lane(false, false);
    network.set_extra_pilots(&[]);
    network.fire_bot_frames();
    assert!(network.active_tracers().is_empty());
}

#[test]
fn counterfire_stops_for_cover_and_crossing_allies() {
    let mut wall = reported_lane(true, false);
    let mut ally = reported_lane(false, false);
    let mut pilot = reported_lane(false, false);
    let crossing = vec3(0., 0., -20.);
    ally.skirmish.as_mut().unwrap().infantry[1].snap.position = crossing;
    pilot.set_pilot_pose(crossing, 0., 0.);
    for sim in [&mut wall, &mut ally, &mut pilot] {
        let health = |s: &HeadlessSimulation| {
            let infantry = &s.skirmish.as_ref().unwrap().infantry;
            [infantry[0].snap.health, infantry[1].snap.health]
        };
        let before = health(sim);
        sim.fire_bot_frames();
        assert!(sim.active_tracers().is_empty());
        assert_eq!(health(sim), before);
    }
}

#[test]
fn a_visible_enemy_frame_takes_priority_over_counterfire() {
    let mut sim = reported_lane(false, true);
    sim.fire_bot_frames();
    assert_eq!(sim.active_tracers().len(), 1);
    assert!(sim.frames[1].hull < sim.frames[1].max_hull);
    let rifle = &sim.skirmish.as_ref().unwrap().infantry[0].snap;
    assert_eq!(rifle.health, rifle.max_health);
}

fn overwatch_lane(wall: bool) -> HeadlessSimulation {
    let mut sim = firing_lane(
        FrameModelKind::Spectre,
        &[bot(FrameModelKind::Minuteman, 0., -24.)],
        wall,
    );
    add_post(&mut sim);
    sim
}

fn add_post(sim: &mut HeadlessSimulation) {
    sim.skirmish
        .as_mut()
        .unwrap()
        .zones
        .push(crate::skirmish::CaptureZoneState {
            id: A,
            title: "Rise".into(),
            position: Vec3::ZERO,
            radius: 8.,
            control: 0.,
            owner: None,
        });
}

#[test]
fn a_spectre_peeks_over_cover_gives_up_capture_and_lands_before_its_next_lift() {
    let mut sim = overwatch::lane(9., 24., false);
    let mut hover = 0;
    let mut peak = 0_f32;
    let mut launches = 0;
    for _ in 0..300 {
        let before = sim.frames[0];
        let control = sim.skirmish.as_ref().unwrap().zones[0].control;
        sim.step(PilotInput::default(), FIXED_DT);
        let f = sim.frames[0];
        peak = peak.max(f.position.y);
        assert!(f.position.with_y(0.).length() < 0.1);
        if f.flying() && !before.flying() {
            launches += 1;
        }
        if f.position.y > 8. {
            assert_eq!(control, sim.skirmish.as_ref().unwrap().zones[0].control);
            if f.velocity.y.abs() < 0.1 && f.flying() {
                hover += 1;
            }
        }
    }
    assert!((9.9..=10.1).contains(&peak), "peak {peak}");
    assert_eq!(launches, 1);
    assert!(hover >= 20, "hover {hover}");
    assert!(sim.frames[1].hull < sim.frames[1].max_hull);
    assert!(sim.frames[0].grounded && !sim.frames[0].flying());
}

#[test]
fn a_spectre_with_a_clear_ground_shot_or_external_orders_stays_put() {
    let mut open = overwatch_lane(false);
    let mut mission = overwatch_lane(true);
    mission.skirmish.as_mut().unwrap().scripted_objective = Some(A);
    let mut network = overwatch_lane(true);
    network.set_extra_pilots(&[]);
    for _ in 0..120 {
        for sim in [&mut open, &mut mission, &mut network] {
            sim.step(PilotInput::default(), FIXED_DT);
            assert_eq!(sim.frames[0].lift_hold, 0.);
        }
    }
    assert!(open.frames[1].hull < open.frames[1].max_hull);
    assert_eq!(mission.frames[1].hull, mission.frames[1].max_hull);
}

#[test]
fn a_disarmed_spectre_breaks_off_its_climb_and_lands() {
    let mut sim = overwatch_lane(true);
    for _ in 0..50 {
        sim.step(PilotInput::default(), FIXED_DT);
    }
    assert!(sim.frames[0].flying());
    sim.damage_frame_limb(sim.frames[0].id, LimbSocket::RightArm, 5000.);
    advance(&mut sim);
    assert!(!sim.frames[0].flying() && sim.frames[0].grounded);
    assert_eq!(sim.frames[1].hull, sim.frames[1].max_hull);
}

fn advance(sim: &mut HeadlessSimulation) {
    for _ in 0..120 {
        sim.step(PilotInput::default(), FIXED_DT);
    }
}

fn approach(others: &[UnitSpawner], wall: bool) -> HeadlessSimulation {
    let mut sim = yard(others, wall);
    sim.skirmish
        .as_mut()
        .unwrap()
        .zones
        .push(crate::skirmish::CaptureZoneState {
            id: A,
            title: "Crossing".into(),
            position: vec3(0., 0., -44.),
            radius: 8.,
            control: 0.,
            owner: None,
        });
    sim
}

#[test]
fn a_clear_approach_sustains_ground_boost_then_brakes_at_the_post() {
    let mut sim = approach(&[], false);
    let spec = sim.frame_variants().spec(FrameModelKind::Arbalest);
    let (boost, walk) = (spec.dash_speed, spec.walk_speed);
    let mut at_speed = 0;
    let mut braking = false;
    for _ in 0..240 {
        let before = sim.frames[0].position;
        sim.step(PilotInput::default(), FIXED_DT);
        let f = sim.frames[0];
        assert!(((f.position.z - before.z) / FIXED_DT - f.velocity.z).abs() < 0.001);
        assert!(f.position.z >= -37.5 - walk * FIXED_DT);
        assert_eq!(f.dash_remaining, 0.);
        if -f.velocity.z > boost - 0.05 {
            assert!(f.ground_boost);
            at_speed += 1;
        }
        if f.position.z < -36. && f.velocity.z < -1. && !f.ground_boost {
            braking = true;
        }
    }
    assert!(at_speed > 45 && braking);
    let f = sim.frames[0];
    assert!(!f.ground_boost && f.velocity.z.abs() < 0.01 && f.position.z <= -37.5);
}

#[test]
fn a_frame_brakes_for_a_blind_corner_and_sweeps_around_the_wall() {
    let mut sim = approach(&[], true);
    let mut cleared_wall = false;
    for _ in 0..360 {
        sim.step(PilotInput::default(), FIXED_DT);
        let f = sim.frames[0];
        if (f.position.z + 12.).abs() < 0.3 {
            assert!(f.position.x.abs() >= 3. + sim.frame_tuning.capsule_radius);
            assert!(!f.ground_boost);
            cleared_wall = true;
        }
    }
    assert!(cleared_wall && sim.frames[0].position.z < -37.);
}

#[test]
fn nearby_traffic_and_scripted_or_host_control_keep_the_walking_approach() {
    let mut traffic = approach(&[bot(FrameModelKind::Vanguard, 0., -8.)], false);
    let mut scripted = approach(&[], false);
    scripted.skirmish.as_mut().unwrap().scripted_objective = Some(A);
    let mut network = approach(&[], false);
    network.set_extra_pilots(&[]);
    for _ in 0..30 {
        for sim in [&mut traffic, &mut scripted, &mut network] {
            sim.step(PilotInput::default(), FIXED_DT);
            assert!(!sim.frames[0].ground_boost);
        }
        assert_eq!(scripted.frames[0].position, network.frames[0].position);
    }
    assert!(traffic.frames[0].position.z < -2.);
}

#[test]
fn return_fire_guard_mitigates_then_exposes_an_opening_and_needs_the_shield_arm() {
    let mut sim = yard(&[bot(FrameModelKind::Minuteman, 0., -24.)], false);
    let guard = sim.frames[1].id;
    sim.skirmish.as_mut().unwrap().bot_frames[1].fire_cooldown = 0.;
    sim.step(PilotInput::default(), FIXED_DT);
    assert!(sim.frame_combats[1].shield_raised);
    let initial = sim.frames[1].hull;
    sim.damage_frame(guard, 10.);
    let guarded = sim.frames[1].hull;
    let damage = initial - guarded;
    assert!(damage > 0. && damage < 10.);
    for _ in 0..40 {
        sim.step(PilotInput::default(), FIXED_DT);
    }
    assert!(!sim.frame_combats[1].shield_raised);
    let exposed = sim.frames[1].hull;
    sim.damage_frame(guard, 10.);
    assert_eq!(exposed - sim.frames[1].hull, 10.);
    sim.damage_frame_limb(guard, LimbSocket::LeftArm, 5000.);
    sim.skirmish.as_mut().unwrap().bot_frames[1].fire_cooldown = 0.;
    sim.step(PilotInput::default(), FIXED_DT);
    assert!(!sim.frame_combats[1].shield_raised);
    assert!(!sim.frame_combats[0].shield_raised);
}

#[test]
fn arbalest_switches_to_the_visible_frame_when_a_wall_blocks_the_nearer_one() {
    let mut sim = yard(
        &[
            bot(FrameModelKind::Minuteman, 0., -24.),
            bot(FrameModelKind::Minuteman, 18., -24.),
        ],
        true,
    );
    advance(&mut sim);
    assert_eq!(sim.frames[1].hull, sim.frames[1].max_hull);
    assert!(sim.frames[2].hull < sim.frames[2].max_hull);
}

#[test]
fn arbalest_waits_for_a_friendly_frame_to_clear_the_firing_lane() {
    let mut sim = yard(
        &[
            bot(FrameModelKind::Minuteman, 0., -24.),
            bot(FrameModelKind::Vanguard, 0.4, -18.),
        ],
        false,
    );
    advance(&mut sim);
    assert!(sim.drain_frame_combat_events().is_empty());
    let escort = sim.frames[2].id;
    sim.set_frame_pose(escort, vec3(12., 0.05, -18.), 0.);
    advance(&mut sim);
    assert!(sim.frames[1].hull < sim.frames[1].max_hull);
}

#[test]
fn multiplayer_leaves_frame_fire_to_the_host() {
    let mut sim = yard(&[bot(FrameModelKind::Minuteman, 0., -24.)], false);
    sim.set_extra_pilots(&[]);
    advance(&mut sim);
    assert!(sim.drain_frame_combat_events().is_empty());
}

#[test]
fn victory_cancels_a_ready_frame_shot() {
    let mut sim = yard(&[bot(FrameModelKind::Minuteman, 0., -24.)], false);
    sim.skirmish.as_mut().unwrap().bot_frames[0].fire_cooldown = 0.;
    sim.deduct_faction_tickets(Faction::ContinentalMilitia, 1_000.);
    advance(&mut sim);
    assert!(sim.drain_frame_combat_events().is_empty());
}

#[test]
fn the_star_fort_prototype_stays_under_finale_control() {
    let mut sim = yard(&[], false);
    let id = sim.spawn_frame(FrameModelKind::Prototype, vec3(0., 0.05, -24.), PI);
    sim.enable_star_fort_finale(id, crate::finale::FinaleConfig::default());
    sim.step(
        PilotInput {
            interact: true,
            ..Default::default()
        },
        FIXED_DT,
    );
    assert_eq!(sim.active_frame().unwrap().id, id);
    advance(&mut sim);
    let hero = sim.active_frame().unwrap();
    assert_eq!(hero.hull, hero.max_hull);
}

#[test]
fn a_captured_frame_takes_only_knox_orders_and_charges_the_new_owner() {
    let mut sim = yard(&[bot(FrameModelKind::Vanguard, 0., -24.)], false);
    let captured = sim.frames[1].id;
    sim.step(
        PilotInput {
            interact: true,
            ..Default::default()
        },
        FIXED_DT,
    );
    assert_eq!(sim.active_frame().unwrap().id, captured);
    assert_eq!(sim.frame_owner_faction(captured), Some(ContinentalMilitia));
    sim.step(
        PilotInput {
            eject: true,
            ..Default::default()
        },
        FIXED_DT,
    );
    assert!(sim.knox.is_autonomous_frame(captured));
    assert_eq!(sim.frame_owner_faction(captured), Some(ContinentalMilitia));
    assert!(!sim.bot_frames_snapshot().iter().any(|b| b.0 == captured));
    sim.skirmish.as_mut().unwrap().bot_frames[1].fire_cooldown = 0.;
    sim.step(PilotInput::default(), FIXED_DT);
    assert_eq!(
        sim.skirmish.as_ref().unwrap().bot_frames[1].fire_cooldown,
        0.
    );
    let before = sim.skirmish_snapshot().unwrap();
    sim.damage_frame(captured, 5000.);
    let after = sim.skirmish_snapshot().unwrap();
    assert_eq!(
        before.militia_tickets - after.militia_tickets,
        crate::FRAME_TICKET_COST
    );
    assert_eq!(before.crown_tickets, after.crown_tickets);
    assert!(sim.snapshot().has_lantern_core);
}

#[test]
fn a_fatal_bot_shot_ejects_the_pilot_and_preserves_the_launch_velocity() {
    let mut sim = yard(&[], false);
    let id = sim.spawn_frame(FrameModelKind::Minuteman, vec3(0., 0.05, -24.), PI);
    sim.step(
        PilotInput {
            interact: true,
            ..Default::default()
        },
        FIXED_DT,
    );
    let pilot_frame = sim.active_frame().unwrap();
    assert_eq!(pilot_frame.id, id);
    sim.damage_frame(id, pilot_frame.hull - 1.);
    for _ in 0..120 {
        sim.step(PilotInput::default(), FIXED_DT);
        if sim.frame_combat_snapshot(id).unwrap().downed {
            break;
        }
    }
    assert!(sim.frame_combat_snapshot(id).unwrap().downed);
    let pilot = sim.snapshot();
    assert_eq!(pilot.active_frame_id, None);
    assert!(pilot.has_lantern_core);
    assert!(matches!(
        sim.knox_snapshot().state,
        crate::KnoxCoreState::CarriedByPilot { .. }
    ));
    assert!(pilot.velocity.y > 0. && !pilot.grounded);
    assert!(sim.drain_frame_events().iter().any(|event| matches!(
        event,
        FrameEvent::PilotEjected { frame_id, launch_velocity }
            if *frame_id == id && *launch_velocity == pilot.velocity
    )));
}

fn exchange(kind: FrameModelKind, cover: Vec<SceneCollider>) -> HeadlessSimulation {
    let mut sim = range_with_cover(kind, &[bot(FrameModelKind::Minuteman, 0., -24.)], cover);
    let d = sim.skirmish.as_mut().unwrap();
    d.zones.push(crate::skirmish::CaptureZoneState {
        id: A,
        title: "Test post".into(),
        position: Vec3::ZERO,
        radius: 8.,
        control: 0.,
        owner: None,
    });
    d.bot_frames[1].fire_cooldown = 0.;
    sim
}

#[test]
fn a_confirmed_volley_triggers_one_delayed_air_dash_and_a_return_to_post() {
    let mut sim = exchange(FrameModelKind::Vanguard, vec![]);
    let mut launches = 0;
    let mut peak = 0_f32;
    for tick in 0..220 {
        let before = sim.frames[0];
        sim.step(PilotInput::default(), FIXED_DT);
        let f = sim.frames[0];
        assert!(f.hull < f.max_hull);
        peak = peak.max(f.position.y);
        if tick < 14 {
            assert!(f.grounded && !f.boosting() && f.position.x.abs() < 0.01);
        }
        if f.air_dashing() {
            launches += usize::from(!before.air_dashing());
            assert!(f.velocity.x.abs() > 15. && f.velocity.y > 5.);
            assert!(f.yaw.abs() < 0.5, "must still face the firing lane");
        }
    }
    assert_eq!(launches, 1);
    assert!((3.0..5.).contains(&peak));
    let f = sim.frames[0];
    assert!(f.grounded && !f.boosting() && f.position.with_y(0.).length() <= 6.5);
}

#[test]
fn low_clearance_and_heavy_frames_choose_ground_dashes() {
    let roof = block("Roof", vec3(0., 8.5, 0.), vec3(14., 0.5, 4.));
    for mut sim in [
        exchange(FrameModelKind::Spectre, vec![roof]),
        exchange(FrameModelKind::Aegis, vec![]),
        exchange(FrameModelKind::Arbalest, vec![]),
    ] {
        let mut moved = false;
        for _ in 0..75 {
            sim.step(PilotInput::default(), FIXED_DT);
            let f = sim.frames[0];
            moved |= f.boosting() && f.velocity.x.abs() > 10.;
            assert!(f.grounded && !f.air_dashing() && !f.flying());
        }
        assert!(moved, "{:?}", sim.frames[0].kind);
    }
}

#[test]
fn the_escape_sweep_rejects_a_thin_wall_then_tries_the_other_side() {
    for sign in [-1., 1.] {
        let wall = block("Screen", vec3(sign * 3.5, 5., 0.), vec3(0.04, 5., 3.));
        let mut sim = exchange(FrameModelKind::Vanguard, vec![wall]);
        for _ in 0..46 {
            sim.step(PilotInput::default(), FIXED_DT);
        }
        assert!(sim.frames[0].position.x * sign < -3.);
    }
}

#[test]
fn retasking_or_disarming_a_spectre_cuts_its_pass_short() {
    for disarm in [false, true] {
        let mut sim = exchange(FrameModelKind::Spectre, vec![]);
        for _ in 0..50 {
            sim.step(PilotInput::default(), FIXED_DT);
        }
        let f = sim.frames[0];
        assert!(f.flying() && f.air_dashing());
        if disarm {
            sim.damage_frame_limb(f.id, LimbSocket::RightArm, 5000.);
        } else {
            let d = sim.skirmish.as_mut().unwrap();
            let mut next = d.zones[0].clone();
            next.id = B;
            next.position.x = 15.;
            d.zones.push(next);
            d.bot_frames[0].objective = B;
        }
        sim.step(PilotInput::default(), FIXED_DT);
        let interrupted = sim.frames[0];
        assert!(!interrupted.flying() && !interrupted.air_dashing());
        advance(&mut sim);
        assert!(sim.frames[0].grounded);
    }
}

#[test]
fn hostile_fire_is_required_and_repeated_hits_never_delay_the_response() {
    use crate::sim::CombatHitTarget;
    let mut sim = overwatch_lane(false);
    let id = sim.frames[0].id;
    let target = Some(CombatHitTarget::FrameLimb {
        frame_id: id,
        socket: LimbSocket::Core,
    });
    let muzzle = vec3(2., 5., -25.);
    for tick in 0..48 {
        if tick < 10 {
            sim.apply_ranged_hit(None, 1., muzzle, None);
            sim.apply_ranged_hit(target, 1., muzzle, Some(OrbitalCrown));
        } else {
            sim.apply_ranged_hit(target, 1., muzzle, None);
        }
        sim.step(PilotInput::default(), FIXED_DT);
        if tick < 24 {
            assert!(!sim.frames[0].boosting() && sim.frames[0].grounded);
        }
    }
    assert!(sim.frames[0].flying());
}

#[test]
fn incoming_fire_does_not_override_external_orders_or_push_through_blocked_lanes() {
    let mut mission = exchange(FrameModelKind::Spectre, vec![]);
    mission.skirmish.as_mut().unwrap().scripted_objective = Some(A);
    let mut network = exchange(FrameModelKind::Spectre, vec![]);
    network.set_extra_pilots(&[]);
    let mut blocked = exchange(
        FrameModelKind::Spectre,
        vec![
            block("Right", vec3(3., 4., 0.), vec3(0.1, 4., 3.)),
            block("Left", vec3(-3., 4., 0.), vec3(0.1, 4., 3.)),
        ],
    );
    for sim in [&mut mission, &mut network, &mut blocked] {
        let id = sim.frames[0].id;
        let hit = Some(crate::sim::CombatHitTarget::FrameLimb {
            frame_id: id,
            socket: LimbSocket::Core,
        });
        sim.apply_ranged_hit(hit, 1., vec3(0., 4., -30.), None);
        for _ in 0..120 {
            sim.step(PilotInput::default(), FIXED_DT);
            let f = sim.frames[0];
            assert!(!f.boosting() && f.grounded && f.position.x.abs() < 0.01);
        }
    }
}

fn first_cover_pair() -> (HeadlessSimulation, u32, u32) {
    let mut sim = concord(ContinentalMilitia);
    sim.issue_tactical_command(OrderSquadObjective(B));
    for _ in 0..900 {
        sim.step(PilotInput::default(), FIXED_DT);
        if let Some((cover, flank)) = sim
            .skirmish
            .as_ref()
            .unwrap()
            .bot_frames
            .iter()
            .filter(|b| b.faction == ContinentalMilitia)
            .find_map(|b| {
                b.coordination
                    .partner()
                    .filter(|(_, moving)| !moving)
                    .map(|(id, _)| (b.frame_id, id))
            })
        {
            return (sim, cover, flank);
        }
    }
    panic!("no covering pair in the opening fight");
}

#[test]
fn one_frame_holds_and_fires_while_its_partner_changes_angle_inside_the_zone() {
    let (mut sim, cover, flank) = first_cover_pair();
    let at = |s: &HeadlessSimulation, id| s.frames.iter().find(|f| f.id == id).unwrap().position;
    let anchor = at(&sim, cover);
    let start = at(&sim, flank);
    let mut displacement = 0_f32;
    let mut firing = false;
    assert!(matches!(
        sim.squad_report().unwrap().action,
        Some(crate::SquadAction::Supporting { .. })
    ));
    for _ in 0..160 {
        sim.step(PilotInput::default(), FIXED_DT);
        let d = sim.skirmish.as_ref().unwrap();
        if !d
            .bot_frames
            .iter()
            .any(|b| b.frame_id == cover && b.coordination.busy())
        {
            break;
        }
        let zone = d.zones.iter().find(|z| z.id == B).unwrap();
        assert!(zone.contains(at(&sim, flank)));
        assert!(at(&sim, cover).distance(anchor) < 0.5);
        displacement = displacement.max(at(&sim, flank).distance(start));
        let (_, muzzle, _) = sim.frame_primary_weapon_info(cover).unwrap();
        firing |= sim
            .active_tracers()
            .iter()
            .any(|t| t.hit_target && t.age == FIXED_DT && t.start.distance(muzzle) < 0.01);
    }
    assert!(
        displacement > 3. && firing,
        "moved {displacement}, supporting fire {firing}"
    );
}

#[test]
fn a_new_order_or_disabled_gun_releases_both_members_of_the_pair() {
    for retask in [false, true] {
        let (mut sim, cover, flank) = first_cover_pair();
        if retask {
            sim.issue_tactical_command(OrderSquadObjective(A));
        } else {
            sim.damage_frame_limb(cover, LimbSocket::RightArm, 5000.);
        }
        sim.step(PilotInput::default(), FIXED_DT);
        for bot in &sim.skirmish.as_ref().unwrap().bot_frames {
            if bot.frame_id == cover || bot.frame_id == flank {
                assert!(bot.coordination.partner().is_none());
                assert_eq!(bot.objective, if retask { A } else { B });
            }
        }
    }
}

#[test]
fn a_captured_or_powered_down_target_releases_the_pair_and_stops_fire() {
    for captured in [true, false] {
        let (mut sim, cover, flank) = first_cover_pair();
        let target = sim
            .skirmish
            .as_ref()
            .unwrap()
            .bot_frames
            .iter()
            .find(|b| b.frame_id == cover)
            .unwrap()
            .coordination
            .focus()
            .unwrap();
        if captured {
            sim.set_frame_owner_faction(target, Some(ContinentalMilitia));
        } else {
            sim.set_frame_power(target, crate::ChassisPowerState::Inert);
        }
        let i = sim.frames.iter().position(|f| f.id == target).unwrap();
        sim.step(PilotInput::default(), FIXED_DT);
        let d = sim.skirmish.as_ref().unwrap();
        for bot in &d.bot_frames {
            if bot.frame_id == cover || bot.frame_id == flank {
                assert!(!sim.bot_enemy(d, bot, i));
                assert!(bot.coordination.partner().is_none());
            }
        }
    }
}

#[test]
fn a_damaged_frame_opens_distance_without_abandoning_its_order() {
    let mut sim = concord(ContinentalMilitia);
    sim.issue_tactical_command(OrderSquadObjective(B));
    for _ in 0..1800 {
        sim.step(PilotInput::default(), FIXED_DT);
        let Some(crate::SquadAction::Withdraw(kind)) = sim.squad_report().unwrap().action else {
            continue;
        };
        let find = |s: &HeadlessSimulation| {
            s.frames.iter().copied().find(|f| {
                f.kind == kind
                    && s.skirmish
                        .as_ref()
                        .unwrap()
                        .bot_frames
                        .iter()
                        .any(|b| b.frame_id == f.id && b.coordination.withdrawing())
            })
        };
        let f = find(&sim).unwrap();
        let threat = sim
            .skirmish
            .as_ref()
            .unwrap()
            .bot_frames
            .iter()
            .find(|b| b.frame_id == f.id)
            .unwrap()
            .coordination
            .aim()
            .unwrap();
        let distance = |p: Vec3| (p - threat).with_y(0.).length();
        let mut opened = 0_f32;
        for _ in 0..165 {
            sim.step(PilotInput::default(), FIXED_DT);
            let Some(now) = find(&sim) else { break };
            opened = opened.max(distance(now.position) - distance(f.position));
        }
        assert!(opened > 1., "withdrawal gain {opened} for {kind:?}");
        assert!(find(&sim).is_none());
        assert_eq!(sim.squad_report().unwrap().zone, B);
        return;
    }
    panic!("no withdrawal under sustained fire");
}
