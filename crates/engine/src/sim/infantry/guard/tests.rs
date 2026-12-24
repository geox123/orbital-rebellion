use super::super::{crowd_tests::concord, tests::firing_lane};
use super::*;

#[test]
fn guards_reserve_different_posts_within_the_capture_radius() {
    for (team, id) in [
        (Faction::ContinentalMilitia, CapturePointId::A),
        (Faction::OrbitalCrown, CapturePointId::C),
    ] {
        let sim = concord(team, |_| {});
        let d = sim.skirmish.as_ref().unwrap();
        let zone = d.zones.iter().find(|z| z.id == id).unwrap();
        let mut posts = Vec::new();
        for b in d.infantry.iter().filter(|b| b.snap.faction == team) {
            let post = anchor(b, zone).unwrap();
            assert!(post.distance(zone.position) + RADIUS < zone.radius);
            assert!(posts.iter().all(|&p| post.distance(p) >= 1.));
            posts.push(post);
        }
        assert_eq!(posts.len(), 20);
    }
}

#[test]
fn a_guard_holds_a_clear_lane_then_rechecks_the_entrance() {
    let (_, mut d) = firing_lane(20.);
    let guard = &mut d.infantry[0];
    let zone = &d.zones[0];
    guard.snap.position = Vec3::ZERO;
    let recheck = 120 - u64::from(guard.snap.id);
    face_approach(guard, zone, FIXED_DT, recheck - 2, |_, _, to| to.z > 5.);
    let outer = guard.watch.unwrap();
    assert_eq!(outer.z, 8.);
    face_approach(guard, zone, FIXED_DT, recheck - 1, |_, _, _| {
        panic!("early scan")
    });
    assert_eq!(guard.watch, Some(outer));
    face_approach(guard, zone, FIXED_DT, recheck, |_, _, _| true);
    assert_eq!(guard.watch.unwrap().z, 3.);
    d.order_squad(CapturePointId::C);
    assert!(d.infantry[0].watch.is_none());
}

#[test]
fn only_friendlies_divert_the_guards_attention_before_contact() {
    let (sim, mut d) = firing_lane(20.);
    d.infantry.truncate(2);
    d.infantry[0].snap.position = Vec3::ZERO;
    d.infantry[1].snap.position = Vec3::X * 5.;
    let open = |d: &SectorDirector| {
        Traffic::snapshot(&sim, d).clear_lane(
            &d.infantry[0],
            Vec3::Y * 1.25,
            Vec3::Y * 1.15 + Vec3::X * 18.,
        )
    };
    assert!(!open(&d));
    d.infantry[1].snap.faction = Faction::OrbitalCrown;
    assert!(open(&d));
}

#[test]
fn both_carrier_wings_have_overlapping_fields_of_fire() {
    let mut sim = concord(Faction::OrbitalCrown, |_| {});
    sim.issue_tactical_command(TacticalCommand::OrderSquadObjective(CapturePointId::C));
    let mut shared = [0; 2];
    for tick in 1..=30 * 60 {
        sim.step(PilotInput::default(), FIXED_DT);
        if tick < 510 || tick % 15 != 0 {
            continue;
        }
        let d = sim.skirmish.as_ref().unwrap();
        for (i, side) in [-1., 1.].into_iter().enumerate() {
            let entrance = Vec3::new(32., 1.15, side * 14.);
            let covering=d.infantry.iter().enumerate().filter(|(idx,b)|{
                if !b.snap.alive || b.snap.faction != Faction::OrbitalCrown || b.snap.objective != CapturePointId::C ||
                    b.snap.position.z*side<9. || b.velocity!=Vec3::ZERO {return false}
                let muzzle=b.snap.position+Vec3::Y*1.25;
                let delta=muzzle-entrance;
                let facing=Quat::from_rotation_y(b.snap.yaw)*Vec3::NEG_Z;
                facing.dot(-delta.normalize())>0.94 && !sim.legs_block_shot(muzzle,entrance) &&
                matches!(sim.raycast_combat_targets(entrance,delta.normalize(),delta.length(),None).1,Some(CombatHitTarget::Infantry(id)) if id==*idx)
            }).count();
            shared[i] += usize::from(covering >= 2);
        }
    }
    assert!(
        shared.iter().all(|&n| n >= 44),
        "shared wing coverage out of 87 samples {shared:?}"
    );
}
