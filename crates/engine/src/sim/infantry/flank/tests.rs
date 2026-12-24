use super::*;
use crate::skirmish::RifleContact;
use std::path::Path;

fn approach(team: Faction) -> (HeadlessSimulation, SectorDirector) {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let scene = SectorScene::load_glb(assets.join("scenes/concord_valley.glb")).unwrap();
    let mut sim = HeadlessSimulation::new(
        &scene,
        PilotTuning::load_ron(assets.join("tuning/pilot.ron")).unwrap(),
    );
    sim.enable_skirmish(
        &scene,
        SkirmishConfig {
            pilot_faction: team,
            ..Default::default()
        },
    );
    let mut d = sim.skirmish.take().unwrap();
    d.plan_assault(&sim, Vec3::ZERO);
    d.ai_tick_counter = 720;
    let mill = d
        .zones
        .iter_mut()
        .find(|z| z.id == CapturePointId::B)
        .unwrap();
    mill.owner = Some(team);
    let sign = side(team);
    for (lane, bot) in d
        .infantry
        .iter_mut()
        .filter(|b| b.snap.faction == team)
        .take(5)
        .enumerate()
    {
        bot.rifle_contact = Some(RifleContact {
            tick: 710,
            muzzle: mill.position + Vec3::new(6. * sign, 1.2, (lane as f32 - 2.) * 3.5),
            victim: mill.position + Vec3::new(-32. * sign, 1.15, 0.),
            objective: mill.id,
        });
    }
    (sim, d)
}

#[test]
fn both_teams_can_change_their_approach_after_repeated_losses() {
    for team in [Faction::OrbitalCrown, Faction::ContinentalMilitia] {
        let (sim, mut d) = approach(team);
        sim.flank_mill(&mut d, false);
        assert!(d.mill_stalled);
        assert!(!d.infantry.iter().any(|b| b.flank.is_some()));
        sim.flank_mill(&mut d, true);
        let wing: Vec<_> = d.infantry.iter().filter(|b| b.flank.is_some()).collect();
        assert_eq!(wing.len(), 5);
        assert!(
            wing.iter()
                .all(|b| b.snap.faction != team && b.squad_id() == wing[0].squad_id())
        );
        assert_eq!(
            d.infantry
                .iter()
                .filter(|b| b.snap.faction != team
                    && b.snap.objective == CapturePointId::B
                    && b.flank.is_none())
                .count(),
            5
        );
    }
}

#[test]
fn old_reports_or_shots_at_another_point_cannot_draw_a_squad_away() {
    let (sim, mut d) = approach(Faction::ContinentalMilitia);
    for c in d
        .infantry
        .iter_mut()
        .filter_map(|b| b.rifle_contact.as_mut())
    {
        c.objective = CapturePointId::C;
    }
    sim.flank_mill(&mut d, true);
    assert!(!d.infantry.iter().any(|b| b.flank.is_some()));
    for c in d
        .infantry
        .iter_mut()
        .filter_map(|b| b.rifle_contact.as_mut())
    {
        c.objective = CapturePointId::B;
    }
    d.ai_tick_counter += 4 * 60;
    sim.flank_mill(&mut d, true);
    assert!(!d.infantry.iter().any(|b| b.flank.is_some()));
}

fn staged(count: usize) -> SectorDirector {
    let (sim, mut d) = approach(Faction::ContinentalMilitia);
    sim.flank_mill(&mut d, true);
    let mill = d.zones.iter().find(|z| z.id == CapturePointId::B).unwrap();
    for b in d
        .infantry
        .iter_mut()
        .filter(|b| b.flank.is_some())
        .take(count)
    {
        b.snap.position = b.flank.unwrap().post(b, mill);
    }
    d.advance_flank();
    d
}

fn crossing(d: &SectorDirector) -> usize {
    d.infantry
        .iter()
        .filter(|b| b.flank.is_some_and(|p| p.stage == Stage::Cross))
        .count()
}

