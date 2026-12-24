//! Foundry Mill replays with a stationary Pilot. Keep the
//! observation window fixed even on a build where no relief ever comes.
use orbital_rebellion_engine::{
    CapturePointId::B, FIXED_DT, Faction, HeadlessSimulation, MatchOutcome, PilotInput,
    TacticalCommand::OrderSquadObjective,
};

#[derive(Default)]
struct Window {
    ticks: usize,
    losses: usize,
    peak: usize,
    pair_ticks: usize,
    owner: Option<Faction>,
}

pub(super) fn series(deploy: impl Fn(Faction) -> HeadlessSimulation) {
    use Faction::{ContinentalMilitia, OrbitalCrown};
    let name = |f| match f {
        ContinentalMilitia => "Militia",
        OrbitalCrown => "Crown",
    };
    println!(
        "Opposing rifles ordered to B from 36 s to 60 s or match end. Delay in ticks. Pair ticks count two or more inside B."
    );
    println!("Pilot   | Delay | Ticks | Losses | Peak | Pair ticks | Final owner");
    let mut total = Window::default();
    for pilot in [ContinentalMilitia, OrbitalCrown] {
        for delay in [0, 60, 120, 180, 300] {
            let w = replay(deploy(pilot), delay, false);
            println!(
                "{:<7} | {delay:>5} | {:>5} | {:>6} | {:>4} | {:>10} | {}",
                name(pilot),
                w.ticks,
                w.losses,
                w.peak,
                w.pair_ticks,
                w.owner.map_or("Neutral", name)
            );
            total.ticks += w.ticks;
            total.losses += w.losses;
            total.peak = total.peak.max(w.peak);
            total.pair_ticks += w.pair_ticks;
        }
    }
    println!(
        "Total   |     - | {:>5} | {:>6} | {:>4} | {:>10} | -",
        total.ticks, total.losses, total.peak, total.pair_ticks
    );
}

#[derive(Default)]
struct Exchange {
    fired: usize,
    incoming: usize,
    shooters: std::collections::BTreeSet<u32>,
    defenders: std::collections::BTreeSet<u32>,
}

impl Exchange {
    fn sample(
        &mut self,
        sim: &HeadlessSimulation,
        sk: &orbital_rebellion_engine::SkirmishSnapshot,
        attacking: impl Fn(&orbital_rebellion_engine::InfantryBotSnapshot) -> bool,
    ) {
        for tr in sim.active_tracers().iter().filter(|t| t.age == FIXED_DT) {
            let Some(shooter) = sk.infantry.iter().find(|s| {
                let d = tr.start - s.position;
                d.with_y(d.y - 1.25).length_squared() < 0.0001
            }) else {
                continue;
            };
            if attacking(shooter) {
                self.fired += 1;
                self.shooters.insert(shooter.id);
            } else if shooter.faction == sk.pilot_faction
                && sk.infantry.iter().any(|s| {
                    let d = tr.end - s.position;
                    attacking(s) && d.with_y(d.y - 1.15).length_squared() < 0.0001
                })
            {
                self.incoming += 1;
                self.defenders.insert(shooter.id);
            }
        }
    }
}

