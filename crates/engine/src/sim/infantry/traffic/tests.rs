use super::super::tests::firing_lane;
use super::*;

// Hold the goals fixed in a real, flat physics scene. Each pair starts
// at the same speed and distance from the intersection.
fn crossing(other: Vec3, reverse: bool) -> [Vec3; 2] {
    let (sim, mut d) = firing_lane(20.);
    let dispatcher = DefaultQueryDispatcher;
    let queries = sim.environment_query_pipeline(&dispatcher);
    d.infantry.truncate(2);
    let center = Vec3::new(4., 0., 1.275);
    let offsets = [Vec3::X * 4., other];
    let ids = [d.infantry[0].snap.id, d.infantry[1].snap.id];
    for (b, offset) in d.infantry.iter_mut().zip(offsets) {
        b.snap.position = center - offset;
        b.path = vec![center + offset];
        b.velocity = offset.normalize_or_zero() * INFANTRY_MOVE_SPEED;
    }
    if reverse {
        d.infantry.reverse();
    }
    for tick in 1..=135 {
        let mut traffic = Traffic::snapshot(&sim, &d);
        for b in &mut d.infantry {
            let delta = (b.path[0] - b.snap.position).with_y(0.);
            let preferred = delta.clamp_length_max(INFANTRY_MOVE_SPEED * FIXED_DT) / FIXED_DT;
            b.velocity = if delta.length() < 0.05 {
                Vec3::ZERO
            } else {
                traffic.steer(&queries, b, preferred, FIXED_DT)
            };
            assert!(b.velocity.length() <= INFANTRY_MOVE_SPEED + 0.0001);
            b.snap.position = walk(&queries, b.snap.position, b.velocity * FIXED_DT).unwrap();
        }
        let a = d.infantry[0].snap.position;
        let b = d.infantry[1].snap.position;
        assert!(
            (a - b).with_y(0.).length() >= DIAMETER,
            "tick {tick}: {a} {b}"
        );
    }
    let positions = ids.map(|id| {
        d.infantry
            .iter()
            .find(|b| b.snap.id == id)
            .unwrap()
            .snap
            .position
    });
    for (pos, offset) in positions.into_iter().zip(offsets) {
        assert!(
            (pos - center - offset).with_y(0.).length() < 0.05,
            "missed goal at {pos}, expected {}",
            center + offset
        );
    }
    positions
}

#[test]
fn head_on_riflemen_pass_and_regain_their_routes() {
    crossing(-Vec3::X * 4., false);
}

#[test]
fn crossing_traffic_gives_the_same_result_in_reverse_roster_order() {
    let other = Vec3::Z * 4.;
    assert_eq!(crossing(other, false), crossing(other, true));
}

#[test]
fn a_stationary_teammate_can_keep_their_post() {
    crossing(Vec3::ZERO, false);
}

#[test]
fn scripted_and_networked_orders_use_the_existing_route() {
    let (sim, mut d) = firing_lane(20.);
    let dispatcher = DefaultQueryDispatcher;
    let queries = sim.environment_query_pipeline(&dispatcher);
    let v = Vec3::X * INFANTRY_MOVE_SPEED;
    d.infantry.truncate(2);
    d.infantry[0].snap.position = Vec3::ZERO;
    d.infantry[1].snap.position = Vec3::X;
    let steer = |d: &SectorDirector| {
        Traffic::snapshot(&sim, d).steer(&queries, &d.infantry[0], v, FIXED_DT)
    };
    assert_ne!(steer(&d), v);
    d.multiplayer_managed = true;
    assert_eq!(steer(&d), v);
    d.multiplayer_managed = false;
    d.scripted_objective = Some(CapturePointId::B);
    assert_eq!(steer(&d), v);
}

#[test]
fn reinforcements_use_a_free_friendly_pad_and_keep_their_home() {
    let (_, mut d) = firing_lane(20.);
    // Two incoming riflemen, one defender on their usual pad. Two other
    // defenders have already advanced, leaving their pads available.
    for (i, b) in d.infantry.iter_mut().enumerate() {
        b.home = Vec3::X * [0., 0., 0., 3., -3., 1.5][i];
        b.snap.alive = i >= 2;
        b.snap.position = Vec3::X * [0., 0., 0., 8., -8., 15.][i];
    }
    let step = |d: &mut SectorDirector| d.step_infantry(FIXED_DT, |_, _| {}, |_, _| false);
    step(&mut d);
    for (b, x) in d.infantry.iter().zip([3., -3.]) {
        assert!(b.snap.alive);
        assert_eq!(b.snap.position, Vec3::X * x);
        assert_eq!(b.home, Vec3::ZERO);
    }
    // If every friendly pad remains blocked, retry as soon as one clears.
    d.infantry[0].snap.alive = false;
    d.infantry[3].snap.position = Vec3::X * 3.;
    step(&mut d);
    assert!(!d.infantry[0].snap.alive);
    d.infantry[2].snap.position = Vec3::Z * 2.;
    step(&mut d);
    assert!(d.infantry[0].snap.alive);
    assert_eq!(d.infantry[0].snap.position, Vec3::ZERO);
}

fn step_guard(sim: &HeadlessSimulation, d: &mut SectorDirector) -> Vec3 {
    let dispatcher = DefaultQueryDispatcher;
    let queries = sim.environment_query_pipeline(&dispatcher);
    let mut t = Traffic::snapshot(sim, d);
    let b = &mut d.infantry[0];
    let start = b.snap.position;
    sim.advance_infantry(&queries, b, &d.zones[0], FIXED_DT, true, &mut t);
    b.velocity = (b.snap.position - start).with_y(0.) / FIXED_DT;
    assert!(b.velocity.length() <= INFANTRY_MOVE_SPEED + 1e-3);
    b.snap.position
}

