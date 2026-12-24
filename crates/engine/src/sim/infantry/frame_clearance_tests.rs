//! Check the actual Crown column against grounded shin boxes independently
//! of the shape and prediction horizon used for steering.
use super::*;
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Default, Debug)]
struct Contacts {
    total: usize,
    stationary: usize,
    longest: usize,
    at_wing: usize,
    guard_seconds: usize,
    facing_approach: usize,
}

// Transform the soldier's feet into Frame space. The capsule axis extends
// from 0.4 to 1.4 m above the feet. Either shin can touch that segment.
fn touches_shin(local: Vec3, offset: f32) -> bool {
    let gap = Vec3::new(
        (local.x.abs() - offset).abs() - 0.38,
        (local.y + 0.4 - 3.2).max(-local.y - 1.4),
        local.z.abs() - 0.45,
    );
    gap.max(Vec3::ZERO).length_squared() < 0.4 * 0.4
}

// Count reversals over 120 degrees. Only a full second of continuous
// observation next to the same parked Frame qualifies, excluding respawns.
fn check_guard_steps(tracks: &mut BTreeMap<(u32, u32), Vec<Vec3>>) -> usize {
    let mut seconds = 0;
    for (&(frame, soldier), track) in tracks.iter_mut() {
        if track.len() == 60 {
            let reversals = track
                .windows(3)
                .filter(|p| {
                    let a = (p[1] - p[0]).with_y(0.);
                    let b = (p[2] - p[1]).with_y(0.);
                    a.length_squared() > 1e-5
                        && b.length_squared() > 1e-5
                        && a.dot(b) < -0.5 * a.length() * b.length()
                })
                .count();
            assert!(
                reversals <= 4,
                "Infantry {soldier} reversed {reversals} times in one second near Frame {frame}"
            );
            seconds += 1;
        }
        track.clear();
    }
    seconds
}

fn order_crown(zone: CapturePointId) -> HeadlessSimulation {
    let mut sim = crowd_tests::concord(Faction::OrbitalCrown, |_| {});
    let nav = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/nav");
    sim.set_nav_maps(
        DualScaleNavMaps::load_files(
            nav.join("concord_valley_pilot.nav"),
            nav.join("concord_valley_frame.nav"),
        )
        .unwrap(),
    );
    sim.issue_tactical_command(TacticalCommand::OrderSquadObjective(zone));
    sim
}