/// Keep the same openings as --mill-series, extending observation through
/// 75 seconds to include the second row and the patrol at the far objective.
pub(super) fn pressure(deploy: impl Fn(Faction) -> HeadlessSimulation) {
    use Faction::{ContinentalMilitia, OrbitalCrown};
    use orbital_rebellion_engine::CapturePointId::{A, C};
    println!(
        "Ticks after 36 s through 75 s or match end. First change of B from Pilot control and first enemy capture of B and the Pilot's home since 36 s. A dash means no such event."
    );
    println!("Pilot | Delay | Last | Peak in B | Fired | Incoming | B lost | B taken | Home taken");
    for (pilot, home) in [(ContinentalMilitia, A), (OrbitalCrown, C)] {
        for delay in [0, 60, 120, 180, 300] {
            let mut sim = deploy(pilot);
            let mut exchange = Exchange::default();
            let (mut last, mut peak) = (0, 0);
            let (mut lost, mut taken, mut raided) = (None, None, None);
            let mut previous = None;
            for tick in 1..=75 * 60 {
                if tick == delay + 1 {
                    sim.issue_tactical_command(OrderSquadObjective(B));
                }
                sim.step(PilotInput::default(), FIXED_DT);
                if tick < 36 * 60 {
                    continue;
                }
                let sk = sim.skirmish_snapshot().unwrap();
                let zone = |id| sk.zones.iter().find(|z| z.id == id).unwrap();
                let b = zone(B);
                let base = zone(home);
                if let Some((owned, held)) = previous {
                    let attacking = |s: &orbital_rebellion_engine::InfantryBotSnapshot| {
                        s.faction != pilot
                            && s.objective == B
                            && (s.position - b.position).with_y(0.).length() <= b.radius
                    };
                    peak = peak.max(
                        sk.infantry
                            .iter()
                            .filter(|s| s.alive && attacking(s))
                            .count(),
                    );
                    exchange.sample(&sim, &sk, attacking);
                    if owned == Some(pilot) && b.owner != owned {
                        lost.get_or_insert(tick);
                    }
                    if b.owner != owned && b.owner.is_some_and(|x| x != pilot) {
                        taken.get_or_insert(tick);
                    }
                    if base.owner != held && base.owner.is_some_and(|x| x != pilot) {
                        raided.get_or_insert(tick);
                    }
                    last = tick;
                }
                previous = Some((b.owner, base.owner));
                if sk.outcome != MatchOutcome::InProgress {
                    break;
                }
            }
            let stamp = |n: Option<usize>| n.map_or_else(|| "-".to_string(), |v| v.to_string());
            println!(
                "{pilot:?} | {delay} | {last} | {peak} | {} | {} | {} | {} | {}",
                exchange.fired,
                exchange.incoming,
                stamp(lost),
                stamp(taken),
                stamp(raided)
            );
        }
    }

    println!("Crown response | Initial order B | Recall to C at 58 s | Return to B at 63 s");
    for (label, orders) in [
        ("Hold B", &[(0, B)][..]),
        ("Recall", &[(0, B), (58, C)]),
        ("Recall and return", &[(0, B), (58, C), (63, B)]),
    ] {
        let mut sim = deploy(OrbitalCrown);
        let mut events = Vec::new();
        let mut previous = sim.skirmish_snapshot().unwrap();
        for tick in 1..=150 * 60 {
            for &(second, point) in orders {
                if tick == second * 60 + 1 {
                    sim.issue_tactical_command(OrderSquadObjective(point));
                }
            }
            sim.step(PilotInput::default(), FIXED_DT);
            let sk = sim.skirmish_snapshot().unwrap();
            if tick > 58 * 60 {
                for (before, after) in previous.zones.iter().zip(&sk.zones) {
                    if before.owner != after.owner {
                        events.push(format!("{:?} at {tick} {:?}", after.id, after.owner));
                    }
                }
            }
            if sk.outcome != MatchOutcome::InProgress || tick == 150 * 60 {
                println!(
                    "{label} | tick {tick} {:?} | {}",
                    sk.outcome,
                    events.join(", ")
                );
                break;
            }
            previous = sk;
        }
    }
}

/// Track live transfers from inside B after the opening minute. A rifle
/// can fire on its last tick, but its next life has a different assignment.
pub(super) fn guard(deploy: impl Fn(Faction) -> HeadlessSimulation) {
    println!("Stationary Crown Pilot orders B after the indicated delay. Times in ticks at 60 Hz.");
    println!(
        "C totals start at the first Militia hold from 60 s. Relief totals stop at death or reassignment. Min B counts Militia assaulters inside B from dispatch."
    );
    println!(
        "Idle is the longest wait by at least five Militia assaulters inside Crown-held B, all at or below 60% health, stationary and not firing."
    );
    println!(
        "Delay | C taken | C held to end | Sent at | Sent | Arrival ticks | Relief shots | Hits taken | Relief deaths | Other hits in C | Militia deaths in C | Min B | Idle | End | Winner"
    );
    for delay in [0, 60, 120, 180, 300] {
        guard_replay(deploy(Faction::OrbitalCrown), delay);
    }
}