#[test]
fn reinforcements_follow_a_confirmed_crossing_and_keep_their_own_rally() {
    let (sim, mut d) = approach(Faction::ContinentalMilitia);
    sim.flank_mill(&mut d, true);
    let count = |d: &SectorDirector| d.infantry.iter().filter(|b| b.flank.is_some()).count();
    sim.flank_mill(&mut d, true);
    assert_eq!(count(&d), 5);
    let mill = d
        .zones
        .iter()
        .find(|z| z.id == CapturePointId::B)
        .unwrap()
        .clone();
    let reach = |d: &mut SectorDirector| {
        for bot in &mut d.infantry {
            if let Some(plan) = bot.flank {
                bot.snap.position = plan.post(bot, &mill);
            }
        }
        d.advance_flank();
    };
    reach(&mut d);
    assert_eq!(crossing(&d), 5);
    d.ai_tick_counter += 720;
    reach(&mut d);
    sim.flank_mill(&mut d, false);
    assert_eq!(count(&d), 10);
    assert_eq!(
        d.infantry
            .iter()
            .filter(|b| b
                .flank
                .is_some_and(|p| matches!(p.stage, Stage::Rally(None))))
            .count(),
        5
    );
    d.advance_flank();
    assert_eq!(crossing(&d), 0);
    assert!(
        d.infantry
            .iter()
            .filter(|b| b.flank.is_some())
            .all(|b| b.snap.objective == mill.id)
    );
    d.zones.iter_mut().find(|z| z.id == mill.id).unwrap().owner = Some(Faction::OrbitalCrown);
    d.advance_flank();
    assert_eq!(count(&d), 0);
}

#[test]
fn group_leaves_together_or_after_a_bounded_wait() {
    let mut d = staged(2);
    assert_eq!(crossing(&d), 0);
    d.ai_tick_counter += WAIT - 1;
    d.advance_flank();
    assert_eq!(crossing(&d), 0);
    d.ai_tick_counter += 1;
    d.advance_flank();
    assert_eq!(crossing(&d), 2);
    let ready = staged(4);
    assert_eq!(crossing(&ready), 4);
}

#[test]
fn new_orders_scatter_death_and_mission_control_end_the_flank() {
    let mut d = staged(4);
    let ids = d
        .infantry
        .iter()
        .enumerate()
        .filter(|(_, b)| b.flank.is_some())
        .map(|(i, _)| i)
        .collect::<Vec<_>>();
    d.infantry[ids[0]].snap.objective = CapturePointId::A;
    d.infantry[ids[1]].scatter = Some(crate::skirmish::Scatter {
        direction: Vec3::Z,
        remaining: 1.,
        fall_speed: 0.,
    });
    d.damage_infantry(ids[2], 100.);
    d.advance_flank();
    assert!(ids[..3].iter().all(|i| d.infantry[*i].flank.is_none()));
    assert!(ids[3..].iter().all(|i| d.infantry[*i].flank.is_some()));
    d.scripted_objective = Some(CapturePointId::B);
    d.advance_flank();
    assert!(!d.infantry.iter().any(|b| b.flank.is_some()));
    let mut d = staged(3);
    d.multiplayer_managed = true;
    d.advance_flank();
    assert!(!d.infantry.iter().any(|b| b.flank.is_some()));
}

#[test]
fn the_other_corner_can_support_a_pair_but_two_rifles_stay_behind() {
    let (sim, mut d) = approach(Faction::ContinentalMilitia);
    sim.flank_mill(&mut d, true);
    let mill = d
        .zones
        .iter()
        .find(|z| z.id == CapturePointId::B)
        .unwrap()
        .clone();
    let hold = |d: &mut SectorDirector| {
        for b in &mut d.infantry {
            if let Some(p) = b.flank {
                redirect(b, p, Stage::Hold { ready_at: 0 });
                b.snap.position = b.flank.unwrap().post(b, &mill);
            }
        }
    };
    hold(&mut d);
    sim.flank_mill(&mut d, false);
    hold(&mut d);
    d.advance_flank();
    for far in [true, false] {
        let mut peeking = Vec::new();
        let mut guards = 0;
        for b in &d.infantry {
            if let Some(p) = b.flank.filter(|p| p.far == far) {
                match p.stage {
                    Stage::Peek { .. } => peeking.push(p.post(b, &mill)),
                    Stage::Hold { .. } => guards += 1,
                    _ => panic!("unexpected flank stage"),
                }
            }
        }
        assert_eq!(peeking.len(), 2);
        assert_eq!(guards, 3);
        assert!(peeking[0].distance(peeking[1]) >= 1.4);
        assert!(
            peeking
                .iter()
                .all(|p| mill.contains(*p) && (p.x < mill.position.x) == far)
        );
    }
}

