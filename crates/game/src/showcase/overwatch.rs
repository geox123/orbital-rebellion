//! Two firing angles across the same wall in a single, continuous Mill skirmish.
use super::*;
use orbital_rebellion_engine::{
    CapturePointId::{A, B, C},
    CaptureZoneSpawn, Faction, SectorScene, SpawnerUnitKind, UnitSpawner,
};

// The director assigns A, B and C in spawner order. Move only the posts and
// the combatants for this take. The balcony, gate and north wall stay intact.
pub(super) fn deploy(scene: &mut SectorScene) {
    let near = vec3(-3.1, 0.16, -4.15);
    let defender = vec3(-3.1, 0., -19.8);
    let gate = vec3(0.5, 0.16, 2.);
    scene.capture_zones = [
        (A, "Mill balcony", near, 5.),
        (B, "North field", defender, 6.),
        (C, "South gate", gate, 7.),
    ]
    .into_iter()
    .map(|(id, title, position, radius)| CaptureZoneSpawn {
        id,
        title: title.into(),
        position,
        radius,
    })
    .collect();
    scene.unit_spawners = [
        ("Balcony", FrameModelKind::Spectre, near),
        ("North", FrameModelKind::LonghunterRifleman, defender),
        ("Gate", FrameModelKind::Spectre, vec3(0.5, 1.8, 65.)),
    ]
    .into_iter()
    .map(|(name, kind, pos)| {
        let crown = kind == FrameModelKind::Spectre;
        UnitSpawner {
            name: name.into(),
            faction: if crown {
                Faction::OrbitalCrown
            } else {
                Faction::ContinentalMilitia
            },
            unit: SpawnerUnitKind::Frame(kind),
            position: pos + Vec3::Y * 0.1,
            yaw: if crown { 0. } else { std::f32::consts::PI },
        }
    })
    .collect();
}

const CUT: u64 = 186;

pub(super) fn camera(u: f32, sim: &HeadlessSimulation) -> Option<CameraView> {
    let n = (u * 539.).round();
    let second = n >= CUT as f32;
    let (_, _, _, p) = sim
        .bot_frames_snapshot()
        .into_iter()
        .filter(|(_, _, kind, _)| *kind == FrameModelKind::Spectre)
        .nth(usize::from(second))?;
    if !second {
        // Start level with the bricks, then crane high enough to see the
        // Longhunter on the far side as it moves away from the first hit.
        let turn = ease(n, 5., 136.);
        let high = ease(p.y, 0.2, 7.8);
        let eye = vec3(4.5 - turn, 1.8 + 6. * turn + 8. * high, -5.7 + 9. * turn);
        return Some(look(eye, p + vec3(0., 3.6, -2.2 * turn)));
    }
    // Look through the gate as the second Spectre arrives. Slide to its
    // weapon side before it takes off, clear of both gate piers.
    if n < 306. {
        let sweep = ease(n, CUT as f32, 280.);
        let eye = vec3(1.2 + 9.5 * sweep, 1.35 + 0.52 * p.y, 0.6 + sweep * 4.8);
        return Some(look(eye, p + vec3(0., 3.6, -1.4 * sweep)));
    }
    // Reveal the long line of fire from the shoulder. Come back inside
    // before the landing so the south wall cannot cross the camera.
    let turn = ease(n, 306., 448.);
    let eye = p + vec3(6.2 + 5.6 * turn, 7.5 - 6. * turn, 6.8 - 9.2 * turn);
    Some(look(eye, p + vec3(0., 3.3, -3.8 + 1.5 * turn)))
}

#[test]
fn two_spectres_fire_from_different_heights_over_the_same_wall() {
    let shot = Shot::Overwatch;
    let mut sim = valley_skirmish(shot);
    let bots = sim.bot_frames_snapshot();
    let mut peak = [0_f32; 2];
    let mut fired = [false; 2];
    let mut tick = 0;
    for n in 0..540 {
        while tick < shot.tick((n + 1) as f32) as u64 {
            sim.step(shot.input(n), FIXED_DT);
            tick += 1;
        }
        let k = usize::from(n >= CUT);
        let id = bots[2 * k].0;
        let f = sim.frames().into_iter().find(|f| f.id == id).unwrap();
        peak[k] = peak[k].max(f.position.y);
        let (_, muzzle, _) = sim.frame_primary_weapon_info(id).unwrap();
        fired[k] |= f.flying()
            && sim
                .active_tracers()
                .iter()
                .any(|t| t.hit_target && t.age == FIXED_DT && t.start.distance(muzzle) < 0.01);
        let view = camera(shot.camera_progress(n, 540), &sim).unwrap();
        let core = f.position + Vec3::Y * 3.5;
        let delta = core - view.eye;
        let (clear, _) =
            sim.raycast_combat_targets_pub(view.eye, delta.normalize(), delta.length(), Some(id));
        assert!(
            (clear - delta.length()).abs() < 0.05
                && in_frame(clip_projection(&view).project_point3(core)),
            "blocked at frame {n}, eye {:?}, core {core:?}",
            view.eye
        );
    }
    let landed = [0, 2].map(|i| sim.frames().iter().any(|f| f.id == bots[i].0 && f.grounded));
    assert!(
        (3.8..=8.16).contains(&peak[0])
            && peak[1] > 8.16
            && fired == [true; 2]
            && landed == [true; 2],
        "peak {peak:?}, hits {fired:?}, landed {landed:?}"
    );
}