fn guard_replay(mut sim: HeadlessSimulation, delay: usize) {
    use orbital_rebellion_engine::{CapturePointId::C, Faction::*, InfantryBotSnapshot};
    let mut prev = sim.skirmish_snapshot().unwrap();
    let mut active = std::collections::BTreeMap::<u32, bool>::new();
    let mut arrivals = Vec::new();
    let (mut taken, mut sent_at, mut min_b) = (None, None, None::<usize>);
    let (mut sent, mut lost, mut deaths, mut idle, mut longest) = (0, 0, 0, 0, 0);
    let (mut relief, mut others, mut mill) = (
        Exchange::default(),
        Exchange::default(),
        Exchange::default(),
    );
    let mut held = true;
    for tick in 1..=150 * 60 {
        if tick == delay + 1 {
            sim.issue_tactical_command(OrderSquadObjective(B));
        }
        sim.step(PilotInput::default(), FIXED_DT);
        let sk = sim.skirmish_snapshot().unwrap();
        let zone = |id| sk.zones.iter().find(|z| z.id == id).unwrap();
        let inside = |s: &InfantryBotSnapshot, id| {
            (s.position - zone(id).position).with_y(0.).length() <= zone(id).radius
        };
        let assault = |s: &InfantryBotSnapshot| {
            s.faction == ContinentalMilitia && s.objective == B && inside(s, B)
        };
        if tick >= 60 * 60 && zone(C).owner == Some(ContinentalMilitia) {
            taken.get_or_insert(tick);
        }
        let (mut count, mut waiting) = (0, true);
        for (s, old) in sk.infantry.iter().zip(&prev.infantry) {
            assert_eq!(s.id, old.id);
            if s.faction != ContinentalMilitia {
                continue;
            }
            if s.alive && assault(s) {
                count += 1;
                waiting &= s.health <= 0.6 * s.max_health
                    && s.position.distance_squared(old.position) < 1e-6;
            }
            if taken.is_none() {
                continue;
            }
            deaths += usize::from(old.alive && !s.alive && inside(s, C));
            if s.objective != C || !old.alive {
                active.remove(&s.id);
                continue;
            }
            if assault(old) {
                active.insert(s.id, false);
                sent_at.get_or_insert(tick);
                sent += 1;
            }
            if let Some(arrived) = active.get_mut(&s.id) {
                lost += usize::from(!s.alive);
                if !*arrived && s.alive && inside(s, C) {
                    *arrived = true;
                    arrivals.push(tick.to_string());
                }
            }
        }
        let fired = mill.fired;
        mill.sample(&sim, &sk, assault);
        if zone(B).owner == Some(OrbitalCrown) && count >= 5 && waiting && fired == mill.fired {
            idle += 1;
            longest = longest.max(idle);
        } else {
            idle = 0;
        }
        if taken.is_some() {
            held &= zone(C).owner == Some(ContinentalMilitia);
            others.sample(&sim, &sk, |s| {
                s.faction == ContinentalMilitia && inside(s, C) && !active.contains_key(&s.id)
            });
        }
        if sent_at.is_some() {
            min_b = Some(min_b.map_or(count, |n| n.min(count)));
            relief.sample(&sim, &sk, |s| active.contains_key(&s.id));
        }
        if sk.outcome != MatchOutcome::InProgress || tick == 150 * 60 {
            let stamp = |n: Option<usize>| n.map_or_else(|| "-".to_string(), |v| v.to_string());
            let winner = match sk.outcome {
                MatchOutcome::Victory {
                    winner: OrbitalCrown,
                } => "Crown",
                MatchOutcome::Victory {
                    winner: ContinentalMilitia,
                } => "Militia",
                MatchOutcome::InProgress => "open",
            };
            if arrivals.is_empty() {
                arrivals.push("-".into());
            }
            println!(
                "{delay} | {} | {} | {} | {sent} | {} | {} | {} | {lost} | {} | {deaths} | {} | {longest} | {tick} | {winner}",
                stamp(taken),
                taken.is_some() && held,
                stamp(sent_at),
                arrivals.join(", "),
                relief.fired,
                relief.incoming,
                others.incoming,
                stamp(min_b)
            );
            return;
        }
        prev = sk;
    }
}

/// Separate reaching B from trading shots there. Match the endpoints of
/// fresh Infantry tracers, including simultaneous shots from fallen rifles.
pub(super) fn contact(mut sim: HeadlessSimulation) {
    sim.issue_tactical_command(OrderSquadObjective(B));
    let mut start = None;
    let mut exchange = Exchange::default();
    let (mut low, mut high) = (usize::MAX, 0);
    for tick in 1..=150 * 60 {
        sim.step(PilotInput::default(), FIXED_DT);
        if tick <= 36 * 60 {
            continue;
        }
        let sk = sim.skirmish_snapshot().unwrap();
        let mill = sk.zones.iter().find(|z| z.id == B).unwrap();
        let attacking = |s: &orbital_rebellion_engine::InfantryBotSnapshot| {
            s.faction != sk.pilot_faction
                && s.objective == B
                && (s.position - mill.position).with_y(0.).length() <= mill.radius
        };
        let n = sk
            .infantry
            .iter()
            .filter(|s| s.alive && attacking(s))
            .count();
        let end = sk.outcome != MatchOutcome::InProgress || tick == 150 * 60;
        if start.is_none() && n < 2 {
            if end {
                println!("{:?} order | no attacking pair", sk.pilot_faction);
                return;
            }
            continue;
        }
        let first = *start.get_or_insert_with(|| {
            println!("{:?} order | pair at tick {tick} | shots (distinct shooters) by opposing rifles in B and at them", sk.pilot_faction);
            tick
        });
        low = low.min(n);
        high = high.max(n);
        exchange.sample(&sim, &sk, attacking);
        if tick + 1 - first == 5 * 60 || end {
            println!(
                "{first}..={tick} | attackers {low}..{high} | fired {fired} ({}) | incoming {incoming} ({}) | control {:+.3}",
                exchange.shooters.len(),
                exchange.defenders.len(),
                mill.control,
                fired = exchange.fired,
                incoming = exchange.incoming
            );
            if end {
                println!("End tick {tick} | {:?}", sk.outcome);
                return;
            }
            start = Some(tick + 1);
            (low, high) = (usize::MAX, 0);
            exchange = Exchange::default();
        }
    }
}

