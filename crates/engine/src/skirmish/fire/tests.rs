use super::*;
use crate::FIXED_DT;
use crate::frame::Faction::{ContinentalMilitia, OrbitalCrown};
use crate::scene::{CapturePointId, CaptureZoneSpawn, SectorScene, SpawnerUnitKind, UnitSpawner};
use crate::skirmish::{INFANTRY_MAX_HEALTH, INFANTRY_TICKET_COST, MatchOutcome, SkirmishConfig};

fn skirmish() -> SectorDirector {
    // The Militia shooters at indices 0 and 3 are scheduled together. Each
    // has a different nearest enemy, but Crown 01 is closer to the squad.
    let pads = [
        ("Militia", "00", ContinentalMilitia, 0., -4.),
        ("Crown", "00", OrbitalCrown, 10., -4.),
        ("Crown", "01", OrbitalCrown, 9., 4.),
        ("Militia", "01", ContinentalMilitia, 0., 4.),
        // Complete the squad but leave three members out of contact.
        ("Militia", "02", ContinentalMilitia, -60., -4.),
        ("Militia", "03", ContinentalMilitia, -60., 0.),
        ("Militia", "04", ContinentalMilitia, -60., 4.),
    ];
    let scene = SectorScene {
        meshes: vec![],
        colliders: vec![],
        grapple_anchors: vec![],
        target_dummies: vec![],
        weapon_pickups: vec![],
        frame_weapon_pickups: vec![],
        frame_spawns: vec![],
        capture_zones: vec![CaptureZoneSpawn {
            id: CapturePointId::B,
            title: "B".into(),
            position: Vec3::ZERO,
            radius: 5.,
        }],
        unit_spawners: pads
            .into_iter()
            .map(|(side, slot, faction, x, z)| UnitSpawner {
                name: format!("Spawner_{side}Inf_{slot}"),
                faction,
                unit: SpawnerUnitKind::Infantry,
                position: Vec3::new(x, 0., z),
                yaw: 0.,
            })
            .collect(),
        foliage_trees: vec![],
        pilot_spawn: Vec3::ZERO,
        pilot_spawn_yaw: 0.,
        has_pilot_spawn: false,
    };
    let mut director = SectorDirector::from_scene(&scene, SkirmishConfig::default());
    director.ai_tick_counter = 2;
    for bot in &mut director.infantry {
        bot.snap.objective = CapturePointId::B;
        bot.fire_cooldown = if bot.snap.faction == ContinentalMilitia {
            0.
        } else {
            5.
        };
    }
    director
}

#[test]
fn squad_focuses_fire_but_each_rifle_needs_a_clear_shot() {
    let mut director = skirmish();
    let shots = director.step_infantry(FIXED_DT, |_, _| {}, |_, _| true);
    assert_eq!(shots.len(), 2);
    assert_eq!(shots[0].start, Vec3::new(0., 1.25, -4.));
    assert_eq!(shots[0].end, Vec3::new(9., 1.15, 4.));
    assert_eq!(shots[0].end, shots[1].end);
    assert_eq!(
        director.infantry[2].snap.health,
        INFANTRY_MAX_HEALTH - 2. * DAMAGE
    );

    let mut director = skirmish();
    let shots = director.step_infantry(FIXED_DT, |_, _| {}, |start, end| start.z == end.z);
    assert_eq!(shots.len(), 2);
    assert_eq!(shots[0].end, Vec3::new(10., 1.15, -4.));
    assert_eq!(shots[1].end, Vec3::new(9., 1.15, 4.));
    assert_eq!(director.infantry[0].snap.yaw, -std::f32::consts::FRAC_PI_2);
    assert!(director.infantry[0].holding_aim);
    for _ in 0..60 {
        director.step_infantry(FIXED_DT, |_, _| {}, |_, _| false);
    }
    assert!(!director.infantry[0].holding_aim);
    assert_eq!(
        director.infantry[1].snap.health,
        INFANTRY_MAX_HEALTH - DAMAGE
    );
}

