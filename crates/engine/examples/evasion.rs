//! Observe two 30-second solo skirmishes in Concord Valley with an idle Pilot.
use glam::Vec3;
use orbital_rebellion_engine::{
    CapturePointId, FIXED_DT, Faction, FrameTuning, FrameVariantCatalog, HeadlessSimulation,
    PilotInput, PilotTuning, SectorScene, SkirmishConfig, TacticalCommand,
};
use std::path::Path;

#[derive(Default)]
struct Track {
    previous: Vec3,
    travel: f32,
    height: f32,
    dashing: bool,
    air_dashes: u32,
    shots: u32,
    air_shots: u32,
    at_mill: bool,
    entries: u32,
    mill_ticks: u32,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let scene = SectorScene::load_glb(assets.join("scenes/concord_valley.glb"))?;
    let pilot = PilotTuning::load_ron(assets.join("tuning/pilot.ron"))?;
    let frame = FrameTuning::load_ron(assets.join("tuning/frame.ron"))?;
    let variants = FrameVariantCatalog::load_ron(assets.join("tuning/frame_variants.ron"))?;
    let mill = scene
        .capture_zones
        .iter()
        .find(|z| z.id == CapturePointId::B)
        .unwrap();

    for pilot_faction in [Faction::ContinentalMilitia, Faction::OrbitalCrown] {
        let mut sim = HeadlessSimulation::with_frame_tuning(&scene, pilot.clone(), frame.clone())
            .with_frame_variants(variants.clone());
        sim.enable_skirmish(
            &scene,
            SkirmishConfig {
                pilot_faction,
                ..Default::default()
            },
        );
        sim.issue_tactical_command(TacticalCommand::OrderSquadObjective(CapturePointId::B));
        let mut tracks: Vec<_> = sim
            .bot_frames_snapshot()
            .into_iter()
            .map(|(id, _, kind, previous)| {
                (
                    id,
                    kind,
                    Track {
                        previous,
                        ..Default::default()
                    },
                )
            })
            .collect();
        for _ in 0..30 * 60 {
            sim.step(PilotInput::default(), FIXED_DT);
            let frames = sim.frames();
            for (id, _, t) in &mut tracks {
                // A downed Frame has no muzzle snapshot and no capture presence.
                let Some((_, muzzle, _)) = sim.frame_primary_weapon_info(*id) else {
                    continue;
                };
                let f = frames.iter().find(|f| f.id == *id).unwrap();
                t.travel += (f.position - t.previous).with_y(0.).length();
                t.previous = f.position;
                if !f.grounded
                    && let Some(y) = sim.ground_below(f.position + Vec3::Y, 80.)
                {
                    t.height = t.height.max(f.position.y - y);
                }
                t.air_dashes += u32::from(f.air_dashing() && !t.dashing);
                t.dashing = f.air_dashing();
                // On foot, the effects clock advances once after the Frame volley.
                if sim.active_tracers().iter().any(|shot| {
                    shot.hit_target && shot.age == FIXED_DT && shot.start.distance(muzzle) < 0.01
                }) {
                    t.shots += 1;
                    t.air_shots += u32::from(!f.grounded);
                }
                let offset = f.position - mill.position;
                let inside = offset.with_y(0.).length() <= mill.radius && offset.y <= 8.;
                t.entries += u32::from(inside && !t.at_mill);
                t.at_mill = inside;
                t.mill_ticks += u32::from(inside);
            }
        }
        println!("Pilot {pilot_faction:?} | squad ordered to Foundry Mill [B]");
        println!(
            "Frame | horizontal m | peak m over ground | air dashes | airborne/total shots | reentries B | seconds in B"
        );
        for (id, kind, t) in tracks {
            println!(
                "{id} {kind:?} | {:.1} | {:.1} | {} | {}/{} | {} | {:.1}",
                t.travel,
                t.height,
                t.air_dashes,
                t.air_shots,
                t.shots,
                t.entries.saturating_sub(1),
                t.mill_ticks as f32 * FIXED_DT
            );
        }
    }
    Ok(())
}
