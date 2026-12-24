//! Ultra rain. Advect drops in world space and recover the time and place
//! of contact analytically. Impacts use the live Sector collision scene, so
//! a fallen bridge stops sheltering the water without a second damage model.

use super::{ActiveSector, Air, HeadlessSimulation, Vec3, quad, variation};

const DROP: u32 = 49;
const RING: u32 = 50;
const GUST: f32 = 1.63;
const SPAN: f32 = 32.0;

fn travel(wind: Vec3, cross: Vec3, t: f32) -> Vec3 {
    wind * t + cross * ((1. - (GUST * t).cos()) / GUST)
}

// The renderer displaces the creek above its collision bed. Keep the same
// local coordinates and three wave components as water_motion in surface.wgsl.
fn creek_level(p: Vec3, t: f32) -> f32 {
    let x = p.x + 36.;
    let z = p.z + t * 0.92;
    let bank = ((x.abs() - 3.8) / 1.8).clamp(0., 1.);
    let swell = (1.4 * x + 2.63 * z - t * 3.21).sin() * 0.018
        + (-2.51 * x + 1.46 * z - t * 3.52).sin() * 0.011
        + (3.21 * x - 4.8 * z - t * 4.11).sin() * 0.007;
    -0.15 + swell * (1. - bank * bank * (3. - 2. * bank))
}

fn receiver(sector: ActiveSector, sim: &HeadlessSimulation, p: Vec3, t: f32) -> Option<f32> {
    // Cast from above the roof, not from the drop. A drop already inside
    // a building must never hit its floor. Only visible drops need a ray.
    let height = sim.ground_below(Vec3::new(p.x, 72., p.z), 105.);
    match sector {
        ActiveSector::ConcordValley if (p.x + 36.).abs() < 4.75 && p.z.abs() < 110. => {
            Some(height.unwrap_or(-1.).max(creek_level(p, t)))
        }
        ActiveSector::CoastalStarFort => Some(height.unwrap_or(-4.75)),
        _ => height,
    }
}

