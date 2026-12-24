use super::*;
use crate::CapturePointId::{A, B, C};
use crate::Faction::{ContinentalMilitia, OrbitalCrown};
use crate::TacticalCommand::OrderSquadObjective;
use crate::{FIXED_DT, PilotInput, PilotTuning, SectorScene, SkirmishConfig};
use glam::Vec3;
use std::path::Path;

fn valley() -> HeadlessSimulation {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let scene = SectorScene::load_glb(assets.join("scenes/concord_valley.glb")).unwrap();
    let tuning = PilotTuning::load_ron(assets.join("tuning/pilot.ron")).unwrap();
    let mut sim = HeadlessSimulation::new(&scene, tuning);
    sim.enable_skirmish(&scene, SkirmishConfig::default());
    sim
}

#[test]
fn a_high_flyover_cannot_capture_but_a_balcony_can() {
    let mut sim = valley();
    let d = sim.skirmish.as_mut().unwrap();
    d.infantry.clear();
    let goal = d.zone_pos(B).unwrap();
    let mut events = vec![];
    let airborne = goal + 30. * Vec3::Y;
    let control =
        |d: &crate::skirmish::SectorDirector| d.zones.iter().find(|z| z.id == B).unwrap().control;
    let start = control(d);
    d.step_zones_and_tickets(
        airborne,
        &[(ContinentalMilitia, airborne)],
        FIXED_DT,
        &mut events,
    );
    assert_eq!(control(d), start);
    d.step_zones_and_tickets(goal + 5. * Vec3::Y, &[], FIXED_DT, &mut events);
    assert!(control(d) > start);
}

#[test]
fn first_order_commits_the_patrols_even_at_the_default_zone() {
    let mut sim = valley();
    let report = sim.squad_report().unwrap();
    assert_eq!(report.zone, B);
    assert!(!report.ordered);
    sim.issue_tactical_command(OrderSquadObjective(B));
    sim.step(PilotInput::default(), FIXED_DT);
    let d = sim.skirmish.as_ref().unwrap();
    assert!(sim.squad_report().unwrap().ordered);
    assert!(
        d.infantry
            .iter()
            .filter(|i| i.snap.faction == ContinentalMilitia)
            .all(|i| i.snap.objective == B)
    );
    assert!(
        d.bot_frames
            .iter()
            .filter(|f| f.faction == ContinentalMilitia)
            .all(|f| f.objective == B)
    );
}

#[test]
fn rerouting_keeps_an_existing_order_and_changes_goals_immediately() {
    let mut sim = valley();
    sim.issue_tactical_command(OrderSquadObjective(A));
    sim.step(PilotInput::default(), FIXED_DT);
    let d = sim.skirmish.as_ref().unwrap();
    let soldier = d
        .infantry
        .iter()
        .position(|i| i.snap.faction == ContinentalMilitia && !i.path.is_empty())
        .unwrap();
    let frame = d
        .bot_frames
        .iter()
        .position(|f| f.faction == ContinentalMilitia && !f.path.is_empty())
        .unwrap();
    let path = d.infantry[soldier].path.clone();
    let frame_path = d.bot_frames[frame].path.clone();
    sim.issue_tactical_command(OrderSquadObjective(A));
    let d = sim.skirmish.as_ref().unwrap();
    assert_eq!(d.infantry[soldier].path, path);
    assert_eq!(d.bot_frames[frame].path, frame_path);
    sim.issue_tactical_command(OrderSquadObjective(C));
    let d = sim.skirmish.as_ref().unwrap();
    assert_eq!(sim.squad_report().unwrap().zone, C);
    assert!(d.infantry[soldier].path.is_empty());
    assert!(d.bot_frames[frame].path.is_empty());
    sim.step(PilotInput::default(), FIXED_DT);
    let d = sim.skirmish.as_ref().unwrap();
    assert!(d.infantry[soldier].path_timer > 0.);
    assert!(d.bot_frames[frame].path_timer > 0.);
}

#[test]
fn presence_counts_only_live_squad_members_in_the_capture_radius() {
    let mut sim = valley();
    sim.issue_tactical_command(OrderSquadObjective(B));
    let d = sim.skirmish.as_mut().unwrap();
    let goal = d.zone_pos(B).unwrap();
    for faction in [ContinentalMilitia, OrbitalCrown] {
        let mut soldiers = d
            .infantry
            .iter()
            .enumerate()
            .filter(|(_, i)| i.snap.faction == faction);
        let casualty = soldiers.next().unwrap().0;
        let survivor = soldiers.next().unwrap().0;
        d.infantry[casualty].snap.position = goal;
        d.damage_infantry(casualty, 100.);
        d.infantry[survivor].snap.position = goal + 30. * Vec3::Y;
    }
    let ally = d
        .bot_frames
        .iter()
        .find(|f| f.faction == ContinentalMilitia)
        .unwrap()
        .frame_id;
    let enemy = d
        .bot_frames
        .iter()
        .find(|f| f.faction == OrbitalCrown)
        .unwrap()
        .frame_id;
    sim.set_frame_pose(ally, goal, 0.);
    sim.set_frame_pose(enemy, goal, 0.);
    assert_eq!(
        sim.squad_report().unwrap(),
        SquadReport {
            zone: B,
            ordered: true,
            alive: 19,
            in_zone: 1,
            frames: 3,
            frames_in_zone: 1,
            hostiles: 2,
            action: None,
        }
    );
    sim.damage_frame(enemy, 5000.);
    sim.set_frame_power(ally, ChassisPowerState::Inert);
    let report = sim.squad_report().unwrap();
    assert_eq!(
        (report.frames, report.frames_in_zone, report.hostiles),
        (2, 0, 1)
    );
    sim.set_extra_pilots(&[]);
    assert!(sim.squad_report().is_none());
}
