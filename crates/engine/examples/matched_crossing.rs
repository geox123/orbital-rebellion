//! Compare fresh assaults in Concord Valley, separating the number of
//! defending Frames from damage to the last one. Run with
//! cargo run -p orbital-rebellion-engine --example matched_crossing
//!
//! Keep the actual terrain, lanes, capture points and navigation maps.
//! Reflect the Militia formation across the midpoint between A and C.
//! The home order lasts just long enough for a normal reassignment.
//! Removing two Frames uses real combat damage, so wrecks can remain.
use orbital_rebellion_engine::{
    CapturePointId, DualScaleNavMaps, FIXED_DT, Faction, FrameModelKind, FrameTuning,
    FrameVariantCatalog, HeadlessSimulation, InfantryBotSnapshot, PilotInput, PilotTuning,
    SectorScene, SkirmishConfig, SpawnerUnitKind, TacticalCommand, sim::CombatHitTarget,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

// Keep the exposure probe fixed at the v0.1.31 sight radius across builds.
const RANGE_SQ: f32 = 45. * 45.;
const HOME_TICKS: usize = 120;
const CROSSING_TICKS: usize = 25 * 60;
// Hull of the surviving Minuteman at the order in the 30 s C to A replay.
const DAMAGED_HULL: f32 = 106.6;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Defense {
    Three,
    One,
    Damaged,
}

fn mirror(scene: &mut SectorScene, team: Faction) {
    let axis_sum = scene
        .capture_zones
        .iter()
        .filter(|z| z.id != CapturePointId::B)
        .map(|z| z.position.x)
        .sum::<f32>();
    // Remove the two unoccupied Pilot Frames at A. Preserve spawner names
    // because the director assigns Infantry formations by slot number.
    scene.frame_spawns.clear();
    if team == Faction::OrbitalCrown {
        scene.pilot_spawn.x = axis_sum - scene.pilot_spawn.x;
        scene.pilot_spawn_yaw *= -1.;
    }
    scene
        .unit_spawners
        .retain(|s| s.unit != SpawnerUnitKind::Frame(FrameModelKind::Arbalest));
    // Attacker first in both directions to hold IDs and firing offsets fixed.
    scene.unit_spawners.sort_by_key(|s| s.faction != team);
    let mid = scene.unit_spawners.partition_point(|s| s.faction == team);
    let (first, second) = scene.unit_spawners.split_at_mut(mid);
    let (militia, crown) = if team == Faction::ContinentalMilitia {
        (first, second)
    } else {
        (second, first)
    };
    assert_eq!(militia.len(), crown.len());
    for (a, c) in militia.iter().zip(crown) {
        assert_eq!(a.faction, Faction::ContinentalMilitia);
        assert_eq!(c.faction, Faction::OrbitalCrown);
        assert_eq!(a.name.rsplit('_').next(), c.name.rsplit('_').next());
        c.unit = a.unit;
        c.position = a.position;
        c.position.x = axis_sum - a.position.x;
        c.yaw = -a.yaw;
    }
}

fn prepare(sim: &mut HeadlessSimulation, team: Faction, defense: Defense) {
    let sk = sim.skirmish_snapshot().unwrap();
    let frames = sim.frames();
    let bots = sim.bot_frames_snapshot();
    for side in [Faction::ContinentalMilitia, Faction::OrbitalCrown] {
        assert_eq!(
            sk.infantry
                .iter()
                .filter(|s| s.faction == side && s.alive && s.health == s.max_health)
                .count(),
            20
        );
        assert_eq!(bots.iter().filter(|b| b.1 == side).count(), 3);
    }
    for (id, side, kind, _) in bots {
        let f = frames.iter().find(|f| f.id == id).unwrap();
        assert_eq!(f.hull, f.max_hull);
        if side == team || defense == Defense::Three {
            continue;
        }
        let remaining = if kind == FrameModelKind::Minuteman {
            if defense == Defense::One {
                continue;
            }
            DAMAGED_HULL
        } else {
            0.
        };
        let raised = sim.frame_combat_snapshot(id).unwrap().shield_raised;
        sim.set_frame_shield_raised(id, false);
        sim.damage_frame(id, f.hull - remaining);
        sim.set_frame_shield_raised(id, raised);
        let hull = sim.frames().into_iter().find(|f| f.id == id).unwrap().hull;
        assert!((hull - remaining).abs() < 0.01);
    }
    let count = sim
        .bot_frames_snapshot()
        .iter()
        .filter(|b| b.1 != team)
        .count();
    assert_eq!(count, if defense == Defense::Three { 3 } else { 1 });
}

#[derive(Default)]
struct Fire {
    armed_ticks: usize,
    visible_ticks: usize,
    alone_ticks: usize,
    incoming: usize,
    first_incoming: Option<usize>,
    hits: usize,
    hits_on_infantry: usize,
    first_hit: Option<usize>,
    last_shots: BTreeMap<u32, usize>,
    reply_delays: Vec<usize>,
}

impl Fire {
    fn observe(
        &mut self,
        sim: &HeadlessSimulation,
        team: Faction,
        before: &[InfantryBotSnapshot],
        after: &[InfantryBotSnapshot],
        tick: usize,
    ) {
        let bots = sim.bot_frames_snapshot();
        // End-of-tick visibility from both the sensor and the current muzzle.
        // These public rays omit the separate Pilot and shin safety checks.
        // Count each armed Frame once per tick, regardless of cooldown, aim,
        // or whether the rifleman has fired recently enough to trigger a reply.
        for &(id, side, _, pos) in &bots {
            if side != team {
                continue;
            }
            let Some((Some(_), muzzle, false)) = sim.frame_primary_weapon_info(id) else {
                continue;
            };
            self.armed_ticks += 1;
            let visible = after.iter().enumerate().any(|(idx, s)| {
                if !s.alive || s.faction == team {
                    return false;
                }
                let aim = s.position.with_y(s.position.y + 1.15);
                pos.distance_squared(aim) <= RANGE_SQ
                    && [pos.with_y(pos.y + 5.), muzzle].into_iter().all(|from| {
                        let delta = aim - from;
                        let (_, hit) = sim.raycast_combat_targets_pub(
                            from,
                            delta.normalize_or_zero(),
                            delta.length(),
                            Some(id),
                        );
                        matches!(hit, Some(CombatHitTarget::Infantry(i)) if i == idx)
                    })
            });
            if visible {
                self.visible_ticks += 1;
                if !bots
                    .iter()
                    .any(|b| b.1 != team && pos.distance_squared(b.3) <= RANGE_SQ)
                {
                    self.alone_ticks += 1;
                }
            }
        }
        for t in sim
            .active_tracers()
            .iter()
            .filter(|t| t.age == FIXED_DT && t.hit_target)
        {
            if !bots.iter().any(|b| {
                b.1 == team
                    && sim
                        .frame_primary_weapon_info(b.0)
                        .is_some_and(|(_, muzzle, _)| muzzle.distance_squared(t.start) < 0.0001)
            }) {
                continue;
            }
            self.hits += 1;
            // Match the impact to a damaged enemy capsule as in crossing --detail.
            if let Some((victim, _)) = after.iter().zip(before).find(|(s, old)| {
                let d = t.end - s.position;
                s.faction != team
                    && old.alive
                    && (!s.alive || s.health < old.health)
                    && d.x.abs() <= 0.421
                    && d.z.abs() <= 0.421
                    && (-0.001..=1.801).contains(&d.y)
            }) {
                self.hits_on_infantry += 1;
                self.first_hit.get_or_insert(tick);
                if let Some(last) = self.last_shots.get(&victim.id) {
                    self.reply_delays.push(tick - last);
                }
            }
        }
        // Use the last prior volley by the soldier who was actually hit.
        // A replacement with the same ID must not inherit any past shot.
        for s in after.iter().filter(|s| !s.alive) {
            self.last_shots.remove(&s.id);
        }
        // Rifle volleys use visual tracers with hit_target unset even on hits.
        for t in sim
            .active_tracers()
            .iter()
            .filter(|t| t.age == FIXED_DT && !t.hit_target)
        {
            if let Some(s) = after.iter().find(|s| {
                let d = t.start - s.position;
                s.faction != team && d.with_y(d.y - 1.25).length_squared() < 0.0001
            }) {
                self.incoming += 1;
                self.first_incoming.get_or_insert(tick);
                if s.alive {
                    self.last_shots.insert(s.id, tick);
                }
            }
        }
    }
}

fn observe(mut sim: HeadlessSimulation, team: Faction, defense: Defense) {
    let (home, target) = match team {
        Faction::ContinentalMilitia => (CapturePointId::A, CapturePointId::C),
        Faction::OrbitalCrown => (CapturePointId::C, CapturePointId::A),
    };
    sim.issue_tactical_command(TacticalCommand::OrderSquadObjective(home));
    for _ in 0..HOME_TICKS {
        sim.step(PilotInput::default(), FIXED_DT);
        assert!(sim.active_tracers().is_empty(), "fire before the order");
    }
    prepare(&mut sim, team, defense);
    sim.issue_tactical_command(TacticalCommand::OrderSquadObjective(target));
    let mut previous = sim.skirmish_snapshot().unwrap();
    let zone = previous
        .zones
        .iter()
        .find(|z| z.id == target)
        .unwrap()
        .clone();
    let mut fire = Fire::default();
    let mut lost = BTreeSet::new();
    let mut reached = BTreeSet::new();
    let (mut first_frame, mut first_rifle, mut combined) = (None, None, None);
    let mut peak = 0;
    for tick in 1..=CROSSING_TICKS {
        sim.step(PilotInput::default(), FIXED_DT);
        let report = sim
            .squad_report()
            .expect("match ended during the measurement");
        assert_eq!(report.zone, target);
        let sk = sim.skirmish_snapshot().unwrap();
        for (s, old) in sk.infantry.iter().zip(&previous.infantry) {
            assert_eq!(s.id, old.id);
            if s.faction != team {
                continue;
            }
            if !s.alive {
                lost.insert(s.id);
            } else if !lost.contains(&s.id)
                && (s.position - zone.position).with_y(0.).length() <= zone.radius
            {
                reached.insert(s.id);
            }
        }
        peak = peak.max(report.in_zone);
        if report.in_zone > 0 {
            first_rifle.get_or_insert(tick);
        }
        if report.frames_in_zone > 0 {
            first_frame.get_or_insert(tick);
        }
        if report.in_zone >= 5 && report.frames_in_zone >= 2 {
            combined.get_or_insert(tick);
        }
        fire.observe(&sim, team, &previous.infantry, &sk.infantry, tick);
        previous = sk;
    }
    let seconds =
        |t: Option<usize>| t.map_or_else(|| "-".into(), |n| format!("{:.2}", n as f32 * FIXED_DT));
    let frames = sim.squad_report().unwrap().frames;
    fire.reply_delays.sort_unstable();
    let count = fire.reply_delays.len();
    let median = if count == 0 {
        "-".to_owned()
    } else {
        let sum = fire.reply_delays[(count - 1) / 2] + fire.reply_delays[count / 2];
        format!("{:.2}", sum as f32 * FIXED_DT * 0.5)
    };
    println!(
        "{home:?} to {target:?} {defense:?} | first Frame {} rifle {} combined {} | peak Infantry {peak} | starters reached {} survived {} | Frames left {frames}",
        seconds(first_frame),
        seconds(first_rifle),
        seconds(combined),
        reached.len(),
        20 - lost.len()
    );
    println!(
        "  Frame-seconds armed {:.2} | visible rifle {:.2} | visible with no enemy Frame in range {:.2}",
        fire.armed_ticks as f32 * FIXED_DT,
        fire.visible_ticks as f32 * FIXED_DT,
        fire.alone_ticks as f32 * FIXED_DT
    );
    println!(
        "  incoming rifles {} first {} | Frame hits {} on Infantry {} first {} | median delay from victim's last shot {median} ({count} matches)",
        fire.incoming,
        seconds(fire.first_incoming),
        fire.hits,
        fire.hits_on_infantry,
        seconds(fire.first_hit)
    );
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!(
        "Defending Frames by case | Three at full strength | One intact Minuteman | Damaged Minuteman at {DAMAGED_HULL} hull"
    );
    println!(
        "First times in seconds from the order over a 25 s attack | Combined requires two Frames and five Infantry together | Starters reached the objective before dying"
    );
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let pilot = PilotTuning::load_ron(assets.join("tuning/pilot.ron"))?;
    let frame = FrameTuning::load_ron(assets.join("tuning/frame.ron"))?;
    let variants = FrameVariantCatalog::load_ron(assets.join("tuning/frame_variants.ron"))?;
    let nav = DualScaleNavMaps::load_files(
        assets.join("nav/concord_valley_pilot.nav"),
        assets.join("nav/concord_valley_frame.nav"),
    )?;
    for team in [Faction::ContinentalMilitia, Faction::OrbitalCrown] {
        let mut scene = SectorScene::load_glb(assets.join("scenes/concord_valley.glb"))?;
        mirror(&mut scene, team);
        for defense in [Defense::Three, Defense::One, Defense::Damaged] {
            let mut sim =
                HeadlessSimulation::with_frame_tuning(&scene, pilot.clone(), frame.clone())
                    .with_frame_variants(variants.clone());
            sim.set_nav_maps(nav.clone());
            sim.enable_skirmish(
                &scene,
                SkirmishConfig {
                    pilot_faction: team,
                    ..Default::default()
                },
            );
            observe(sim, team, defense);
        }
    }
    Ok(())
}
