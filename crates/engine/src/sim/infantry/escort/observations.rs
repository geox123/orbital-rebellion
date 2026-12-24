//! Run with `cargo test -p orbital-rebellion-engine --lib escort::observations -- --nocapture`.
use super::*;
use std::path::Path;

#[derive(Default)]
struct Coverage {
    ticks: u64,
    longest: u64,
    // Each carrier and rifleman pair has its own uninterrupted run.
    runs: HashMap<(u32, u32), (u64, u64)>,
}

impl Coverage {
    fn observe(&mut self, sim: &HeadlessSimulation, team: Faction, tick: u64) {
        let sk = sim.skirmish_snapshot().unwrap();
        let frames = sim.frames();
        let mut protected = false;
        for (id, faction, kind, pos) in sim.bot_frames_snapshot() {
            if faction != team || !raised_shield(&sim.frame_combat_snapshot(id).unwrap()) {
                continue;
            }
            let f = frames.iter().find(|f| f.id == id).unwrap();
            if !f.grounded || f.velocity.with_y(0.).length() < 0.1 {
                continue;
            }
            let (forward, side) = yaw_basis(f.yaw);
            // Use the actual stance, independent of the escort controller.
            // The 0.35 m tolerance keeps the frontal ray inside this shin.
            let behind = pos - forward * 3.;
            let offset = side * shin_offset(kind);
            let lanes = [behind + offset, behind - offset];
            for soldier in sk.infantry.iter().filter(|s| s.alive && s.faction == team) {
                let shoulder = soldier.position + Vec3::Y * 1.25;
                if !lanes
                    .iter()
                    .any(|slot| soldier.position.distance(*slot) <= 0.35)
                    || !sim.legs_block_shot(shoulder + forward * 6., shoulder)
                {
                    continue;
                }
                let (last, run) = self.runs.entry((id, soldier.id)).or_default();
                *run = if *last + 1 == tick { *run + 1 } else { 1 };
                *last = tick;
                self.longest = self.longest.max(*run);
                protected = true;
            }
        }
        self.ticks += u64::from(protected);
    }
}

#[test]
fn shield_protection_and_arrival_in_concord_openings() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let scene = SectorScene::load_glb(assets.join("scenes/concord_valley.glb")).unwrap();
    let pilot = PilotTuning::load_ron(assets.join("tuning/pilot.ron")).unwrap();
    let frame = FrameTuning::load_ron(assets.join("tuning/frame.ron")).unwrap();
    let variants = FrameVariantCatalog::load_ron(assets.join("tuning/frame_variants.ron")).unwrap();
    for pilot_faction in [Faction::ContinentalMilitia, Faction::OrbitalCrown] {
        for zone in [CapturePointId::B, CapturePointId::C] {
            let mut sim =
                HeadlessSimulation::with_frame_tuning(&scene, pilot.clone(), frame.clone())
                    .with_frame_variants(variants.clone());
            sim.enable_skirmish(
                &scene,
                SkirmishConfig {
                    pilot_faction,
                    ..Default::default()
                },
            );
            sim.issue_tactical_command(TacticalCommand::OrderSquadObjective(zone));
            let mut cover = Coverage::default();
            let (mut frames, mut infantry, mut both) = (None, None, None);
            for tick in 1..=1200 {
                sim.step(PilotInput::default(), FIXED_DT);
                if tick <= 120 {
                    cover.observe(&sim, pilot_faction, tick);
                }
                let report = sim.squad_report().unwrap();
                if report.frames_in_zone >= 2 {
                    frames.get_or_insert(tick);
                }
                if report.in_zone >= 5 {
                    infantry.get_or_insert(tick);
                }
                if report.frames_in_zone >= 2 && report.in_zone >= 5 {
                    both.get_or_insert(tick);
                }
                if tick >= 120 && both.is_some() {
                    break;
                }
            }
            println!(
                "{pilot_faction:?} {zone:?} protected={} longest={} first_frames={frames:?} first_infantry={infantry:?} together={both:?}",
                cover.ticks, cover.longest
            );
            // Check the exposed approaches separately from the nearby
            // deployment at C. A late fifth soldier still delays the squad.
            let deadline = match (pilot_faction, zone) {
                (Faction::ContinentalMilitia, CapturePointId::B) => 390,
                (Faction::ContinentalMilitia, _) => 1020,
                (Faction::OrbitalCrown, CapturePointId::B) => 600,
                (Faction::OrbitalCrown, _) => 60,
            };
            assert!(
                both.is_some_and(|t| t <= deadline),
                "{pilot_faction:?} missed {zone:?} by tick {deadline}"
            );
            assert!(
                cover.ticks >= 80 && cover.longest >= 40,
                "{pilot_faction:?} {zone:?} lost the escort too soon"
            );
        }
    }
}