#[test]
fn the_patrol_needs_fresh_fire_on_its_route_and_breaks_off_on_new_orders() {
    for (team, goal) in [
        (Faction::ContinentalMilitia, CapturePointId::A),
        (Faction::OrbitalCrown, CapturePointId::C),
    ] {
        let (sim, mut d) = approach(team);
        sim.flank_mill(&mut d, true);
        let count = |d: &SectorDirector| d.infantry.iter().filter(|b| b.detour.is_some()).count();
        d.divert_patrol(goal);
        assert_eq!(count(&d), 0);
        for c in d
            .infantry
            .iter_mut()
            .filter_map(|b| b.rifle_contact.as_mut())
        {
            c.objective = goal;
        }
        d.divert_patrol(goal);
        assert_eq!(count(&d), 5);
        let ids: Vec<_> = d
            .infantry
            .iter()
            .enumerate()
            .filter_map(|(i, b)| b.detour.map(|_| i))
            .collect();
        for &i in &ids {
            let b = &d.infantry[i];
            assert_eq!(b.snap.objective, goal);
            assert_ne!(b.snap.faction, team);
            assert!(b.flank.is_none());
        }
        d.infantry[ids[0]].snap.objective = CapturePointId::B;
        d.damage_infantry(ids[1], 100.);
        d.advance_patrol();
        assert_eq!(count(&d), 3);
        d.ai_tick_counter += 42 * 60;
        d.advance_patrol();
        assert_eq!(count(&d), 0);
        d.divert_patrol(goal);
        assert_eq!(count(&d), 0);
    }
}

#[test]
fn only_a_held_carrier_under_fire_can_draw_the_west_guard() {
    use CapturePointId::{A, B, C};
    let (sim, mut d) = approach(Faction::OrbitalCrown);
    sim.flank_mill(&mut d, true);
    for c in d
        .infantry
        .iter_mut()
        .filter_map(|b| b.rifle_contact.as_mut())
    {
        c.objective = C;
    }
    d.divert_patrol(C);
    let mill = d.zones.iter().find(|z| z.id == B).unwrap().clone();
    for step in 0..3 {
        for b in &mut d.infantry {
            if let Some(p) = b.flank {
                redirect(b, Flank { wing: -1., ..p }, Stage::Hold { ready_at: 0 });
                b.snap.position = b.flank.unwrap().post(b, &mill);
                b.snap.health = 28.;
            }
            if let Some(plan) = b.detour {
                b.snap.position = plan.post(b);
            }
        }
        d.advance_patrol();
        d.advance_patrol();
        if step == 0 {
            sim.flank_mill(&mut d, false);
        }
    }
    let carrier = d.zones.iter_mut().find(|z| z.id == C).unwrap();
    carrier.owner = Some(Faction::ContinentalMilitia);
    let victim = carrier.position;
    let bridge = d.zones.iter().position(|z| z.id == A).unwrap();
    d.zones[bridge].owner = Some(Faction::ContinentalMilitia);
    let report = d
        .infantry
        .iter()
        .position(|b| b.rifle_contact.is_some())
        .unwrap();
    let mid = d
        .infantry
        .iter()
        .position(|b| b.flank.is_some_and(|p| !p.far) && b.formation_slot.unwrap() % 5 == 2)
        .unwrap();
    let holding = |d: &SectorDirector| d.infantry.iter().filter(|b| b.flank.is_some()).count();
    // The first report was on the road. A stale report inside C also fails.
    d.advance_flank();
    assert_eq!(holding(&d), 10);
    d.ai_tick_counter += 240;
    d.infantry[report].rifle_contact.as_mut().unwrap().victim = victim;
    d.advance_flank();
    assert_eq!(holding(&d), 10);
    d.infantry[report].rifle_contact.as_mut().unwrap().tick = d.ai_tick_counter;
    d.zones[bridge].owner = None;
    d.advance_flank();
    assert_eq!(holding(&d), 10);
    d.zones[bridge].owner = Some(Faction::ContinentalMilitia);
    d.infantry[mid].snap.health = 1.;
    d.advance_flank();
    assert_eq!(holding(&d), 10);
    d.infantry[mid].snap.health = 19.;
    d.advance_flank();
    assert_eq!(holding(&d), 7);
    d.ai_tick_counter = 1440;
    d.plan_assault(&sim, mill.position);
    d.advance_patrol();
    let reinforcing = |d: &SectorDirector| {
        d.infantry
            .iter()
            .filter(|b| b.detour.is_some_and(|p| p.reinforcing(C)))
            .count()
    };
    assert_eq!(reinforcing(&d), 3);
    assert_eq!(d.infantry[mid].snap.objective, C);
    // The wounded at the wall wait for a real volley against the bridge road.
    let lanes = |d: &SectorDirector| {
        d.infantry
            .iter()
            .filter_map(|b| b.flank.filter(|p| p.covering()).map(|p| p.far))
            .collect::<Vec<_>>()
    };
    let mut reports = d
        .infantry
        .iter_mut()
        .filter_map(|b| b.rifle_contact.as_mut());
    for report in reports.by_ref().take(3) {
        report.victim = mill.position + Vec3::new(-32., 1.15, 0.);
        report.tick = d.ai_tick_counter - 10;
    }
    d.advance_flank();
    assert!(lanes(&d).is_empty());
    d.infantry[report].rifle_contact.as_mut().unwrap().tick = d.ai_tick_counter;
    d.advance_flank();
    assert!(lanes(&d).contains(&true) && lanes(&d).contains(&false));
    assert_eq!(lanes(&d).len(), 2);
    let check = d
        .infantry
        .iter_mut()
        .find(|b| b.flank.is_some_and(Flank::covering))
        .unwrap();
    check.snap.health -= 9.;
    d.ai_tick_counter += 1;
    d.advance_flank();
    assert_eq!(lanes(&d).len(), 1);
    d.multiplayer_managed = true;
    d.advance_patrol();
    assert_eq!(reinforcing(&d), 0);
}

