//! Wind-driven mist and Ultra rain. Recover strikes from world-space
//! trajectories. Impacts use the live Sector collision scene, so
//! a fallen bridge stops sheltering the water without a second damage model.

use super::{
    ActiveSector, Air, CROSSWIND, GUST, HeadlessSimulation, SPRAY, Vec3, fade, quad, variation,
};

const DROP: u32 = 49;
const RING: u32 = 50;
const SPAN: f32 = 32.0;
const SPLASH_LIFE: f32 = 0.17;

pub(super) fn travel(wind: Vec3, cross: Vec3, t: f32) -> Vec3 {
    wind * t + cross * ((1. - (GUST * t).cos()) / GUST)
}

// The square terrace and its rotated wing share the same centre.
fn offshore(p: Vec3) -> f32 {
    let q = p.abs();
    (q.x.max(q.z) - 48.).min((q.x + q.z) * std::f32::consts::FRAC_1_SQRT_2 - 46.)
}

/// Height at XZ, including the displacement in surface.wgsl::water_motion.
/// Overhead structures and the terrain covering the banks are separate.
pub(crate) fn water_level(sector: ActiveSector, p: Vec3, time: f32) -> Option<f32> {
    match sector {
        ActiveSector::ConcordValley => {
            let x = p.x + 36.;
            if x.abs() > 6.625 || p.z.abs() > 110. {
                return None;
            }
            // Invert the feathered bank in renderer/water.rs. The centre
            // of the ribbon is flat, so only the outer strip needs a solve.
            let mut bed = -0.15;
            if x.abs() > 4.5 {
                let mut u = x / 6.5;
                for _ in 0..2 {
                    u = x / (6.5 + 0.125 * (p.z * 1.27 + u).sin());
                }
                if u.abs() > 1. {
                    return None;
                }
                bed -= 0.75 * ((u.abs() - 0.71).max(0.) / 0.29).powi(2);
            }
            let z = p.z + time * 0.92;
            let bank = ((x.abs() - 3.8) / 1.8).clamp(0., 1.);
            let swell = (1.4 * x + 2.63 * z - time * 1.57).sin() * 0.018
                + (-2.51 * x + 1.46 * z - time * 1.92).sin() * 0.011
                + (1.21 * x - 4.8 * z - time * 2.11).sin() * 0.007;
            Some(bed + swell * (1. - bank * bank * (3. - 2. * bank)))
        }
        ActiveSector::CoastalStarFort if p.x.abs().max(p.z.abs()) <= 310. && offshore(p) > 0. => {
            Some(
                -4.75
                    + (0.19 * p.x + 0.36 * p.z - time * 1.96).sin() * 0.38
                    + (-0.26 * p.x + 0.53 * p.z - time * 2.41).sin() * 0.21
                    + (0.72 * p.x + 0.28 * p.z - time * 2.77).sin() * 0.098
                    + (0.33 * p.x + 1.26 * p.z - time * 3.44).sin() * 0.046,
            )
        }
        _ => None,
    }
}

struct Surface {
    level: f32,
    water: bool,
}

fn receiver(sector: ActiveSector, sim: &HeadlessSimulation, p: Vec3, t: f32) -> Option<Surface> {
    // Cast from above the roof, not from the drop. A drop already inside
    // a building must never hit its floor. Only visible drops need a ray.
    let ground = sim.ground_below(p.with_y(72.), 105.);
    if ground.is_none_or(|y| y < 0.)
        && let Some(level) = water_level(sector, p, t)
        && ground.is_none_or(|y| y < level)
    {
        return Some(Surface { level, water: true });
    }
    ground.map(|level| Surface {
        level,
        water: false,
    })
}

struct Strike {
    point: Vec3,
    age: f32,
    water: bool,
}

// Rewind the gust integral to the crossing. Correct for the slope and
// motion of the receiver at that instant, including a moving wave face.
fn strike(
    sector: ActiveSector,
    sim: &HeadlessSimulation,
    p: Vec3,
    time: f32,
    wind: Vec3,
    cross: Vec3,
    mut age: f32,
) -> Option<Strike> {
    let phase = (time * GUST).cos();
    for _ in 0..4 {
        if !(0.0..SPLASH_LIFE * 1.4).contains(&age) {
            break;
        }
        let t = time - age;
        let hit = p - wind * age + cross * ((phase - (t * GUST).cos()) / GUST);
        let surface = receiver(sector, sim, hit, t)?;
        let error = hit.y - surface.level;
        if error.abs() < 0.002 {
            return (age < SPLASH_LIFE).then_some(Strike {
                point: hit.with_y(surface.level),
                age,
                water: surface.water,
            });
        }
        age += error / wind.y;
    }
    None
}