#[test]
fn a_guard_clears_a_landing_but_keeps_the_post_during_a_flyover() {
    let (mut sim, mut d) = firing_lane(20.);
    d.infantry.truncate(1);
    let post = d.infantry[0].snap.position;
    sim.spawn_frame(FrameModelKind::Minuteman, post + Vec3::Y * 6., 0.);
    sim.frames[0].grounded = false;
    sim.frames[0].velocity.y = -8.;
    assert_eq!(step_guard(&sim, &mut d), post);
    sim.frames[0].position.y = 2.;
    sim.frames[0].velocity.y = 4.;
    assert_eq!(step_guard(&sim, &mut d), post);
    sim.frames[0].velocity.y = -8.;
    assert!(step_guard(&sim, &mut d).distance(post) > 0.08);
}

#[test]
fn a_guard_at_the_edge_of_the_bank_yields_to_a_courier_then_returns() {
    for direction in [Vec3::X, Vec3::NEG_X] {
        let (mut sim, mut d) = firing_lane(7.6);
        d.infantry.truncate(1);
        let post = d.infantry[0].snap.position;
        let speed = 8.3;
        let start = post - direction * 6. - Vec3::Z * 0.1;
        sim.spawn_frame(
            FrameModelKind::RangerCourier,
            start,
            (-direction.x).atan2(0.),
        );
        sim.frames[0].grounded = true;
        sim.frames[0].velocity = direction * speed;
        let mut nearest = f32::INFINITY;
        let mut furthest = 0_f32;
        for tick in 1..=120 {
            let at = start + direction * (tick as f32 * speed * FIXED_DT);
            sim.frames[0].position = at;
            let pos = step_guard(&sim, &mut d);
            nearest = nearest.min(pos.distance(at));
            furthest = furthest.max(post.z - pos.z);
            assert!(pos.z <= post.z + 0.4);
        }
        println!("bank minimum distance {nearest}, step {furthest}");
        assert!(
            nearest > 1.78 && furthest > 1.78,
            "nearest {nearest}, step {furthest}"
        );
        assert!(post.distance(d.infantry[0].snap.position) <= 0.18);
    }
}

#[test]
fn a_parked_frame_displaces_a_guard_once_then_releases_the_post() {
    let (mut sim, mut d) = firing_lane(20.);
    d.infantry.truncate(1);
    let post = d.infantry[0].snap.position;
    sim.spawn_frame(FrameModelKind::Minuteman, post, 0.);
    sim.frames[0].grounded = true;
    for _ in 0..60 {
        step_guard(&sim, &mut d);
    }
    let clear = d.infantry[0].snap.position;
    assert!((1.75..2.).contains(&post.distance(clear)));
    for _ in 0..5 * 60 {
        assert_eq!(step_guard(&sim, &mut d), clear);
    }
    sim.frames[0].position += Vec3::Z * 10.;
    for _ in 0..60 {
        step_guard(&sim, &mut d);
    }
    assert!(d.infantry[0].snap.position.distance(post) <= 0.18);
}

#[test]
fn a_guard_recovers_facing_without_overriding_aim_or_travel() {
    let (_, mut d) = firing_lane(20.);
    let zone = &d.zones[0];
    for (team, sign) in [
        (Faction::ContinentalMilitia, 1.),
        (Faction::OrbitalCrown, -1.),
    ] {
        let b = &mut d.infantry[0];
        b.snap.faction = team;
        b.snap.position = zone.position;
        let away = sign * std::f32::consts::FRAC_PI_2;
        b.snap.yaw = away;
        b.holding_aim = true;
        face_approach(b, zone, FIXED_DT, 1, |_, _, _| false);
        assert_eq!(b.snap.yaw, away);
        b.holding_aim = false;
        b.velocity = Vec3::X;
        face_approach(b, zone, FIXED_DT, 1, |_, _, _| false);
        assert_eq!(b.snap.yaw, away);
        b.velocity = Vec3::ZERO;
        for _ in 0..55 {
            let yaw = b.snap.yaw;
            face_approach(b, zone, FIXED_DT, 1, |_, _, _| false);
            assert!((b.snap.yaw - yaw).abs() <= 3.501_f32.to_radians());
        }
        assert!(-sign * b.snap.yaw.sin() > 0.999);
    }
}

#[test]
fn only_operational_friendly_frames_on_the_ground_move_guards() {
    let (mut sim, mut d) = firing_lane(20.);
    let bot = &d.infantry[0];
    let post = bot.snap.position;
    sim.spawn_frame(FrameModelKind::Vanguard, post, 0.);
    sim.frames[0].grounded = true;
    let displacement = |sim: &HeadlessSimulation, d: &SectorDirector| {
        Traffic::snapshot(sim, d).parked_step(&d.infantry[0], post, &d.zones[0])
    };
    assert!(displacement(&sim, &d).is_none());
    sim.spawn_frame(FrameModelKind::Minuteman, post, 0.);
    sim.frames[1].grounded = false;
    assert!(displacement(&sim, &d).is_none());
    sim.frames[1].grounded = true;
    assert!(displacement(&sim, &d).is_some());
    d.multiplayer_managed = true;
    assert!(displacement(&sim, &d).is_none());
    d.multiplayer_managed = false;
    d.scripted_objective = Some(CapturePointId::B);
    assert!(displacement(&sim, &d).is_none());
    d.scripted_objective = None;
    sim.frame_combats[1].downed = true;
    assert!(displacement(&sim, &d).is_none());
}
