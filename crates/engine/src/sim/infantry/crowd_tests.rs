//! Exercise the full Infantry update, including movement behind shields.
use super::*;
use std::path::Path;

pub(super) fn concord(
    pilot_faction: Faction,
    prepare: impl FnOnce(&mut SectorScene),
) -> HeadlessSimulation {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let mut scene = SectorScene::load_glb(assets.join("scenes/concord_valley.glb")).unwrap();
    prepare(&mut scene);
    let pilot = PilotTuning::load_ron(assets.join("tuning/pilot.ron")).unwrap();
    let frame = FrameTuning::load_ron(assets.join("tuning/frame.ron")).unwrap();
    let variants = FrameVariantCatalog::load_ron(assets.join("tuning/frame_variants.ron")).unwrap();
    let mut sim =
        HeadlessSimulation::with_frame_tuning(&scene, pilot, frame).with_frame_variants(variants);
    sim.enable_skirmish(
        &scene,
        SkirmishConfig {
            pilot_faction,
            ..Default::default()
        },
    );
    sim
}

fn militia_only(scene: &mut SectorScene) {
    scene.unit_spawners.retain(|sp| {
        sp.faction == Faction::ContinentalMilitia && sp.unit == SpawnerUnitKind::Infantry
    });
}

fn check_spacing(sim: &HeadlessSimulation, tick: usize) {
    let sk = sim.skirmish_snapshot().unwrap();
    for (i, a) in sk.infantry.iter().enumerate() {
        if !a.alive {
            continue;
        }
        for b in &sk.infantry[i + 1..] {
            if !b.alive || b.faction != a.faction {
                continue;
            }
            let delta = a.position - b.position;
            assert!(
                delta.y.abs() > 1.5 || delta.with_y(0.).length_squared() >= 0.8 * 0.8,
                "{:?} {:?} tick {tick} overlap between Infantry {} at {} and {} at {}",
                sk.pilot_faction,
                sk.ordered_objective,
                a.id,
                a.position,
                b.id,
                b.position
            );
        }
    }
}

fn march(sim: &mut HeadlessSimulation, ticks: std::ops::RangeInclusive<usize>) {
    for tick in ticks {
        sim.step(PilotInput::default(), FIXED_DT);
        check_spacing(sim, tick);
    }
}

fn check_arrival(sim: &HeadlessSimulation, expected: usize) {
    let sk = sim.skirmish_snapshot().unwrap();
    assert_eq!(sk.ordered_objective, CapturePointId::B);
    assert_eq!(sk.infantry.len(), expected);
    let foundry = sk.zones.iter().find(|z| z.id == CapturePointId::B).unwrap();
    for bot in &sk.infantry {
        assert!(
            bot.alive && foundry.contains(bot.position),
            "Infantry {} failed to reach the Foundry at {}",
            bot.id,
            bot.position
        );
    }
}

fn opening(team: Faction, zone: CapturePointId, min_unit_seconds: usize) {
    let mut sim = concord(team, |_| {});
    sim.issue_tactical_command(TacticalCommand::OrderSquadObjective(zone));
    let mut presence = 0;
    for tick in 1..=30 * 60 {
        sim.step(PilotInput::default(), FIXED_DT);
        check_spacing(&sim, tick);
        let report = sim.squad_report().unwrap();
        assert_eq!(report.zone, zone);
        presence += report.in_zone + report.frames_in_zone;
    }
    // Allow for changing combat outcomes while catching a jam in the rear
    // ranks even if the vanguard reaches the objective on time. The four
    // 30 s teamwork runs before separation measured 459, 169, 337 and 667.
    assert!(
        presence >= min_unit_seconds * 60,
        "{team:?} {zone:?} held for only {} friendly unit-seconds",
        presence / 60
    );
}

#[test]
fn militia_advance_on_the_foundry() {
    opening(Faction::ContinentalMilitia, CapturePointId::B, 340);
}