#[test]
fn each_patrol_lane_accepts_a_standing_capsule_all_the_way_to_the_point() {
    for (team, goal) in [
        (Faction::ContinentalMilitia, CapturePointId::A),
        (Faction::OrbitalCrown, CapturePointId::C),
    ] {
        let (sim, mut d) = approach(team);
        sim.flank_mill(&mut d, true);
        for c in d
            .infantry
            .iter_mut()
            .filter_map(|b| b.rifle_contact.as_mut())
        {
            c.objective = goal;
        }
        d.divert_patrol(goal);
        let q = sim.environment_query_pipeline(&DefaultQueryDispatcher);
        let mut posts = Vec::new();
        for _ in 0..3 {
            posts.clear();
            for bot in &mut d.infantry {
                let Some(plan) = bot.detour else { continue };
                let target = plan.post(bot);
                let path = (target - bot.snap.position).with_y(0.);
                let steps = (path.length() / 0.09).ceil().max(1.);
                for _ in 0..steps as usize {
                    bot.snap.position =
                        walk(&q, bot.snap.position, path / steps).unwrap_or_else(|| {
                            panic!(
                                "patrol blocked at {:?} heading to {:?}",
                                bot.snap.position, target
                            )
                        });
                }
                assert!(posts.iter().all(|p| bot.snap.position.distance(*p) > 0.8));
                posts.push(bot.snap.position);
            }
            assert_eq!(posts.len(), 5);
            // Allow the five soldiers to check in, then leave together.
            d.advance_patrol();
            d.advance_patrol();
        }
        let zone = d.zones.iter().find(|z| z.id == goal).unwrap();
        assert!(posts.iter().all(|p| zone.contains(*p)));
        assert!(
            d.infantry
                .iter()
                .filter_map(|b| b.detour)
                .all(|plan| !plan.running())
        );
    }
}

#[test]
fn blocked_approaches_expire_and_rejoin_their_rows() {
    let mut d = staged(4);
    d.ai_tick_counter += 24 * 60;
    d.advance_flank();
    assert!(!d.infantry.iter().any(|b| b.flank.is_some()));
}

#[test]
fn one_healthy_rifle_at_a_time_checks_the_corner() {
    let mut d = staged(5);
    let mill = d.zones.iter().find(|z| z.id == CapturePointId::B).unwrap();
    for bot in &mut d.infantry {
        if let Some(plan) = bot.flank {
            redirect(bot, plan, Stage::Hold { ready_at: 0 });
            bot.snap.position = bot.flank.unwrap().post(bot, mill);
            if bot.formation_slot.unwrap() % 5 == 0 {
                bot.snap.health = bot.snap.max_health * 0.5;
            }
        }
    }
    let peeking = |d: &SectorDirector| {
        d.infantry
            .iter()
            .enumerate()
            .filter(|(_, b)| {
                b.flank
                    .is_some_and(|p| matches!(p.stage, Stage::Peek { .. }))
            })
            .map(|(i, _)| i)
            .collect::<Vec<_>>()
    };
    d.advance_flank();
    let first = peeking(&d);
    assert_eq!(first.len(), 1);
    let idx = first[0];
    let bot = &mut d.infantry[idx];
    assert_eq!(bot.formation_slot.unwrap() % 5, 1);
    let post = bot.snap.position;
    bot.snap.position += Vec3::X * 2.;
    bot.snap.health -= 1.;
    d.ai_tick_counter += 1;
    d.advance_flank();
    assert!(matches!(
        d.infantry[idx].flank.unwrap().stage,
        Stage::Return { .. }
    ));
    d.ai_tick_counter += 1;
    d.advance_flank();
    assert!(peeking(&d).is_empty());
    d.infantry[idx].snap.position = post;
    d.ai_tick_counter += 1;
    d.advance_flank();
    d.ai_tick_counter += 1;
    d.advance_flank();
    let second = peeking(&d);
    assert_eq!(second.len(), 1);
    assert_ne!(second[0], idx);
    d.ai_tick_counter += 120;
    d.advance_flank();
    assert!(matches!(
        d.infantry[second[0]].flank.unwrap().stage,
        Stage::Return { .. }
    ));
}