#[test]
fn an_order_prioritizes_enemies_inside_the_zone_if_visible() {
    // Crown 00 is farther from both the formation center and the second
    // shooter. The second shooter can only see Crown 01 in the blocked case.
    for blocked in [false, true] {
        let mut director = skirmish();
        director.zones[0].position = director.infantry[1].snap.position;
        director.order_squad(CapturePointId::B);
        let shots = director.step_infantry(
            FIXED_DT,
            |_, _| {},
            |start, end| !blocked || start.z == end.z,
        );
        assert_eq!(shots.len(), 2);
        assert_eq!(shots[0].end, Vec3::new(10., 1.15, -4.));
        assert_eq!(
            shots[1].end,
            if blocked {
                Vec3::new(9., 1.15, 4.)
            } else {
                shots[0].end
            }
        );
    }
}

#[test]
fn teammate_crossing_the_lane_blocks_this_tick_and_cover_is_rechecked() {
    let mut director = skirmish();
    director.infantry[3].fire_cooldown = 5.;
    director.infantry[2].snap.position = Vec3::X * (INFANTRY_FIRE_RANGE + 1.);
    let shots = director.step_infantry(
        FIXED_DT,
        |bot, _| {
            if bot.snap.id == 4 {
                bot.snap.position = Vec3::new(5., 0., -4.);
            }
        },
        |_, _| true,
    );
    assert!(shots.is_empty());
    assert_eq!(director.infantry[1].snap.health, INFANTRY_MAX_HEALTH);
    director.damage_infantry(3, INFANTRY_MAX_HEALTH);
    for _ in 0..3 {
        let shots = director.step_infantry(0.06, |_, _| {}, |_, _| false);
        assert!(shots.is_empty());
    }
    assert_eq!(director.infantry[1].snap.health, INFANTRY_MAX_HEALTH);
    for _ in 0..3 {
        director.step_infantry(0.06, |_, _| {}, |_, _| true);
    }
    assert_eq!(
        director.infantry[1].snap.health,
        INFANTRY_MAX_HEALTH - DAMAGE
    );
}

#[test]
fn lethal_exchange_resolves_both_shots_and_charges_each_side_once() {
    let mut director = skirmish();
    director.infantry[3].snap.faction = OrbitalCrown;
    director.infantry[0].snap.health = DAMAGE;
    director.infantry[3].snap.health = DAMAGE;
    let shots = director.step_infantry(FIXED_DT, |_, _| {}, |_, _| true);
    assert_eq!(shots.len(), 2);
    assert!(!director.infantry[0].snap.alive);
    assert!(!director.infantry[3].snap.alive);
    let remaining = director.config.starting_tickets - INFANTRY_TICKET_COST;
    assert_eq!(director.militia_tickets, remaining);
    assert_eq!(director.crown_tickets, remaining);
}

#[test]
fn seeing_a_rifle_just_out_of_range_does_not_fire_or_create_a_contact() {
    let mut d = skirmish();
    let target = Vec3::new(INFANTRY_FIRE_RANGE + 1., 0., -4.);
    d.infantry[1].snap.position = target;
    d.infantry[2].snap.alive = false;
    let before = d.infantry[0].snap.yaw;
    assert!(volley(&mut d, vec![0], |_, _| true).is_empty());
    let bot = &d.infantry[0];
    assert_eq!(bot.snap.rifle_sight, Some(target + Vec3::Y * 1.15));
    assert_eq!(bot.snap.yaw, before);
    assert!(bot.rifle_contact.is_none());
    assert_eq!(bot.fire_cooldown, RETRY_INTERVAL);
    assert_eq!(d.infantry[1].snap.health, INFANTRY_MAX_HEALTH);
    assert!(volley(&mut d, vec![0], |_, _| false).is_empty());
    assert_eq!(d.infantry[0].snap.rifle_sight, None);
    d.infantry[1].snap.position.x = INFANTRY_FIRE_RANGE - 1.;
    assert_eq!(volley(&mut d, vec![0], |_, _| true).len(), 1);
    assert!(d.infantry[0].snap.rifle_sight.is_none());
}

#[test]
fn no_local_volley_in_multiplayer_or_after_victory() {
    for multiplayer in [false, true] {
        let mut director = skirmish();
        director.multiplayer_managed = multiplayer;
        if !multiplayer {
            director.outcome = MatchOutcome::Victory {
                winner: OrbitalCrown,
            };
        }
        let shots = director.step_infantry(FIXED_DT, |_, _| {}, |_, _| panic!("unexpected shot"));
        assert!(shots.is_empty());
    }
}