#[test]
fn militia_advance_on_the_carrier() {
    opening(Faction::ContinentalMilitia, CapturePointId::C, 125);
}

#[test]
fn crown_advance_on_the_foundry() {
    opening(Faction::OrbitalCrown, CapturePointId::B, 250);
}

#[test]
fn crown_defend_the_carrier() {
    opening(Faction::OrbitalCrown, CapturePointId::C, 500);
}

#[test]
fn all_four_ranks_leave_the_bridge_for_the_foundry_on_a_new_order() {
    // Keep the actual Militia pads and bridge. Without gunfire every member
    // of the column must pass the choke point and reach the next objective.
    let mut sim = concord(Faction::ContinentalMilitia, militia_only);
    sim.issue_tactical_command(TacticalCommand::OrderSquadObjective(CapturePointId::A));
    march(&mut sim, 1..=6 * 60);
    let bridge = sim.skirmish_snapshot().unwrap();
    assert_eq!(bridge.infantry.len(), 20);
    let on_deck = bridge
        .infantry
        .iter()
        .filter(|bot| {
            let p = bot.position;
            (p.x + 36.).abs() < 10. && p.z.abs() < 4.75 && p.y > 0.4
        })
        .count();
    assert!(
        on_deck >= 10,
        "only {on_deck} on the bridge before the new order"
    );
    sim.issue_tactical_command(TacticalCommand::OrderSquadObjective(CapturePointId::B));
    march(&mut sim, 6 * 60 + 1..=18 * 60);
    check_arrival(&sim, 20);
}

#[test]
fn rifles_scatter_and_resume_their_advance_after_the_bridge_collapses() {
    let mut sim = concord(Faction::ContinentalMilitia, |scene| {
        militia_only(scene);
        scene.unit_spawners.truncate(5);
        for (i, sp) in scene.unit_spawners.iter_mut().enumerate() {
            sp.position = Vec3::new(-36., 0.44, (i as f32 - 2.) * 1.5);
        }
    });
    sim.issue_tactical_command(TacticalCommand::OrderSquadObjective(CapturePointId::B));

    // A hit on the eastern span takes the center with it, opening a path
    // up the bank to B for the squad dropped into the creek.
    let id = sim
        .frames()
        .iter()
        .find(|f| f.kind == FrameModelKind::IronwallSapper)
        .unwrap()
        .id;
    let start = Vec3::new(-30., 0.05, 14.);
    sim.set_frame_pose(id, start, 0.);
    sim.set_pilot_pose(start + Vec3::new(2.3, 0.05, 0.), 0., 0.);
    sim.step(
        PilotInput {
            interact: true,
            ..Default::default()
        },
        FIXED_DT,
    );
    check_spacing(&sim, 1);
    let camera = sim
        .compute_frame_camera(id, 0., 0., CameraMode::FirstPersonCockpit)
        .unwrap();
    let aim = Vec3::new(-30., 3.2, 5.) - camera.position;
    sim.sync_pilot_pose_keep_state(
        sim.active_frame().unwrap().position,
        0.,
        aim.normalize().y.asin(),
    );
    sim.step(
        PilotInput {
            fire: true,
            toggle_camera: true,
            ..Default::default()
        },
        FIXED_DT,
    );
    assert!(
        sim.broken_cover()
            .iter()
            .any(|piece| piece.name == "BridgeDeck1")
    );
    check_spacing(&sim, 2);

    march(&mut sim, 3..=30);
    let fallen = sim.skirmish_snapshot().unwrap();
    assert!(
        fallen.infantry.iter().all(|bot| bot.position.y < -0.2),
        "the squad did not fall into the creek"
    );
    march(&mut sim, 31..=60);
    let scattered = sim.skirmish_snapshot().unwrap();
    assert!(
        scattered.infantry.iter().any(|bot| bot.position.x < -37.),
        "nobody scattered west away from the impact"
    );
    march(&mut sim, 61..=12 * 60);
    check_arrival(&sim, 5);
}
