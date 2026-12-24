//! Replay an order from the Crashed Carrier to the covered bridge.
//! Measure the journey separately from the opening defense. Removing
//! spawners also affects combat, tickets and objectives before the order.
//!
//! Add --full to omit reduced rosters, --reverse to also run Militia A to C,
//! --hold-ticks N to vary the first order and --detail to measure arrivals,
//! waits, return fire, friendly spacing and contact with grounded shins.
//! Use --flight to measure Spectre climbs and firing in all three approaches.
//! Use --mill alone to observe the first minute of a Militia order to B.
//! Use --mill-series alone to vary the Pilot faction and the order timing.
//! Use --mill-contact alone to check for exchanges after a pair arrives.
//! Use --mill-pressure alone to track the second assault and the patrol.
//! Use --mill-guard alone to follow the defense of C through match end.
#[path = "teamwork/clearance.rs"]
mod clearance;
#[path = "crossing/detail.rs"]
mod detail;
#[path = "crossing/flight.rs"]
mod flight;
#[path = "crossing/mill.rs"]
mod mill;
#[path = "teamwork/traffic.rs"]
mod traffic;
use orbital_rebellion_engine::{
    CapturePointId, DualScaleNavMaps, FIXED_DT, Faction, FrameTuning, FrameVariantCatalog,
    HeadlessSimulation, PilotInput, PilotTuning, SectorScene, SkirmishConfig, SpawnerUnitKind,
    TacticalCommand,
};
use std::path::Path;

const INTERVAL: usize = 30 * 60;

