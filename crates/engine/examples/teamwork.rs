//! Fixed 30 s skirmishes. Add --approaches to include the bridge and
//! sample lines of sight from the positions that friendly Infantry reach.
//! Use --coverage to check which approach points the squad faces together.
use glam::Vec3;
use orbital_rebellion_engine::{
    CapturePointId, FIXED_DT, Faction, FrameTuning, FrameVariantCatalog, HeadlessSimulation,
    PilotInput, PilotTuning, SectorScene, SkirmishConfig, TacticalCommand, sim::CombatHitTarget,
};
use std::path::Path;

#[path = "teamwork/approaches.rs"]
mod approaches;
#[path = "teamwork/clearance.rs"]
mod clearance;
#[path = "teamwork/coverage.rs"]
mod coverage;
#[path = "teamwork/traffic.rs"]
mod traffic;

struct Hit {
    tick: usize,
    shooter: u32,
    victim: u32,
    position: Vec3,
    heading: Vec3,
    moving: bool,
}

fn observe(
    mut sim: HeadlessSimulation,
    side: Faction,
    zone: CapturePointId,
    measure_approaches: bool,
    measure_coverage: bool,
) {
    let mut lanes = approaches::Approaches::default();
    let mut coverage = coverage::Coverage::default();
    sim.issue_tactical_command(TacticalCommand::OrderSquadObjective(zone));
    let mut recent = Vec::<Hit>::new();
    let mut friendly = 0;
    let mut enemy = 0;
    let mut escorted = 0;
    let mut nearby = 0;
    let mut withdrawal = 0;
    let mut crossfire = 0;
    let mut arrival = None;
    let mut frames_arrived = false;
    let mut infantry_arrived = false;
    let trace = std::env::args().any(|arg| arg == "--trace");
    let mut traffic = std::env::args()
        .any(|arg| arg == "--traffic")
        .then(<[traffic::Traffic; 2]>::default);
    let mut clearance = std::env::args()
        .any(|arg| arg == "--clearance")
        .then(<[clearance::Clearance; 2]>::default);
    let mut last = None;
    for tick in 1..=1800 {
        sim.step(PilotInput::default(), FIXED_DT);
        let Some(report) = sim.squad_report() else {
            break;
        };
        if trace && !frames_arrived && report.frames_in_zone >= 2 {
            println!("{side:?} {zone:?} tick {tick:04} first two Frames");
            frames_arrived = true;
        }
        if trace && !infantry_arrived && report.in_zone >= 5 {
            println!("{side:?} {zone:?} tick {tick:04} first five Infantry");
            infantry_arrived = true;
        }
        if trace && last != report.action {
            println!("{side:?} {zone:?} tick {tick:04} {:?}", report.action);
            last = report.action;
        }
        friendly += report.in_zone + report.frames_in_zone;
        enemy += report.hostiles;
        if report.frames_in_zone >= 2 && report.in_zone >= 5 {
            arrival.get_or_insert(tick);
        }
        let bots = sim.bot_frames_snapshot();
        let frames = sim.frames();
        let sk = sim.skirmish_snapshot().unwrap();
        if (measure_approaches || measure_coverage) && tick >= 510 && tick % 15 == 0 {
            let z = sk.zones.iter().find(|z| z.id == zone).unwrap();
            if measure_approaches {
                lanes.observe(&sim, side, &sk.infantry, z.position, z.radius);
            }
            if measure_coverage {
                coverage.observe(&sim, side, &sk.infantry, z);
            }
        }
        if let Some([allies, opponents]) = &mut clearance {
            allies.observe(&sim, &sk.infantry, side, tick);
            opponents.observe(&sim, &sk.infantry, side.enemy(), tick);
        }
        if let Some([allies, opponents]) = &mut traffic {
            allies.observe(&sk.infantry, side, tick);
            opponents.observe(&sk.infantry, side.enemy(), tick);
        }
        // Each soldier counts once per tick when trailing a friendly shield by
        // 2–9 m along its facing and no more than 3 m to either side.
        for soldier in sk.infantry.iter().filter(|s| s.alive && s.faction == side) {
            if bots.iter().any(|&(id, team, _, pos)| {
                if team != side || soldier.position.distance_squared(pos) > 100. {
                    return false;
                }
                let f = frames.iter().find(|f| f.id == id).unwrap();
                let delta = (pos - soldier.position).with_y(0.);
                let forward = Vec3::new(-f.yaw.sin(), 0., -f.yaw.cos());
                let depth = delta.dot(forward);
                f.grounded
                    && (2.0..=9.0).contains(&depth)
                    && (delta - forward * depth).length() <= 3.
                    && sim.frame_combat_snapshot(id).unwrap().shield_raised
            }) {
                escorted += 1;
            }
        }
        // Match active allies' new hits within a rolling 0.8 second window.
        recent.retain(|h| tick - h.tick <= 48);
        for &(id, team, _, pos) in bots.iter().filter(|b| b.1 == side) {
            let f = frames.iter().find(|f| f.id == id).unwrap();
            let velocity = f.velocity.with_y(0.);
            if let Some(offset) = bots
                .iter()
                .filter(|b| b.1 != team)
                .map(|b| pos - b.3)
                .min_by(|a, b| a.length_squared().total_cmp(&b.length_squared()))
            {
                nearby += usize::from(offset.length() < 7.);
                withdrawal += usize::from(
                    f.hull < 0.5 * f.max_hull
                        && offset.length() < 35.
                        && velocity.dot(offset.with_y(0.).normalize_or_zero()) > 3.,
                );
            }
            let Some((_, muzzle, _)) = sim.frame_primary_weapon_info(id) else {
                continue;
            };
            for tracer in sim
                .active_tracers()
                .iter()
                .filter(|t| t.hit_target && t.age == FIXED_DT && t.start.distance(muzzle) < 0.01)
            {
                let ray = tracer.end - muzzle;
                let (
                    _,
                    Some(CombatHitTarget::FrameLimb {
                        frame_id: victim, ..
                    }),
                ) = sim.raycast_combat_targets_pub(
                    muzzle,
                    ray.normalize_or_zero(),
                    ray.length() + 0.2,
                    Some(id),
                )
                else {
                    continue;
                };
                if !bots.iter().any(|b| b.0 == victim && b.1 != team) {
                    continue;
                }
                let Some(heading) = ray.with_y(0.).try_normalize() else {
                    continue;
                };
                let moving = velocity.length() > 3.;
                // Count a follow-up once, beyond the stock 11 m split between
                // posts, on the same target from headings at least 25° apart.
                if recent.iter().any(|h| {
                    h.shooter != id
                        && h.victim == victim
                        && (h.moving || moving)
                        && (pos - h.position).with_y(0.).length() >= 12.
                        && h.heading.dot(heading) <= 25_f32.to_radians().cos()
                }) {
                    crossfire += 1;
                }
                recent.push(Hit {
                    tick,
                    shooter: id,
                    victim,
                    position: pos,
                    heading,
                    moving,
                });
            }
        }
    }
    if measure_approaches {
        println!("{side:?} {zone:?} {lanes}");
    }
    if measure_coverage {
        println!("{side:?} {zone:?} {coverage}");
    }
    if let Some([allies, opponents]) = clearance {
        println!("{side:?} {zone:?} {allies}");
        println!("{side:?} {zone:?} opposing squad | {opponents}");
    }
    if let Some([allies, opponents]) = traffic {
        println!("{side:?} {zone:?} {allies}");
        println!("{side:?} {zone:?} opposing squad | {opponents}");
    }
    let sec = |ticks: usize| ticks as f32 * FIXED_DT;
    let arrival = arrival.map_or_else(|| "none".to_string(), |t| format!("{:.2}", sec(t)));
    println!(
        "{side:?} {zone:?} | {arrival} | {:.1} | {:.1} | {crossfire} | {:.2} | {:.2} | {:.2}",
        sec(friendly),
        sec(enemy),
        sec(escorted),
        sec(nearby),
        sec(withdrawal)
    );
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let scene = SectorScene::load_glb(assets.join("scenes/concord_valley.glb"))?;
    let pilot = PilotTuning::load_ron(assets.join("tuning/pilot.ron"))?;
    // Keep the original routing baseline available. With --nav, use the
    // same baked fallback maps that ship with the Windows game.
    let nav = std::env::args()
        .any(|arg| arg == "--nav")
        .then(|| {
            orbital_rebellion_engine::DualScaleNavMaps::load_files(
                assets.join("nav/concord_valley_pilot.nav"),
                assets.join("nav/concord_valley_frame.nav"),
            )
        })
        .transpose()?;
    let frame = FrameTuning::load_ron(assets.join("tuning/frame.ron"))?;
    let variants = FrameVariantCatalog::load_ron(assets.join("tuning/frame_variants.ron"))?;
    println!(
        "Pilot team and order | 2 Frames + 5 Infantry at s | ally unit-s | enemy unit-s | mobile crossfire | behind shields Infantry-s | close Frame-s | damaged outward Frame-s"
    );
    let measure_approaches = std::env::args().any(|arg| arg == "--approaches");
    let measure_coverage = std::env::args().any(|arg| arg == "--coverage");
    for pilot_faction in [Faction::ContinentalMilitia, Faction::OrbitalCrown] {
        for zone in [CapturePointId::B, CapturePointId::C]
            .into_iter()
            .chain((measure_approaches || measure_coverage).then_some(CapturePointId::A))
        {
            let mut sim =
                HeadlessSimulation::with_frame_tuning(&scene, pilot.clone(), frame.clone())
                    .with_frame_variants(variants.clone());
            if let Some(nav) = &nav {
                sim.set_nav_maps(nav.clone());
            }
            sim.enable_skirmish(
                &scene,
                SkirmishConfig {
                    pilot_faction,
                    ..Default::default()
                },
            );
            observe(
                sim,
                pilot_faction,
                zone,
                measure_approaches,
                measure_coverage,
            );
        }
    }
    Ok(())
}
