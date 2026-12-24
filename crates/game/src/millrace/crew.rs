//! The crew leave through the first opening cut by the Sapper and run
//! for the east end of the bridge. They contribute no capture weight.
use super::{HOLD, Mission};
use glam::{Vec3, vec3};

const STAGGER: u32 = 24;
const RUN: u32 = HOLD - STAGGER * 2;

impl Mission {
    pub(crate) fn crew(&self) -> [Option<(Vec3, f32)>; 3] {
        std::array::from_fn(|i| {
            let ticks = self.hold_ticks.checked_sub(i as u32 * STAGGER)?;
            if ticks == 0 {
                return None;
            }
            let path = path(self.breach_x, i);
            let t = ticks.min(RUN) as f32 / RUN as f32;
            let feet = sample(path, t);
            // Look a short way around each corner to ease the change of heading.
            let facing = sample(path, (t + 0.023).min(1.)) - sample(path, (t - 0.015).max(0.));
            Some((feet, (-facing.x).atan2(-facing.z)))
        })
    }

    pub(super) fn crew_focus(&self) -> Vec3 {
        let crew = self.crew();
        let middle = crew[1].or(crew[0]);
        middle.map_or(vec3(self.breach_x, 0., -12.), |(p, _)| p) + Vec3::Y * 1.5
    }
}

fn path(bay: f32, runner: usize) -> [Vec3; 4] {
    // Clear the diagonal timber braces when the balcony is still standing.
    let x = if (bay.abs() - 4.4).abs() < 0.1 {
        bay.signum() * 5.15
    } else {
        bay
    };
    [
        vec3(x, 0.16, -13.7),
        vec3(x, 0.16, -5.7),
        vec3(-15., 0.16, -4.5),
        vec3(-24., 0.08, (runner as f32 - 1.) * 1.25),
    ]
}

fn sample(path: [Vec3; 4], t: f32) -> Vec3 {
    let lengths = [0, 1, 2].map(|i| path[i].distance(path[i + 1]));
    let mut metres = t * lengths.iter().sum::<f32>();
    for (i, length) in lengths.into_iter().enumerate() {
        if metres <= length {
            let mut p = path[i].lerp(path[i + 1], metres / length);
            p.y = if p.x < -17. { 0.08 } else { 0.16 };
            return p;
        }
        metres -= length;
    }
    path[3]
}

#[test]
fn every_breach_clears_the_balcony_and_reaches_the_bridge_at_a_run() {
    for bay in [-8.8, -4.4, 0., 4.4, 8.8] {
        for i in 0..3 {
            let path = path(bay, i);
            let mut last = path[0];
            for tick in 1..=RUN {
                let p = sample(path, tick as f32 / RUN as f32);
                if p.z < -5.7 {
                    assert!((p.x - bay).abs() < 1.);
                    assert!((p.x.abs() - 3.74).abs() > 1. && (p.x.abs() - 7.61).abs() > 1.);
                }
                assert!((p - last).with_y(0.).length() * 60. < 4.8);
                last = p;
            }
            assert!(last.distance(path[3]) < 0.001);
        }
    }
}