fn observe(mut sim: HeadlessSimulation, team: Faction, label: &str, hold: usize, detailed: bool) {
    let (home, target) = match team {
        Faction::OrbitalCrown => (CapturePointId::C, CapturePointId::A),
        Faction::ContinentalMilitia => (CapturePointId::A, CapturePointId::C),
    };
    sim.issue_tactical_command(TacticalCommand::OrderSquadObjective(home));
    for _ in 0..hold {
        sim.step(PilotInput::default(), FIXED_DT);
        if sim.squad_report().is_none() {
            println!("{label} | match ended before the order to {target:?}");
            return;
        }
    }
    sim.issue_tactical_command(TacticalCommand::OrderSquadObjective(target));
    let mut previous = sim.skirmish_snapshot().unwrap();
    let zone = previous
        .zones
        .iter()
        .find(|z| z.id == target)
        .unwrap()
        .clone();
    let mut detail = detailed.then(|| detail::March::new(&previous.infantry, team, &zone));
    let mut closest = f32::INFINITY;
    let (mut elapsed, mut peak, mut losses) = (0, 0, 0);
    let (mut samples, mut near, mut behind, mut shielded) = (0, 0, 0, 0);
    for tick in 1..=INTERVAL {
        sim.step(PilotInput::default(), FIXED_DT);
        // The match can end before the full interval in the reduced rosters.
        let Some(report) = sim.squad_report() else {
            break;
        };
        elapsed = tick;
        peak = peak.max(report.in_zone);
        let sk = sim.skirmish_snapshot().unwrap();
        if let Some(march) = &mut detail {
            march.observe(&sim, &previous.infantry, &sk.infantry, &zone, tick, &report);
        }
        let bots = sim.bot_frames_snapshot();
        let frames = sim.frames();
        for (s, old) in sk.infantry.iter().zip(&previous.infantry) {
            assert_eq!(s.id, old.id);
            if s.faction != team {
                continue;
            }
            if !s.alive {
                losses += usize::from(old.alive);
                continue;
            }
            let distance = (s.position - zone.position).with_y(0.).length() - zone.radius;
            closest = closest.min(distance);
            // From the near side of the stone walls to the far objective.
            let on_approach = match team {
                Faction::OrbitalCrown => s.position.x <= 25.,
                Faction::ContinentalMilitia => s.position.x >= -21.,
            };
            if distance <= 0. || !on_approach {
                continue;
            }
            samples += 1;
            let (mut close, mut cover, mut shield) = (false, false, false);
            for &(id, faction, _, pos) in &bots {
                let offset = (pos - s.position).with_y(0.);
                if faction != team || offset.length_squared() > 100. {
                    continue;
                }
                let combat = sim.frame_combat_snapshot(id).unwrap();
                if combat.downed {
                    continue;
                }
                close = true;
                let frame = frames.iter().find(|f| f.id == id).unwrap();
                let depth = -offset.x * frame.yaw.sin() - offset.z * frame.yaw.cos();
                // Match the escort corridor in teamwork. This is a position
                // check, so it cannot say whether a shot hit the shield.
                if frame.grounded
                    && (2.0..=9.0).contains(&depth)
                    && offset.length_squared() - depth * depth <= 9.
                {
                    cover = true;
                    shield |= combat.shield_raised;
                }
            }
            near += usize::from(close);
            behind += usize::from(cover);
            shielded += usize::from(shield);
        }
        previous = sk;
    }
    println!(
        "{label} | ticks {elapsed} | losses {losses} | peak Infantry in {target:?} {peak} | closest signed gap {closest:.3} m | approach samples {samples} | Frame within 10 m {near} | behind Frame {behind} | behind raised shield {shielded}"
    );
    if let Some(march) = detail {
        println!("{team:?} {home:?} to {target:?} after {hold} ticks | {march}");
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let (mut full, mut reverse, mut detailed) = (false, false, false);
    let mut hold = INTERVAL;
    let mut args = std::env::args().skip(1);
    let single = args.len() == 1;
    let mut mill = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--flight" | "--mill" | "--mill-series" | "--mill-contact" | "--mill-pressure"
            | "--mill-guard" => {
                if !single {
                    return Err(format!("Use {arg} by itself.").into());
                }
                mill = Some(arg);
            }
            "--full" => full = true,
            "--reverse" => reverse = true,
            "--detail" => detailed = true,
            "--hold-ticks" => hold = args.next().ok_or("missing --hold-ticks value")?.parse()?,
            _ => {
                return Err(format!(
                    "Unknown argument {arg}. Use --full, --reverse, --detail or --hold-ticks N. Use --flight, --mill, --mill-series, --mill-contact, --mill-pressure or --mill-guard alone."
                )
                .into());
            }
        }
    }
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let pilot = PilotTuning::load_ron(assets.join("tuning/pilot.ron"))?;
    let frame = FrameTuning::load_ron(assets.join("tuning/frame.ron"))?;
    let variants = FrameVariantCatalog::load_ron(assets.join("tuning/frame_variants.ron"))?;
    let nav = DualScaleNavMaps::load_files(
        assets.join("nav/concord_valley_pilot.nav"),
        assets.join("nav/concord_valley_frame.nav"),
    )?;
    let deploy = |scene: &SectorScene, team| {
        let mut sim = HeadlessSimulation::with_frame_tuning(scene, pilot.clone(), frame.clone())
            .with_frame_variants(variants.clone());
        sim.set_nav_maps(nav.clone());
        sim.enable_skirmish(
            scene,
            SkirmishConfig {
                pilot_faction: team,
                ..Default::default()
            },
        );
        sim
    };
    if let Some(mode) = mill {
        let scene = SectorScene::load_glb(assets.join("scenes/concord_valley.glb"))?;
        if mode == "--flight" {
            flight::series(|pilot| deploy(&scene, pilot));
        } else if mode == "--mill-guard" {
            mill::guard(|pilot| deploy(&scene, pilot));
        } else if mode == "--mill-pressure" {
            mill::pressure(|pilot| deploy(&scene, pilot));
        } else if mode == "--mill-contact" {
            for pilot in [Faction::ContinentalMilitia, Faction::OrbitalCrown] {
                mill::contact(deploy(&scene, pilot));
            }
        } else if mode == "--mill-series" {
            mill::series(|pilot| deploy(&scene, pilot));
        } else {
            mill::observe(deploy(&scene, Faction::ContinentalMilitia));
        }
        return Ok(());
    }
    let mut runs = vec![(
        Faction::OrbitalCrown,
        "Both sides at full strength",
        true,
        true,
    )];
    if !full {
        runs.extend([
            (Faction::OrbitalCrown, "No Militia Infantry", false, true),
            (Faction::OrbitalCrown, "No Militia bot Frames", true, false),
            (Faction::OrbitalCrown, "No Militia spawners", false, false),
        ]);
    }
    if reverse {
        runs.push((
            Faction::ContinentalMilitia,
            "Militia A to C at full strength",
            true,
            true,
        ));
    }
    for (team, label, rifles, frames) in runs {
        let mut scene = SectorScene::load_glb(assets.join("scenes/concord_valley.glb"))?;
        scene.unit_spawners.retain(|s| {
            s.faction == team
                || if s.unit == SpawnerUnitKind::Infantry {
                    rifles
                } else {
                    frames
                }
        });
        let sim = deploy(&scene, team);
        observe(sim, team, label, hold, detailed);
    }
    Ok(())
}