pub(super) fn observe(sim: HeadlessSimulation) {
    replay(sim, 0, true);
}

fn replay(mut sim: HeadlessSimulation, delay: usize, detailed: bool) -> Window {
    let mut prev = sim.skirmish_snapshot().unwrap();
    let mill = prev.zones.iter().find(|z| z.id == B).unwrap().clone();
    let mut missing = 0;
    let mut first_gap = None;
    let mut released = false;
    let mut arrived = false;
    let mut closest = f32::INFINITY;
    let mut waits = vec![0; prev.infantry.len()];
    let mut window = Window::default();
    let (mut near, mut longest) = (0, 0);
    let (mut steps, mut waiting, mut closing) = (0, 0, 0);
    for tick in 1..=60 * 60 {
        if tick == delay + 1 {
            sim.issue_tactical_command(OrderSquadObjective(B));
        }
        sim.step(PilotInput::default(), FIXED_DT);
        let sk = sim.skirmish_snapshot().unwrap();
        let guard = sim.nearest_assault_frame(B);
        if guard.is_none() {
            first_gap.get_or_insert(tick);
            missing += 1;
        }
        if let Some(f) = guard.filter(|_| detailed && first_gap.is_some()) {
            if !released {
                println!("{:?} assigned to B at tick {tick}", f.kind);
                released = true;
            }
            if !arrived
                && (f.position - mill.position).with_y(0.).length() <= mill.radius
                && f.position.y <= mill.position.y + 8.
            {
                println!("{:?} in B at tick {tick}", f.kind);
                arrived = true;
            }
        }
        if tick > 36 * 60 {
            window.ticks += 1;
            let mut inside = 0;
            for ((s, old), wait) in sk.infantry.iter().zip(&prev.infantry).zip(&mut waits) {
                assert_eq!(s.id, old.id);
                if s.faction == sk.pilot_faction || s.objective != B {
                    *wait = 0;
                    continue;
                }
                let gap = (s.position - mill.position).with_y(0.).length() - mill.radius;
                if !s.alive {
                    window.losses += usize::from(old.alive);
                    near += usize::from(old.alive && gap <= 10.);
                    *wait = 0;
                    continue;
                }
                inside += usize::from(gap <= 0.);
                if !detailed || !old.alive {
                    continue;
                }
                closest = closest.min(gap);
                let moved = (s.position - old.position).with_y(0.).length();
                let stopped = gap > 0. && moved < 0.1 * FIXED_DT;
                *wait = if stopped { *wait + 1 } else { 0 };
                longest = longest.max(*wait);
                if gap > 0. {
                    let last_gap = (old.position - mill.position).with_y(0.).length() - mill.radius;
                    steps += 1;
                    closing += usize::from(last_gap - gap > 0.1 * FIXED_DT);
                }
                waiting += usize::from(stopped);
            }
            window.peak = window.peak.max(inside);
            window.pair_ticks += usize::from(inside >= 2);
        }
        prev = sk;
        if prev.outcome != MatchOutcome::InProgress {
            break;
        }
    }
    window.owner = prev.zones.iter().find(|z| z.id == B).unwrap().owner;
    if !detailed {
        return window;
    }
    let Window { losses, peak, .. } = window;
    let report = sim.squad_report().expect("match ended before 60 seconds");
    assert_eq!(report.zone, B);
    let first = first_gap.map_or_else(|| "none".into(), |t| t.to_string());
    println!("First tick without armed assault Frame {first} | missing {missing} ticks");
    println!(
        "Crown rifles assigned to B from 36 to 60 s | losses {losses} | within 10 m or inside {near} | closest signed gap {closest:.2} m | peak in B {peak}"
    );
    println!(
        "Approach samples {steps} | closing over 0.1 m/s {closing} | speed under 0.1 m/s {waiting} | longest stop in ticks {longest} | Militia rifles inside at 60 s {}",
        report.in_zone
    );
    window
}
