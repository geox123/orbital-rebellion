//! Sweep each fitted sole independently. A heel strike and the following
//! roll onto the toe displace water only once.
use super::{Impact, surface};
use crate::{ActiveSector, motion::Stride};
use glam::{Mat4, Vec3};
use orbital_rebellion_engine::{FrameCombatSnapshot, FrameModelKind};
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct Feet {
    tracks: HashMap<u32, Track>,
}

struct Track {
    kind: FrameModelKind,
    root: Vec3,
    boots: [Boot; 2],
}

#[derive(Default)]
struct Boot {
    previous: [Vec3; 2],
    armed: bool,
}

impl Feet {
    pub(super) fn sample(
        &mut self,
        combats: &[FrameCombatSnapshot],
        strides: &HashMap<u32, Stride>,
        sector: ActiveSector,
        time: f32,
        dt: f32,
        mut emit: impl FnMut(Impact),
    ) {
        self.tracks
            .retain(|id, _| combats.iter().any(|c| c.frame_id == *id));
        for c in combats {
            let Some(stride) = strides
                .get(&c.frame_id)
                .filter(|s| s.powered && !c.downed && c.active_graft.is_none())
            else {
                self.tracks.remove(&c.frame_id);
                continue;
            };
            let track = self.tracks.entry(c.frame_id).or_insert_with(|| Track {
                kind: c.kind,
                root: c.position,
                boots: Default::default(),
            });
            // Match Motion's reset on a Chassis change or teleport.
            if track.kind != c.kind || track.root.distance_squared(c.position) > 16. {
                track.boots = Default::default();
            }
            track.kind = c.kind;
            track.root = c.position;
            let model = Mat4::from_rotation_translation(c.tilt_rotation(), c.position);
            let [lh, lt, rh, rt] = stride
                .sole_capsules(c.kind, model)
                .map(|[x, y, z, _]| Vec3::new(x, y, z));
            for (boot, points) in track.boots.iter_mut().zip([[lh, lt], [rh, rt]]) {
                if let Some(hit) = boot.step(points, sector, time, dt) {
                    emit(hit);
                }
            }
        }
    }
}