impl Air<'_> {
    pub(super) fn wind_mist(&mut self, sector: ActiveSector, sim: Option<&HeadlessSimulation>) {
        let storm = sector == ActiveSector::CoastalStarFort;
        let gust = CROSSWIND * (0.32 * (1. - (self.time * GUST).cos()));
        for i in 0..if self.high { 28 } else { 14 } {
            let age = (self.time / 26. + variation(i + 73)).fract();
            let start = Vec3::new(variation(i + 21) - 0.5, 0., variation(i) - 0.5) * 65.;
            let pos = start + self.wind * (6.5 * age) + gust;
            let mut p = pos + ((self.eye - pos) / 65.).round() * Vec3::new(65., 0., 65.);
            let shore = if storm {
                (offshore(p).abs() / 4.).min(1.)
            } else {
                1.
            };
            // Keep low mist under a bridge or gallery. Never anchor a bank
            // to a rooftop. At sea follow the mean swell rather than bobbing
            // the entire bank up and down with individual crests.
            let ground = sim.and_then(|s| s.ground_below(p.with_y(2.5), 9.));
            let surface = water_level(sector, p, self.time)
                .map(|y| if storm { -4.75 + 0.18 * (y + 4.75) } else { y });
            p.y = match (ground, surface) {
                (Some(a), Some(b)) => a.max(b),
                (a, b) => a.or(b).unwrap_or(0.),
            };
            let low = i % 3 == 0;
            p.y += if low {
                0.25
            } else {
                0.45 + variation(i + 81) * 1.7
            };
            let d = self.eye.distance(p);
            let opacity = fade(age)
                * shore
                * ((d - 5.) * 0.13).clamp(0., 1.)
                * ((28. - d) * 0.14).clamp(0., 1.);
            self.plume(
                p,
                7. + variation(i + 120) * 6.,
                if low {
                    0.73
                } else {
                    1.1 + variation(i + 189) * 2.3
                },
                [0.52, 0.57, 0.63, 0.14 * opacity],
                SPRAY,
            );
        }
    }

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
            let age = receiver(sector, sim, p, self.time)
                .map_or(-1., |surface| (p.y - surface.level) / velocity.y);
            if age <= 0. {
                let axis = -velocity * (0.005 + 0.0062 * random(6));
                let side = (p - self.eye).cross(axis).normalize_or(self.right);
                // Keep a subpixel streak sampleable, then reduce its energy
                // as coverage falls. Defocus large streaks near the lens.
                let width = 0.0022 + d * 0.00109 + 0.002 * (2. - d).max(0.);
                let alpha = strength * opacity * (0.6 + 0.67 * random(5)) / (1. + 0.054 * d);
                quad(
                    self.out,
                    p + axis,
                    side * width,
                    axis,
                    [0.63, 0.73, 0.83, alpha],
                    DROP,
                );
            } else if d < 14.
                && age < SPLASH_LIFE * 1.4
                && let Some(hit) =
                    strike(sector, sim, p, self.time, wind * scale, cross * scale, age)
            {
                self.splash(sector, hit, seed);
            }
        }
    }

    fn splash(&mut self, sector: ActiveSector, hit: Strike, seed: u32) {
        let Strike {
            point: p,
            age,
            water,
        } = hit;
        let value = |n| variation(seed.wrapping_add(n));
        let d = self.eye.distance(p);
        let gain = ((10.5 - d) * 0.21).clamp(0., 1.) * ((d - 0.59) * 1.65).clamp(0., 1.);
        if gain <= 0.002 || !self.visible(p, 0.25) {
            return;
        }
        let life = age / SPLASH_LIFE;
        let alpha = gain * (1. - life).powi(2);
        let radius = (0.016 + age * 0.60) * (0.76 + 0.52 * value(8));
        // The rim moves with the water, while airborne beads keep the
        // elevation of the original strike. Tilt the rim to the local wave.
        let mut center = p;
        let mut right = Vec3::X * radius;
        let mut forward = Vec3::Z * radius;
        if water && let Some(y) = water_level(sector, p, self.time) {
            center.y = y;
            right.y = water_level(sector, p + right, self.time).unwrap_or(y) - y;
            forward.y = water_level(sector, p + forward, self.time).unwrap_or(y) - y;
        }
        quad(
            self.out,
            center + Vec3::Y * 0.004,
            right,
            forward,
            [0.60, 0.70, 0.78, 0.20 * alpha],
            RING,
        );
        if water && seed.is_multiple_of(4) {
            let drift = Vec3::new(0.46, 0.22, 0.24) * age;
            self.plume(
                center + drift,
                0.04 + age * 0.68,
                0.025 + age * 0.39,
                [0.64, 0.74, 0.83, 0.10 * gain * fade(life)],
                SPRAY,
            );
        }
        // Ballistic beads break off the expanding rim. Their short trails
        // tilt with the instantaneous velocity on the way up and back down.
        for j in 0..4u32 {
            let theta =
                std::f32::consts::FRAC_PI_2 * j as f32 + 3.5 * value(10) + 0.84 * value(11 + j);
            let (s, c) = theta.sin_cos();
            let speed = 0.32 + 0.46 * value(16 + j);
            let v = Vec3::new(c * speed + 0.085, 0.46 + 0.37 * value(20 + j), s * speed);
            let offset = (v - Vec3::Y * (4.905 * age)) * age;
            let clearance = p.y + offset.y - center.y;
            if clearance < 0.002 {
                continue;
            }
            let center = p + offset;
            let axis = (v - Vec3::Y * (9.81 * age)) * 0.008;
            let side = (center - self.eye).cross(axis).normalize_or(self.right);
            let width = 0.0027 + 0.00084 * d;
            let coverage = (clearance * 120.).min(1.);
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
    fn water_samples_match_shader_phases_and_sector_geometry() {
        let valley = ActiveSector::ConcordValley;
        let fort = ActiveSector::CoastalStarFort;
        // Reference values from water_motion at creek UV (1.3, 17)
        // and Atlantic UV (-84, 24). The probe elevation is immaterial.
        let creek = Vec3::new(-34.7, 40., 17.);
        let sea = Vec3::new(-84., -15., 24.);
        assert!((water_level(valley, creek, 0.75).unwrap() + 0.14170645).abs() < 0.00001);
        assert!((water_level(fort, sea, 1.7).unwrap() + 4.646931).abs() < 0.00001);
        assert!(water_level(valley, creek.with_x(-30.), 0.).unwrap() < -0.4);
        assert!(water_level(valley, creek.with_x(-29.), 0.).is_none());
        assert!(water_level(valley, creek.with_z(111.), 0.).is_none());
        assert!(water_level(fort, Vec3::X * 60., 0.).is_none());
        assert!(water_level(fort, Vec3::new(47., 0., 46.), 0.).is_none());
        assert!(water_level(fort, sea.with_x(-311.), 0.).is_none());
        assert!(water_level(ActiveSector::Courtyard, creek, 0.).is_none());
    }

    #[test]
    fn offshore_mist_tracks_the_waterline_even_without_collision_queries() {
        let draw = |time| {
            let mut meshes = DynamicMeshes::default();
            Air {
                out: &mut meshes,
                eye: Vec3::new(-84., -3., 24.),
                forward: -Vec3::Z,
                right: Vec3::X,
                up: Vec3::Y,
                time,
                wind: super::super::wind(ActiveSector::CoastalStarFort),
                high: true,
            }
            .wind_mist(ActiveSector::CoastalStarFort, None);
            meshes.particle_verts
        };
        let mist = draw(1.7);
        assert!(!mist.is_empty());
        assert!(mist == draw(1.7) && mist != draw(1.8));
        for quad in mist.as_chunks::<4>().0 {
            let center =
                (Vec3::from_array(quad[0].position) + Vec3::from_array(quad[2].position)) * 0.5;
            assert!((-4.75..-2.3).contains(&center.y));
        }
    }

    #[test]
    fn a_roof_intercepts_rain_above_the_creek() {
        let sim = simulation("concord_valley");
        let sector = ActiveSector::ConcordValley;
        let p = Vec3::new(-36., 1.8, 0.);
        let roof = receiver(sector, &sim, p, 0.).unwrap();
        assert!(!roof.water && roof.level > 6.);
        let exposed = p + Vec3::Z * 17.;
        let open = receiver(sector, &sim, exposed, 0.75).unwrap();
        assert!(open.water);
        assert_eq!(Some(open.level), water_level(sector, exposed, 0.75));
    }

    #[test]
    fn a_drop_keeps_its_original_strike_as_a_wave_moves_past() {
        let sim = simulation("coastal_star_fort");
        let sector = ActiveSector::CoastalStarFort;
        let mut point = Vec3::new(-84., 0., 24.);
        let t = 1.7;
        point.y = water_level(sector, point, t).unwrap();
        let wind = Vec3::new(5.7, -24., 3.3) * 0.54;
        let cross = Vec3::new(0.93, 0., 0.44) * 0.54;
        for age in [0.012, 0.071, 0.14, 0.19] {
            let now = t + age;
            let p = point + travel(wind, cross, now) - travel(wind, cross, t);
            let surface = receiver(sector, &sim, p, now).unwrap();
            assert!(surface.water);
            let guess = (p.y - surface.level) / wind.y;
            let hit = strike(sector, &sim, p, now, wind, cross, guess);
            if age >= SPLASH_LIFE {
                assert!(hit.is_none());
            } else {
                let hit = hit.unwrap();
                assert!(hit.water && hit.point.distance(point) < 0.002);
                assert!((hit.age - age).abs() < 0.0003);
            }
        }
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
        let paving = receiver(sector, &sim, camera.eye, 2.1).unwrap();
        assert!(!paving.water && (paving.level - 0.04).abs() < 0.001);
    }
}
