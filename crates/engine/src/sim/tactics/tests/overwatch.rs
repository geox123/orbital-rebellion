//! A single stationary shooter, one silent target and measured cover.
use super::*;

pub(super) fn lane(top: f32, distance: f32, beam: bool) -> HeadlessSimulation {
    let mut cover = vec![block(
        "Wall",
        vec3(0., top * 0.5, -distance * 0.5),
        vec3(3., top * 0.5, 0.3),
    )];
    if beam {
        cover.push(block("Lip", vec3(1.2, 8.5, 0.), vec3(0.3, 0.5, 3.)));
    }
    let mut sim = range_with_cover(
        FrameModelKind::Spectre,
        &[bot(FrameModelKind::Minuteman, 0., -distance)],
        cover,
    );
    add_post(&mut sim);
    sim
}

#[derive(Debug, Default)]
struct Flight {
    peak: f32,
    launched: Option<usize>,
    hit: Option<usize>,
    landed: Option<usize>,
    airborne: usize,
    absent: usize,
}

fn observe(sim: &mut HeadlessSimulation) -> Flight {
    let mut flight = Flight::default();
    for tick in 1..=210 {
        sim.step(PilotInput::default(), FIXED_DT);
        let frame = sim.frames[0];
        flight.peak = flight.peak.max(frame.position.y);
        if frame.lift_hold > 0. {
            flight.launched.get_or_insert(tick);
        }
        if sim.frames[1].hull < sim.frames[1].max_hull {
            flight.hit.get_or_insert(tick);
        }
        if !frame.grounded {
            flight.airborne += 1;
        } else if flight.airborne > 2 && frame.lift_hold == 0. {
            flight.landed.get_or_insert(tick);
        }
        if !sim.skirmish.as_ref().unwrap().zones[0].within_capture_height(frame.position) {
            flight.absent += 1;
        }
    }
    flight
}

#[test]
fn overwatch_uses_the_lowest_clear_tier_then_returns_to_the_post() {
    for (top, height) in [(6., 4.), (8., 7.75), (9., 10.), (10.8, 14.), (12.5, 18.)] {
        let mut sim = lane(top, 24., false);
        let flight = observe(&mut sim);
        println!("wall {top} m: {flight:?}");
        assert!((flight.peak - height).abs() < 0.15, "{flight:?}");
        assert!(flight.launched.unwrap() < flight.hit.unwrap());
        assert!(flight.hit.unwrap() < flight.landed.unwrap());
        assert_eq!(flight.absent > 0, height > 8.);
        assert!(sim.frames[0].grounded && sim.frames[0].hop_cooldown > 0.);
    }
}

#[test]
fn overwatch_checks_the_whole_body_range_and_flight_ceiling_before_spending_lift() {
    let mut ceiling = lane(9., 24., false);
    ceiling.spawn_pos.y = -41.;
    for mut sim in [
        lane(6., 24., true),
        lane(8., 44.9, false),
        lane(15., 24., false),
        ceiling,
    ] {
        let flight = observe(&mut sim);
        println!("blocked: {flight:?}");
        assert!(
            flight.launched.is_none() && flight.hit.is_none(),
            "{flight:?}"
        );
        assert_eq!(sim.frames[0].hop_cooldown, 0.);
    }
}

#[test]
fn overwatch_keeps_a_contested_post_even_on_offset_ground() {
    let contest = |sim: &mut HeadlessSimulation| sim.set_pilot_pose(vec3(-6., 0.05, 0.), 0., 0.);
    let mut slope = lane(7., 24., false);
    slope.skirmish.as_mut().unwrap().zones[0].position.y = -2.;
    contest(&mut slope);
    let low = observe(&mut slope);
    println!("uphill: {low:?}");
    assert!(
        (low.peak - 5.75).abs() < 0.06 && low.hit.is_some() && low.absent == 0,
        "{low:?}"
    );
    assert!(slope.skirmish.as_ref().unwrap().zones[0].control < 0.);

    let mut high = lane(10.8, 24., false);
    contest(&mut high);
    assert!(observe(&mut high).launched.is_none());
    assert_eq!(high.frames[0].hop_cooldown, 0.);
    high.set_pilot_pose(vec3(-12., 0.05, 0.), 0., 0.);
    for _ in 0..40 {
        high.step(PilotInput::default(), FIXED_DT);
    }
    assert!(high.frames[0].position.y > 8.);
    contest(&mut high);
    for _ in 0..10 {
        high.step(PilotInput::default(), FIXED_DT);
    }
    assert!(high.frames[0].velocity.y < 0.);
    advance(&mut high);
    assert!(high.frames[0].grounded);
}

#[test]
fn overwatch_stops_when_a_script_or_network_takes_control_mid_climb() {
    for network in [false, true] {
        let mut sim = lane(12.5, 24., false);
        for _ in 0..48 {
            sim.step(PilotInput::default(), FIXED_DT);
        }
        let before = sim.frames[0];
        assert!(before.flying() && before.velocity.y > 0.);
        if network {
            sim.set_extra_pilots(&[]);
        } else {
            sim.skirmish.as_mut().unwrap().scripted_objective = Some(A);
        }
        sim.step(PilotInput::default(), FIXED_DT);
        assert_eq!(sim.frames[0].lift_hold, 0.);
        assert!(sim.frames[0].position.y <= before.position.y);
        advance(&mut sim);
        assert!(sim.frames[0].grounded);
    }
}

#[test]
fn overwatch_breaks_off_a_lost_target_without_refunding_cooldown() {
    let mut sim = lane(12.5, 24., false);
    for _ in 0..48 {
        sim.step(PilotInput::default(), FIXED_DT);
    }
    assert!(sim.frames[0].flying());
    sim.frames[1].power = super::super::ChassisPowerState::Inert;
    for _ in 0..15 {
        sim.step(PilotInput::default(), FIXED_DT);
    }
    assert!(sim.frames[0].velocity.y < 0.);
    advance(&mut sim);
    assert!(sim.frames[0].grounded && sim.frames[0].hop_cooldown > 0.);
    assert_eq!(sim.frames[1].hull, sim.frames[1].max_hull);
}