impl Boot {
    fn step(
        &mut self,
        points: [Vec3; 2],
        sector: ActiveSector,
        time: f32,
        dt: f32,
    ) -> Option<Impact> {
        let previous = std::mem::replace(&mut self.previous, points);
        let levels = points.map(|p| surface(sector, p, time));
        if !self.armed || dt <= 0. {
            // On spawn and after contact, both ends must clear the swell.
            self.armed = (0..2).all(|i| levels[i].is_none_or(|(y, _)| points[i].y > y + 0.10));
            return None;
        }
        let first = (0..2)
            .filter_map(|i| {
                let (y, puddle) = levels[i]?;
                let (from, to) = (previous[i], points[i]);
                let fall = (from.y - to.y) / dt;
                // Allow a centimetre for the fitted sole above the paving.
                let margin = if puddle { 0.01 } else { 0. };
                if to.y > y + margin || fall < 0.15 {
                    return None;
                }
                let old_y = surface(sector, from, time - dt).map_or(y, |(level, _)| level);
                let gap = from.y - old_y;
                if gap <= 0. {
                    return None;
                }
                let t = gap / (gap + (y - to.y).max(0.));
                let age = (1. - t) * dt;
                let pos = from.lerp(to, t);
                let (height, puddle) = surface(sector, pos, time - age)?;
                Some(Impact {
                    pos: pos.with_y(height),
                    age,
                    strength: (0.5 + fall * 0.085).min(1.5),
                    puddle,
                })
            })
            .max_by(|a, b| a.age.total_cmp(&b.age));
        if first.is_some() {
            self.armed = false;
        }
        first
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{motion::Motion, showcase::Shot};
    use glam::vec3;
    use orbital_rebellion_engine::{FIXED_DT, HeadlessSimulation, PilotTuning, SectorScene};

    #[test]
    fn first_contact_interpolates_position_and_age_then_latches_through_toe_roll() {
        let mut boot = Boot::default();
        let mut step = |x, heel, toe| {
            boot.step(
                [vec3(x, heel, 1.), vec3(x, toe, 0.)],
                ActiveSector::Courtyard,
                1.,
                0.05,
            )
        };
        assert!(step(0., 0.04, 0.04).is_none());
        assert!(step(0., 0.34, 0.44).is_none());
        let first = step(1., -0.26, -0.06).unwrap();
        assert!(first.puddle);
        assert!(first.pos.distance(vec3(0.5, 0.04, 1.)) < 1e-5);
        assert!((first.age - 0.025).abs() < 1e-5);
        assert!(step(1., 0.24, 0.04).is_none());
        assert!(step(1., 0.04, 0.03).is_none());
        assert!(step(1., 0.18, 0.18).is_none());
        let toe = step(1., 0.12, 0.04).unwrap();
        assert_eq!(toe.pos.z, 0.);
        assert!(toe.strength < first.strength);
    }

    #[test]
    fn a_bridge_step_and_an_idle_boot_in_swell_are_silent() {
        let mut boot = Boot::default();
        let mut step = |y, t| {
            boot.step(
                [vec3(-36., y, 0.), vec3(-36., y, 1.)],
                ActiveSector::ConcordValley,
                t,
                FIXED_DT,
            )
        };
        assert!(step(1.5, 0.).is_none());
        assert!(step(0.3, FIXED_DT).is_none());
        let hit = step(-0.24, 2. * FIXED_DT).unwrap();
        assert!(!hit.puddle && hit.age > 0. && hit.age < FIXED_DT);
        for tick in 3..240 {
            assert!(step(-0.15, tick as f32 * FIXED_DT).is_none());
        }
    }

    #[test]
    fn showcase_footfalls_reach_the_paving_and_the_creek() {
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        for (shot, sector, scene_name, count) in [
            (
                Shot::SilverStreet,
                ActiveSector::Courtyard,
                "colonial_courtyard",
                156,
            ),
            (
                Shot::Undertow,
                ActiveSector::ConcordValley,
                "concord_valley",
                238,
            ),
        ] {
            let mut scene =
                SectorScene::load_glb(assets.join(format!("scenes/{scene_name}.glb"))).unwrap();
            shot.dress_set(&mut scene);
            let tuning = PilotTuning::load_ron(assets.join("tuning/pilot.ron")).unwrap();
            let mut sim = HeadlessSimulation::new(&scene, tuning);
            shot.prepare_scene(&mut sim, &scene);
            let mut motion = Motion::default();
            let mut feet = Feet::default();
            let mut hit_times = Vec::new();
            for n in 0..count {
                let frame = n as f32;
                if shot.tick(frame + 1.).floor() == shot.tick(frame).floor() {
                    continue;
                }
                sim.step(shot.input(n), FIXED_DT);
                let subject = sim.active_frame().unwrap();
                let mut c = sim.frame_combat_snapshot(subject.id).unwrap();
                let mut strides = motion.step(&[subject], FIXED_DT);
                let stride = strides.get_mut(&subject.id).unwrap();
                motion.ground(stride, &c, &sim, subject.position, FIXED_DT);
                stride.brace(&mut c);
                let time = shot.tick(frame + 1.) * FIXED_DT;
                feet.sample(&[c], &strides, sector, time, FIXED_DT, |hit| {
                    assert_eq!(hit.puddle, sector == ActiveSector::Courtyard);
                    assert!((0.0..=FIXED_DT).contains(&hit.age));
                    if !hit.puddle || super::super::basin(glam::vec2(hit.pos.x, hit.pos.z)) > 0.43 {
                        hit_times.push(n);
                    }
                });
            }
            assert!(!hit_times.is_empty(), "no sole entered water in {sector:?}");
            if sector == ActiveSector::ConcordValley {
                // The boot breaks the surface before the Chassis reaches the bed.
                assert!(
                    hit_times.iter().any(|n| (90..=125).contains(n)),
                    "no landing splash in {hit_times:?}"
                );
            }
        }
    }
}