fn crown_opening(zone: CapturePointId, deadline: usize) -> Contacts {
    let team = Faction::OrbitalCrown;
    let mut sim = order_crown(zone);
    let mut contacts = Contacts::default();
    let mut runs = BTreeMap::<(u32, u32), (usize, usize)>::new();
    let mut tracks = BTreeMap::<(u32, u32), Vec<Vec3>>::new();
    let mut arrival = None;
    for tick in 1usize..=30 * 60 {
        sim.step(PilotInput::default(), FIXED_DT);
        let report = sim.squad_report().unwrap();
        assert_eq!(report.zone, zone);
        if report.frames_in_zone >= 2 && report.in_zone >= 5 {
            arrival.get_or_insert(tick);
        }
        let sk = sim.skirmish_snapshot().unwrap();
        let objective = sk.zones.iter().find(|z| z.id == zone).unwrap();
        let bots = sim.bot_frames_snapshot();
        for f in sim.frames() {
            let faction = bots
                .iter()
                .find(|b| b.0 == f.id)
                .map_or(f.kind.faction(), |b| b.1);
            if faction != team || !f.grounded || sim.frame_combat_snapshot(f.id).unwrap().downed {
                continue;
            }
            let stationary = f.velocity.length() < 0.09;
            let on_guard =
                zone == CapturePointId::C && stationary && objective.contains(f.position);
            let rotate = Quat::from_rotation_y(-f.yaw);
            let offset = if f.kind.faction() == team { 0.74 } else { 0.95 };
            for soldier in sk.infantry.iter().filter(|b| b.alive && b.faction == team) {
                let local = rotate * (soldier.position - f.position);
                if on_guard && local.length_squared() < 3. * 3. {
                    // After the Aegis returns from its flanking move, the
                    // carrier's defenders should watch the western approach.
                    if tick == 17 * 60 {
                        assert!(
                            soldier.yaw.sin() > 0.5,
                            "Infantry {} facing away from the approach, yaw {}",
                            soldier.id,
                            soldier.yaw
                        );
                        contacts.facing_approach += 1;
                    }
                    tracks
                        .entry((f.id, soldier.id))
                        .or_default()
                        .push(soldier.position);
                }
                let touching = touches_shin(local, offset);
                // The Aegis used to overtake two riflemen through their
                // bodies here. Require the column to be present as it passes.
                if zone == CapturePointId::B && tick == 274 && f.kind == FrameModelKind::Aegis {
                    assert!(
                        !touching,
                        "Aegis overran Infantry {} at {local}",
                        soldier.id
                    );
                    if !stationary && local.length_squared() < 5. * 5. {
                        contacts.at_wing += 1;
                    }
                }
                if touching {
                    contacts.total += 1;
                    contacts.stationary += usize::from(stationary);
                    let (last, run) = runs.entry((f.id, soldier.id)).or_default();
                    *run = if tick == *last + 1 { *run + 1 } else { 1 };
                    *last = tick;
                    contacts.longest = contacts.longest.max(*run);
                }
            }
        }
        if tick.is_multiple_of(60) {
            contacts.guard_seconds += check_guard_steps(&mut tracks);
        }
    }
    println!("Crown {zone:?} {arrival:?} {contacts:?}");
    assert!(
        arrival.is_some_and(|t| t <= deadline),
        "Crown {zone:?} arrival {arrival:?}"
    );
    // The longest run in the original openings lasted 77 ticks at B and
    // 1,681 at C. Keep any remaining contact shorter than half a second.
    assert!(
        contacts.longest < 30,
        "Crown {zone:?} overlap lasted {} ticks",
        contacts.longest
    );
    assert!(
        contacts.total < 150,
        "Crown {zone:?} recorded {} contacts",
        contacts.total
    );
    contacts
}

#[test]
fn aegis_overtakes_the_column_at_the_carrier_wing() {
    let contacts = crown_opening(CapturePointId::B, 600);
    assert!(contacts.at_wing >= 2, "Aegis no longer passes the column");
}

#[test]
fn carrier_defenders_keep_clear_of_parked_frames() {
    let contacts = crown_opening(CapturePointId::C, 60);
    assert!(contacts.guard_seconds >= 10, "no sustained guard at C");
    assert!(contacts.facing_approach >= 3, "no guards at the carrier");
    assert!(
        contacts.stationary < 60,
        "{} contacts with parked Frames",
        contacts.stationary
    );
}

#[test]
fn militia_keep_moving_toward_their_orders_during_carrier_defense() {
    // A rifleman pursuing C could spend the rest of the battle waiting
    // behind a squadmate who had taken a position at the Mill.
    let mut sim = order_crown(CapturePointId::C);
    let mut waiting = BTreeMap::<u32, (Vec3, usize)>::new();
    let mut longest = 0;
    let mut witness = None;
    for tick in 1..=30 * 60 {
        sim.step(PilotInput::default(), FIXED_DT);
        let sk = sim.skirmish_snapshot().unwrap();
        for b in sk
            .infantry
            .iter()
            .filter(|b| b.faction == Faction::ContinentalMilitia)
        {
            let goal = sk.zones.iter().find(|z| z.id == b.objective).unwrap();
            if !b.alive || goal.contains(b.position) {
                waiting.remove(&b.id);
                continue;
            }
            let still = waiting
                .get(&b.id)
                .filter(|(last, _)| {
                    (b.position - *last).with_y(0.).length_squared() < 0.001 * 0.001
                })
                .map_or(0, |(_, run)| run + 1);
            waiting.insert(b.id, (b.position, still));
            if witness.is_none() || still > longest {
                longest = still;
                witness = Some((b.id, b.objective, b.position, tick));
            }
        }
    }
    assert!(witness.is_some(), "no Militia advance against the carrier");
    println!("Militia longest wait outside an objective {longest} ticks {witness:?}");
    assert!(
        longest <= 3 * 60,
        "Militia stopped for {longest} ticks outside the objective {witness:?}"
    );
}