impl Air<'_> {
    pub(super) fn downpour(
        &mut self,
        sector: ActiveSector,
        sim: &HeadlessSimulation,
        wind: Vec3,
        cross: Vec3,
    ) {
        let storm = sector == ActiveSector::CoastalStarFort;
        let drift = travel(wind, cross, self.time);
        let wind_now = wind + cross * (self.time * GUST).sin();
        let strength = if storm { 0.24 } else { 0.172 };
        for i in 0..5600u32 {
            let seed = i.wrapping_mul(0x823f_381b);
            let random = |n| variation(seed.wrapping_add(n));
            let scale = 0.48 + 0.28 * random(3);
            let world = Vec3::new(random(0), random(1), random(2)) * SPAN + drift * scale;
            let p = world + ((self.eye - world) / SPAN).round() * SPAN;
            let d2 = p.distance_squared(self.eye);
            if d2 > 15.5 * 15.5 || !self.visible(p, 0.43) {
                continue;
            }
            let d = d2.sqrt();
            let opacity = ((15.5 - d) * 0.19).clamp(0., 1.) * ((d - 0.55) * 0.78).clamp(0., 1.);
            if opacity < 0.005 {
                continue;
            }
            let velocity = wind_now * scale;
            let surface = receiver(sector, sim, p, self.time).unwrap_or(-100.);
            let age = (p.y - surface) / velocity.y;
            if age <= 0. {
                let axis = -velocity * (0.005 + 0.0062 * random(6)).min(-0.5 * age);
                let side = (p - self.eye).cross(axis).normalize_or(self.right);
                // Keep a subpixel streak sampleable, then reduce its energy
                // as coverage falls. Defocus large streaks near the lens.
                let width = 0.0022 + d * 0.00109 + 0.002 * (2. - d).max(0.);
                let alpha = strength * opacity * (0.6 + 0.67 * random(5)) / (1. + 0.054 * d);
                quad(
                    self.out,
                    p,
                    side * width,
                    axis,
                    [0.63, 0.73, 0.83, alpha],
                    DROP,
                );
            } else if age < 0.17 && d < 10.5 && (-0.2..0.6).contains(&surface) {
                // Reverse the same gust integral, so a spray stays at the
                // strike point while the drop's virtual path continues below.
                let hit = p + (travel(wind, cross, self.time - age) - drift) * scale;
                if receiver(sector, sim, hit, self.time).is_some_and(|y| (y - hit.y).abs() < 0.035)
                {
                    self.splash(hit, age, seed, d);
                }
            }
        }
    }

    fn splash(&mut self, p: Vec3, age: f32, seed: u32, d: f32) {
        let value = |n| variation(seed.wrapping_add(n));
        let gain = ((10.5 - d) * 0.21).clamp(0., 1.) * ((d - 0.59) * 1.65).clamp(0., 1.);
        let life = age / 0.17;
        let alpha = gain * (1. - life).powi(2);
        let radius = (0.016 + age * 0.60) * (0.76 + 0.52 * value(8));
        quad(
            self.out,
            p + Vec3::Y * 0.003,
            Vec3::X * radius,
            Vec3::Z * radius,
            [0.60, 0.70, 0.78, 0.20 * alpha],
            RING,
        );
        // Ballistic beads break off the expanding rim. Their short trails
        // tilt with the instantaneous velocity on the way up and back down.
        for j in 0..4u32 {
            let theta =
                std::f32::consts::FRAC_PI_2 * j as f32 + 3.5 * value(10) + 0.84 * value(11 + j);
            let (s, c) = theta.sin_cos();
            let speed = 0.32 + 0.46 * value(16 + j);
            let v = Vec3::new(c * speed + 0.085, 0.46 + 0.37 * value(20 + j), s * speed);
            let offset = (v - Vec3::Y * (4.905 * age)) * age;
            if offset.y < 0.002 {
                continue;
            }
            let center = p + offset;
            let axis = (v - Vec3::Y * (9.81 * age)) * 0.008;
            let side = (center - self.eye).cross(axis).normalize_or(self.right);
            let width = 0.0027 + 0.00084 * d;
            let coverage = (offset.y * 120.).min(1.);
            quad(
                self.out,
                center,
                side * width,
                axis,
                [0.69, 0.79, 0.86, 0.42 * coverage * gain * (1. - life)],
                DROP,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        atmosphere::append_atmosphere, combat_visuals::DynamicMeshes, renderer::CameraView,
    };
    use orbital_rebellion_engine::{PilotTuning, SectorScene};

    fn simulation(name: &str) -> HeadlessSimulation {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let scene = SectorScene::load_glb(root.join(format!("scenes/{name}.glb"))).unwrap();
        HeadlessSimulation::new(
            &scene,
            PilotTuning::load_ron(root.join("tuning/pilot.ron")).unwrap(),
        )
    }

    #[test]
    fn a_roof_intercepts_rain_above_the_creek() {
        let sim = simulation("concord_valley");
        let sector = ActiveSector::ConcordValley;
        let p = Vec3::new(-36., 1.8, 0.);
        assert!(receiver(sector, &sim, p, 0.).unwrap() > 6.);
        let exposed = p + Vec3::Z * 17.;
        let level = receiver(sector, &sim, exposed, 0.75).unwrap();
        assert!((level - creek_level(exposed, 0.75)).abs() < 0.001);
    }

    #[test]
    fn rain_contacts_are_repeatable_and_follow_raised_paving() {
        let sim = simulation("colonial_courtyard");
        let sector = ActiveSector::Courtyard;
        let camera = CameraView {
            eye: Vec3::new(0., 1.65, 10.),
            yaw: 0.,
            pitch: -0.4,
            roll: 0.,
        };
        let draw = || {
            let mut meshes = DynamicMeshes::default();
            append_atmosphere(&mut meshes, sector, camera, 2.1, 2, Some(&sim));
            meshes.particle_verts
        };
        let v = draw();
        assert_eq!(v, draw());
        assert!(v.iter().any(|p| p.material_id == DROP));
        assert!(v.iter().any(|p| p.material_id == RING));
        assert!(
            v.iter()
                .all(|p| Vec3::from_array(p.position).is_finite()
                    && (0.0..=1.0).contains(&p.color[3]))
        );
        let y = receiver(sector, &sim, camera.eye, 2.1).unwrap();
        assert!((y - 0.04).abs() < 0.001);
    }
}
