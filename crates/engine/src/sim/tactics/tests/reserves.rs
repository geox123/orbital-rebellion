use super::*;
use crate::ChassisPowerState;

// Station each row at its post. The Pilot's side holds the Mill.
fn posts(pilot: Faction) -> (HeadlessSimulation, Vec<usize>) {
    let mut sim = concord(pilot);
    let away = if pilot == ContinentalMilitia {
        OrbitalCrown
    } else {
        ContinentalMilitia
    };
    let mut d = sim.skirmish.take().unwrap();
    d.plan_assault(&sim, d.zone_pos(B).unwrap());
    d.ai_tick_counter = REASSESS_TICKS;
    for z in &mut d.zones {
        z.owner = Some(if z.id == B { pilot } else { away });
    }
    let post = |side, id| {
        d.zones
            .iter()
            .find(|z| z.id == if side == pilot { B } else { id })
            .unwrap()
            .position
    };
    for rifle in &mut d.infantry {
        rifle.snap.position = post(rifle.snap.faction, rifle.snap.objective);
    }
    let mut slots = vec![];
    for bot in &d.bot_frames {
        let i = sim
            .frames
            .iter()
            .position(|f| f.id == bot.frame_id)
            .unwrap();
        sim.frames[i].position = post(bot.faction, bot.objective);
        sim.frames[i].grounded = true;
        if bot.faction == away {
            slots.push(i);
        }
    }
    sim.skirmish = Some(d);
    sim.damage_frame(sim.frames[slots[0]].id, 5000.);
    (sim, slots)
}

fn decide(sim: &mut HeadlessSimulation) -> Option<u32> {
    let mill = sim.skirmish.as_ref().unwrap().zone_pos(B).unwrap();
    plan_at(sim, mill);
    sim.skirmish.as_mut().unwrap().ai_tick_counter += REASSESS_TICKS;
    sim.nearest_assault_frame(B).map(|f| f.id)
}

#[test]
fn both_factions_replace_a_lost_pair_without_reassigning_the_riflemen() {
    for pilot in [ContinentalMilitia, OrbitalCrown] {
        let (mut sim, slots) = posts(pilot);
        let patrol = sim.frames[slots[2]].id;
        let surviving = sim.frames[slots[1]].id;
        assert_eq!(decide(&mut sim), Some(surviving));
        let d = sim.skirmish.as_ref().unwrap();
        assert_ne!(
            d.bot_frames
                .iter()
                .find(|b| b.frame_id == patrol)
                .unwrap()
                .objective,
            B
        );
        sim.damage_frame_limb(surviving, LimbSocket::RightArm, 5000.);
        assert_eq!(decide(&mut sim), Some(patrol));
        let d = sim.skirmish.as_ref().unwrap();
        assert_eq!(
            d.bot_frames
                .iter()
                .filter(|b| b.faction != pilot && b.objective == B)
                .count(),
            3
        );
        for zone in [A, C] {
            assert_eq!(
                d.infantry
                    .iter()
                    .filter(|b| b.snap.faction != pilot && b.snap.objective == zone)
                    .count(),
                5
            );
        }
    }
}

#[test]
fn carrier_releases_one_reserve_keeps_its_route_then_recalls_on_a_breach() {
    let (mut sim, slots) = posts(ContinentalMilitia);
    sim.damage_frame(sim.frames[slots[1]].id, 5000.);
    let reserve = sim.frames[slots[3]].id;
    let d = sim.skirmish.as_mut().unwrap();
    let bridge = d.zone_pos(A).unwrap();
    let base = d.zone_pos(C).unwrap();
    let intruder = d
        .infantry
        .iter()
        .position(|b| b.snap.faction == ContinentalMilitia)
        .unwrap();
    d.infantry[intruder].snap.position = bridge;
    assert_eq!(decide(&mut sim), Some(reserve));
    let d = sim.skirmish.as_mut().unwrap();
    d.infantry[intruder].snap.alive = false;
    let bot = d
        .bot_frames
        .iter_mut()
        .find(|b| b.frame_id == reserve)
        .unwrap();
    bot.path.push(bridge);
    sim.frames[slots[3]].grounded = false;
    assert_eq!(decide(&mut sim), Some(reserve));
    let d = sim.skirmish.as_mut().unwrap();
    let bot = d.bot_frames.iter().find(|b| b.frame_id == reserve).unwrap();
    assert_eq!(bot.path, vec![bridge]);
    assert_eq!(bot.reassigned, Some(REASSESS_TICKS));
    let id = d
        .bot_frames
        .iter()
        .find(|b| b.faction == ContinentalMilitia)
        .unwrap()
        .frame_id;
    let raider = sim.frames.iter().position(|f| f.id == id).unwrap();
    sim.frames[raider].position = base + Vec3::Y * 20.;
    assert_eq!(decide(&mut sim), Some(reserve));
    sim.frames[raider].position = base;
    assert_eq!(decide(&mut sim), None);
    assert_eq!(assigned(&sim, OrbitalCrown, C), (5, 1));

    // One quiet reassessment after a raid cannot pull the guard straight back out.
    sim.frames[raider].position = bridge;
    sim.frames[slots[3]].grounded = true;
    assert_eq!(decide(&mut sim), None);
    assert_eq!(decide(&mut sim), Some(reserve));
}

#[test]
fn losing_the_column_does_not_empty_a_post_or_launch_an_unfit_reserve() {
    let setup = || {
        let (mut sim, slots) = posts(OrbitalCrown);
        sim.damage_frame(sim.frames[slots[1]].id, 5000.);
        (sim, slots[2])
    };
    for zone in [A, B, C] {
        let (mut sim, _) = setup();
        let d = sim.skirmish.as_mut().unwrap();
        for b in d
            .infantry
            .iter_mut()
            .filter(|b| b.snap.faction == ContinentalMilitia && b.snap.objective == zone)
            .skip(1)
        {
            b.snap.alive = false;
        }
        assert_eq!(decide(&mut sim), None);
    }
    let (mut sim, i) = setup();
    sim.frames[i].grounded = false;
    assert_eq!(decide(&mut sim), None);
    sim.frames[i].grounded = true;
    sim.frames[i].occupied_by_pilot = true;
    assert_eq!(decide(&mut sim), None);
    sim.frames[i].occupied_by_pilot = false;
    let power = sim.frames[i].power;
    sim.frames[i].power = ChassisPowerState::Inert;
    assert_eq!(decide(&mut sim), None);
    sim.frames[i].power = power;
    sim.frames[i].hull = 0.30 * sim.frames[i].max_hull;
    assert_eq!(decide(&mut sim), None);
    sim.frames[i].hull = sim.frames[i].max_hull;
    assert_eq!(decide(&mut sim), Some(sim.frames[i].id));
}
