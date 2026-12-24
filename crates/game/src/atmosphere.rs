//! Cosmetic effects in world space. Motion is sampled from time so a camera cut,
//! a change in quality, or a missed render doesn't restart an emitter.

use glam::Vec3;
use orbital_rebellion_engine::{HeadlessSimulation, SceneVertex};

use crate::{ActiveSector, combat_visuals::DynamicMeshes, renderer::CameraView};

mod rain;
pub(crate) use rain::water_level;

const GLOW: u32 = 20;
const SOLID: u32 = 21;
const SMOKE: u32 = 40;
const SPRAY: u32 = 41;
const FLAME: u32 = 42;
const BEACON: u32 = 47;
const RAIN: u32 = 48;
const GUST: f32 = 1.63;
const CROSSWIND: Vec3 = Vec3::new(0.93, 0., 0.44);

/// Emitted by the same sources as the fire and lighthouse particles. Keep
/// these out of the short-lived combat light slots so a shot cannot evict them.
#[derive(Clone, Copy, Default, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
pub(crate) struct WeatherLights {
    fires: [[f32; 4]; 10],
    beacon: [f32; 4],
    beam: [f32; 4],
}

fn wind(sector: ActiveSector) -> Vec3 {
    match sector {
        ActiveSector::CoastalStarFort => Vec3::new(5.7, 0., 3.3),
        ActiveSector::BarnHangar => Vec3::ZERO,
        _ => Vec3::new(2.9, 0., 1.4),
    }
}

/// The two axes are half-extents. Colors are straight-alpha linear RGB.
pub(crate) fn quad(
    out: &mut DynamicMeshes,
    center: Vec3,
    right: Vec3,
    up: Vec3,
    color: [f32; 4],
    material_id: u32,
) {
    let base = out.particle_verts.len() as u32;
    for (offset, uv) in [
        (-right - up, [0., 1.]),
        (right - up, [1., 1.]),
        (right + up, [1., 0.]),
        (-right + up, [0., 0.]),
    ] {
        out.particle_verts.push(SceneVertex {
            position: (center + offset).to_array(),
            normal: Vec3::Y.to_array(),
            outline_normal: Vec3::Y.to_array(),
            color,
            uv,
            material_id,
        });
    }
    out.particle_indices
        .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
}

struct Air<'a> {
    out: &'a mut DynamicMeshes,
    eye: Vec3,
    forward: Vec3,
    right: Vec3,
    up: Vec3,
    time: f32,
    wind: Vec3,
    high: bool,
}

// A stable offset per particle. Avoid changing the simulation's random stream.
fn variation(i: u32) -> f32 {
    let x = i.wrapping_mul(0x9e37_79b9);
    let x = (x ^ (x >> 16)).wrapping_mul(0x85eb_ca6b);
    (x >> 8) as f32 / 16_777_216.
}

fn fade(age: f32) -> f32 {
    (age * 8.).min((1. - age) * 4.).clamp(0., 1.)
}

impl Air<'_> {
    // Integrate the rain gust from emission to the current time. Keeping
    // the interval short also avoids subtracting large world positions.
    fn drift(&self, seconds: f32) -> Vec3 {
        if self.wind == Vec3::ZERO {
            return Vec3::ZERO;
        }
        let before = ((self.time - seconds) * GUST).cos();
        let now = (self.time * GUST).cos();
        self.wind * seconds + CROSSWIND * ((before - now) / GUST)
    }

    fn visible(&self, center: Vec3, margin: f32) -> bool {
        let offset = center - self.eye;
        let depth = offset.dot(self.forward) + margin;
        depth > 0.2
            && offset.dot(self.up).abs() < depth
            && offset.dot(self.right).abs() < depth * 2.6
    }

    fn glow(&mut self, center: Vec3, w: f32, h: f32, rgba: [f32; 4]) {
        if rgba[3] > 0.002 && self.visible(center, h.max(w)) {
            quad(self.out, center, self.right * w, self.up * h, rgba, GLOW);
        }
    }

    fn plume(&mut self, center: Vec3, w: f32, h: f32, rgba: [f32; 4], material: u32) {
        if rgba[3] > 0.002 && self.visible(center, h.max(w)) {
            let id = if self.high { material } else { GLOW };
            quad(self.out, center, self.right * w, self.up * h, rgba, id);
        }
    }

    fn streak(&mut self, center: Vec3, axis: Vec3, width: f32, rgba: [f32; 4]) {
        if rgba[3] > 0.002 && self.visible(center, axis.length()) {
            let side = self.forward.cross(axis).normalize_or(self.right);
            quad(self.out, center, side * width, axis, rgba, GLOW);
        }
    }

    fn smoke(&mut self, start: Vec3, size: f32, burning: bool) {
        let phase = start.x * 0.173 + start.z * 0.62;
        let count = if self.high { 34 } else { 18 };
        let life = 7.6 + size * 0.82;
        for i in 0..count {
            // The hot column rises first. As it cools, it spreads out and
            // travels farther downwind. Every third puff rolls off the rim.
            let age = (self.time / life + phase + (i as f32 + 0.64 * variation(i)) / count as f32)
                .rem_euclid(1.);
            let seconds = life * age;
            let rim = i % 3 == 1;
            let roll = 2.35 * (self.time - seconds) + phase + age * 7.1;
            let (s, c) = (roll + variation(125 + i) * 1.6).sin_cos();
            let width = size * (0.78 + 4.15 * age) * (0.88 + 0.21 * variation(311 + i));
            let radius = if rim { 0.68 * width } else { width };
            let curl = Vec3::new(-0.46 * s, 0.51 * c, s) * width * if rim { 0.69 } else { 0.25 };
            let puff = start
                + Vec3::Y * (size * age * (20. - 5. * age))
                + self.drift(seconds) * (0.09 + 0.48 * age)
                + curl;
            // Fade out before a single near-eye billboard fills the screen.
            let coverage = ((puff - self.eye).dot(self.forward) / radius - 0.4).clamp(0., 1.);
            let alpha = coverage * fade(age) * (1. - age) * if self.high { 0.41 } else { 0.59 };
            let (rgb, opacity) = if burning {
                let heat = (1. - seconds * 0.54).max(0.).powi(2);
                let soot = Vec3::new(0.067, 0.059, 0.064).lerp(Vec3::new(0.32, 0.36, 0.41), age);
                (soot + Vec3::new(0.71, 0.18, 0.021) * heat, alpha)
            } else {
                let steam = Vec3::new(0.35, 0.31, 0.27).lerp(Vec3::new(0.69, 0.72, 0.75), age);
                (steam, alpha * 0.76)
            };
            self.plume(
                puff,
                radius,
                radius * 1.05,
                rgb.extend(opacity).to_array(),
                SMOKE,
            );
        }
    }

    fn fire(&mut self, source: Vec3, r: f32) {
        let clock = self.time + source.x * 0.57 + source.z;
        let flicker = 1. + 0.11 * (clock * 16.).sin() + 0.08 * (clock * 27.).cos();
        if let Some(light) = self
            .out
            .weather_lights
            .fires
            .iter_mut()
            .find(|p| p[3] == 0.)
        {
            *light = (source + Vec3::Y * (0.76 * r))
                .extend(r * flicker)
                .to_array();
        }
        self.glow(source, 2.5 * r, 1.9 * r, [1., 0.22, 0.017, 0.7 * flicker]);
        for i in 0..if self.high { 18 } else { 10 } {
            let offset = variation(i + 274) - 0.5;
            let rate = 0.72 + variation(i) * 0.49;
            let age = (clock * rate + variation(i + 34)).rem_euclid(1.);
            let x = offset * (1.55 - age) + 0.13 * (age * 9. + clock).sin();
            let h = age * (1.9 + variation(i + 173) * 1.16);
            let p = source
                + Vec3::new(x, h, variation(i + 44) - 0.5) * r
                + self.drift(age / rate) * (age * 0.22);
            self.plume(
                p,
                r * (0.68 - 0.38 * age),
                r * 0.94,
                [1.5, 0.77 - 0.6 * age, 0.072, fade(age)],
                FLAME,
            );
        }
        self.sparks(source, r);
    }

    fn sparks(&mut self, source: Vec3, r: f32) {
        let phase = source.x * 0.17 + source.y;
        for i in 0..if self.high { 21 } else { 12 } {
            let life = 1.7 + variation(i + 84);
            let age = (self.time / life + variation(i + 17) + phase).rem_euclid(1.);
            let spin = age * 5. + variation(i) * std::f32::consts::TAU;
            let drift = self.drift(age * life) * (0.34 * age);
            let p = source
                + drift
                + Vec3::new(
                    (0.21 + 0.64 * age) * spin.sin(),
                    age * (3.2 + variation(i + 12) * 3.6),
                    spin.cos() * (0.45 + age),
                ) * r;
            let width = (0.008 + 0.026 * variation(i + 51)) * r.sqrt();
            self.streak(
                p,
                (Vec3::Y + drift * 0.31) * width * 3.7,
                width,
                [1., 0.45, 0.065, fade(age)],
            );
        }
    }

    fn leaves(&mut self, valley: bool) {
        let width = 42.;
        for i in 0..if self.high { 84 } else { 52 } {
            let life = 5.8 + variation(i + 82) * 5.;
            let age = (self.time / life + variation(i)).fract();
            let spin = self.time * (1.6 + variation(i + 91)) + i as f32;
            let drift = self.drift(life * age) * (0.26 + 0.15 * variation(i + 100));
            let flutter = (spin * 1.7).sin();
            let mut x = width * (variation(i + 34) - 0.5) + drift.x - 4. + (spin * 0.41).sin();
            let mut z = width * (variation(i + 418) - 0.5) + drift.z + (spin * 0.64).cos();
            if valley {
                // Repeat in world space. Wrap only at the invisible edges of the volume.
                x += ((self.eye.x - x) / width).round() * width;
                z += ((self.eye.z - z) / width).round() * width;
            }
            let height = (1. - age) * (6. + 6. * variation(i + 46)) + 0.22 * (1. + flutter);
            let p = Vec3::new(x, height, z);
            if !self.visible(p, 0.26) {
                continue;
            }
            let distance = self.eye.distance(p);
            let alpha = ((21. - distance) * 0.2).clamp(0., 1.)
                * fade(age)
                * ((distance - 1.) * 0.65).clamp(0., 1.);
            if alpha < 0.03 {
                continue;
            }
            // Spin around a tilted vein in world space. The same leaf is
            // edge-on at different times to a Pilot and its reflection.
            let (s, c) = (spin * 0.67).sin_cos();
            let (pitch, level) = (flutter * 0.65).sin_cos();
            let (roll, flat) = (spin + 0.61 * flutter).sin_cos();
            let horizontal = Vec3::new(c, 0., s);
            let span = 0.024 + variation(i + 2) * 0.033;
            let vein = (horizontal * level + Vec3::Y * pitch) * span;
            let across = (Vec3::new(-s, 0., c) * flat
                + (Vec3::Y * level - horizontal * pitch) * roll)
                * (0.62 * span);
            let tint = match i % 3 {
                0 => Vec3::new(0.26, 0.095, 0.028),
                1 => Vec3::new(0.13, 0.049, 0.02),
                _ => Vec3::new(0.47, 0.25, 0.078),
            };
            let rgb = tint * (0.72 + 0.53 * (flat * level).abs());
            quad(
                self.out,
                p,
                vein + across,
                vein - across,
                rgb.extend(alpha).to_array(),
                SOLID,
            );
        }
    }

    fn rain(&mut self, sector: ActiveSector, rainfall: Option<&HeadlessSimulation>) {
        let storm = sector == ActiveSector::CoastalStarFort;
        let wind = self.wind.with_y(if storm { -24. } else { -19. });
        // Integrate the gust analytically so the direction of each streak
        // follows its actual trajectory, even after a camera cut.
        if let Some(sim) = rainfall {
            self.downpour(sector, sim, wind, CROSSWIND);
        } else {
            let velocity = wind + CROSSWIND * (GUST * self.time).sin();
            let travel = rain::travel(wind, CROSSWIND, self.time);
            let span = Vec3::new(31., 27., 31.);
            let count = if self.high { 1400 } else { 700 };
            for i in 0..count {
                let origin =
                    Vec3::new(variation(i), variation(i + 1800), variation(i + 3600)) * span;
                let drift = origin + travel * (0.95 + 0.13 * variation(i + 5400));
                let p = drift + ((self.eye - drift) / span).round() * span;
                if !self.visible(p, 0.45)
                    || sheltered(sector, p)
                    || (p.y < 0. && water_level(sector, p, self.time).is_some_and(|y| p.y < y))
                {
                    continue;
                }
                let distance = self.eye.distance(p);
                let alpha = ((13. - distance) * 0.28).clamp(0., 1.) * (distance - 1.).clamp(0., 1.);
                let opacity = alpha * if storm { 0.34 } else { 0.22 };
                if opacity > 0.002 {
                    let axis = velocity * (0.006 + 0.006 * variation(i + 8200));
                    let side = self.forward.cross(axis).normalize_or(self.right);
                    quad(
                        self.out,
                        p,
                        side * (0.0035 + distance * 0.00089),
                        axis,
                        [0.66, 0.74, 0.82, opacity],
                        RAIN,
                    );
                }
            }
        }
        self.wind_mist(sector, rainfall);
    }

    // The lens centre follows the lantern gallery in build_coastal_star_fort_glb.
    // Keep a depth-tested slice for the mirror and simpler lighting paths.
    fn beacon(&mut self) {
        let lamp = Vec3::new(-61., 27.66, -97.);
        let (s, c) = (self.time * 0.54 - 0.18).sin_cos();
        if self.high {
            self.out.weather_lights.beacon = lamp.extend(76.).to_array();
            self.out.weather_lights.beam = Vec3::new(c, -0.14, s).normalize().extend(0.).to_array();
        }
        if !self.visible(lamp, 68.) {
            return;
        }
        let view = (self.eye - lamp).normalize_or(Vec3::Z);
        let mut flash = 0.0_f32;
        for sign in [-1., 1.] {
            let dir = Vec3::new(c * sign, -0.14, s * sign).normalize();
            let facing = view.dot(dir).max(0.);
            flash = flash.max(facing.powi(34));
            if self.high {
                let axis = dir * 38.;
                let side = view.cross(dir).normalize_or(self.up);
                quad(
                    self.out,
                    lamp + axis,
                    axis,
                    side * 6.7,
                    [1.17, 0.93, 0.59, 0.16 + 0.19 * facing.powi(5)],
                    BEACON,
                );
            }
        }
        let r = 4.8 + 5.4 * flash;
        self.glow(
            lamp + 3.2 * view,
            r,
            r,
            [1.69, 1.16, 0.54, 0.31 + 0.64 * flash],
        );
    }

    fn breaking_surf(&mut self) {
        // Spray rises from the exposed corners of the Atlantic bastions,
        // then the crosswind shears the crest into a low bank of spindrift.
        for i in 0..if self.high { 184 } else { 76 } {
            let tangent = (variation(i + 37) - 0.5) * 96.;
            let age = (self.time * (0.26 + variation(i + 918) * 0.13) + variation(i)).fract();
            let swell = (0.62 * self.time + tangent * 0.103).sin();
            let height = (3.7 + 2.1 * swell + variation(i + 38) * 2.5) * (age * (1. - age) * 4.);
            let a = std::f32::consts::FRAC_PI_2 * (i % 4) as f32;
            let (s, c) = a.sin_cos();
            let reach = (65.1 - tangent.abs()).max(48.) + 0.83 + age * 2.4;
            let p = Vec3::new(
                c * reach - s * tangent,
                -4.9 + height,
                s * reach + c * tangent,
            );
            let opacity = fade(age) * (0.72 - 0.42 * age);
            self.plume(
                p + Vec3::new(2.6, 0., 1.1) * age,
                1.7 + age * 2.8,
                1.4 + age * 2.1,
                [0.73, 0.82, 0.91, opacity],
                SPRAY,
            );
        }
    }

    fn hangar(&mut self) {
        for sign in [-1., 1.] {
            // Light slips through the open ridge and high fanlights.
            for z in [-7.5, -1.5, 4.5] {
                let top = Vec3::new(sign * 0.78, 12.4, z);
                let ray = Vec3::new(-3.92, -11.9, 2.8);
                self.streak(top + ray * 0.5, ray * 0.5, 1.4, [1., 0.76, 0.46, 0.104]);
            }
            for z in [-10.5, -5., 1.5] {
                let lamp = Vec3::new(sign * 3.4, 8.52, z);
                self.glow(lamp, 1.64, 1.34, [1., 0.48, 0.097, 0.5]);
                self.glow(lamp - Vec3::Y * 1.44, 1.02, 2.24, [1., 0.56, 0.13, 0.122]);
            }
            let lantern = Vec3::new(sign * 5.5, 2.22, -5.5);
            self.glow(
                lantern + Vec3::Z * 0.25,
                1.47,
                1.52,
                [1., 0.36, 0.045, 0.53],
            );
            self.sparks(lantern + Vec3::Y * 0.19, 0.47);
        }
        for i in 0..if self.high { 407 } else { 227 } {
            let age = (self.time / 20. + variation(i + 440)).fract();
            let p = Vec3::new(
                variation(i) * 15. - 7.5 + (self.time * 0.61 + i as f32).cos() * 0.26,
                age * 11.8,
                variation(i + 830) * 21. - 10.5 + 0.4 * (age * 8.).sin(),
            );
            let size = 0.009 + variation(i + 1270) * 0.027;
            let pulse = (self.time * 1.83 + i as f32).sin() * 0.26 + 0.57;
            let alpha = fade(age) * pulse * ((self.eye.distance(p) - 1.) * 0.5).clamp(0., 1.);
            self.glow(p, size, size, [1., 0.79, 0.43, alpha]);
        }
    }

    fn streaks_over_valley(&mut self) {
        // Distant, staggered Orbital Crown re-entry trails above the east ridge.
        let direction = Vec3::new(-92., -51., 36.);
        for i in 0..3 {
            let age = (self.time / 13. + i as f32 * 0.042).fract();
            if age > 0.5 {
                continue;
            }
            let start = Vec3::new(181., 93. + 5. * i as f32, -65. - 19. * i as f32);
            let tip = start + direction * (age * 2.);
            let alpha = fade(age * 2.);
            self.glow(tip, 1.86, 1.86, [1., 0.64, 0.24, alpha]);
            self.streak(
                tip - direction * 0.11,
                direction * 0.13,
                0.53,
                [1., 0.87, 0.58, alpha],
            );
            self.streak(
                tip - direction * 0.17,
                direction * 0.18,
                1.1,
                [1., 0.67, 0.38, alpha * 0.33],
            );
        }
    }
}

/// Project the roofs of the covered bridge and timber balconies onto the rain volume.
fn sheltered(sector: ActiveSector, p: Vec3) -> bool {
    match sector {
        ActiveSector::Courtyard => {
            p.y < 3.5 && (13.0..19.6).contains(&p.x) && (-12.0..-2.0).contains(&p.z)
        }
        ActiveSector::ConcordValley => {
            (p.y < 6.5 && (p.x + 36.).abs() < 10.3 && p.z.abs() < 5.7)
                || (p.y < 3.72 && p.x.abs() < 8. && (p.z + 8.2).abs() < 2.1)
        }
        _ => false,
    }
}

pub fn append_atmosphere(
    meshes: &mut DynamicMeshes,
    sector: ActiveSector,
    camera: CameraView,
    time: f32,
    quality: u32,
    rainfall: Option<&HeadlessSimulation>,
) {
    if quality == 0 {
        return;
    }
    let (sy, cy) = camera.yaw.sin_cos();
    let (sp, cp) = camera.pitch.sin_cos();
    let forward = Vec3::new(-sy * cp, sp, -cy * cp);
    let right = Vec3::new(cy, 0., -sy);
    let mut air = Air {
        out: meshes,
        eye: camera.eye,
        forward,
        right,
        up: right.cross(forward),
        time,
        wind: wind(sector),
        high: quality > 1,
    };
    if sector != ActiveSector::BarnHangar {
        air.rain(sector, rainfall);
    }
    match sector {
        ActiveSector::BarnHangar => air.hangar(),
        ActiveSector::Courtyard => {
            air.leaves(false);
            air.smoke(Vec3::new(-18.4, 8.7, -14.4), 0.74, true);
            for sign in [-1., 1.] {
                air.glow(
                    Vec3::new(sign * 10.59, 3.24, -2.21),
                    1.1,
                    1.14,
                    [1., 0.46, 0.1, 0.42],
                );
                air.smoke(Vec3::new(sign * 18.31, 13.86, -24.), 0.93, false);
                air.smoke(Vec3::new(sign * 17.81, 13.86, 24.), 0.79, false);
                air.glow(
                    Vec3::new(sign * 3.8, 2.86, -18.28),
                    0.81,
                    0.97,
                    [1., 0.46, 0.1, 0.6],
                );
            }
        }
        ActiveSector::ConcordValley => {
            air.leaves(true);
            for side in [-1., 1.] {
                for x in [-46.9, -25.1] {
                    let lamp = Vec3::new(x, 3.23, side * 6.07);
                    air.glow(lamp - forward * 0.31, 1.27, 1.34, [1., 0.46, 0.1, 0.48]);
                }
            }
            air.smoke(Vec3::new(13.5, 13.2, -9.5), 1.63, false);
            air.smoke(Vec3::new(49., 5.6, 0.), 1.82, true);
            air.fire(Vec3::new(49., 5.49, 0.), 1.49);
            air.streaks_over_valley();
        }
        ActiveSector::CoastalStarFort => {
            air.breaking_surf();
            air.beacon();
            for sign in [-1., 1.] {
                let embers = Vec3::new(sign * 7.31, 0.78, -19.4);
                air.fire(embers, 0.89);
                air.smoke(embers, 0.86, true);
                for (x, z) in [(24., 24.), (26., -22.)] {
                    let top = Vec3::new(sign * x, 11.52, z);
                    air.smoke(top, 1.95, true);
                    air.fire(top, 2.05);
                }
                for z in [14., -12.] {
                    air.fire(Vec3::new(sign * 14., 1.92, z), 0.84);
                }
            }
        }
    }

    // Reorder only the existing index buffer. Include previously emitted combat effects.
    let depth = |indices: &[u32; 6]| {
        let a = Vec3::from_array(meshes.particle_verts[indices[0] as usize].position);
        let b = Vec3::from_array(meshes.particle_verts[indices[2] as usize].position);
        forward.dot(a + b)
    };
    meshes
        .particle_indices
        .as_chunks_mut::<6>()
        .0
        .sort_unstable_by(|a, b| depth(b).total_cmp(&depth(a)));
}

#[cfg(test)]
mod tests {
    use super::*;

    const CAMERA: CameraView = CameraView {
        eye: Vec3::new(0., 1.65, 12.),
        yaw: 0.,
        pitch: 0.,
        roll: 0.,
    };

    #[test]
    fn smoke_follows_the_rain_gust_and_cools_as_it_spreads() {
        let plume = |sector| {
            let mut meshes = DynamicMeshes::default();
            let mut air = Air {
                out: &mut meshes,
                eye: Vec3::new(0., 7., 48.),
                forward: Vec3::NEG_Z,
                right: Vec3::X,
                up: Vec3::Y,
                time: 12.5,
                wind: wind(sector),
                high: true,
            };
            let travel = |t| rain::travel(air.wind, CROSSWIND, t);
            for age in [0., 1. / 240., 1. / 30., 4.25, 8.] {
                let expected = travel(air.time) - travel(air.time - age);
                assert!(air.drift(age).abs_diff_eq(expected, 0.00002));
            }
            air.smoke(Vec3::ZERO, 1., true);
            let puffs = meshes.particle_verts.as_chunks::<4>().0;
            assert!((25..=34).contains(&puffs.len()));
            let mut hot = false;
            let mut cool = false;
            let mut downwind = 0.;
            for quad in puffs {
                let center =
                    (Vec3::from_array(quad[0].position) + Vec3::from_array(quad[2].position)) * 0.5;
                let [r, _, b, _] = quad[0].color;
                hot |= center.y < 3. && r > b * 2.;
                cool |= center.y > 10. && b > r;
                downwind += center.x;
            }
            assert!(hot && cool);
            downwind / puffs.len() as f32
        };
        assert!(plume(ActiveSector::CoastalStarFort) > 1.5 * plume(ActiveSector::Courtyard));
    }

    #[test]
    fn turning_the_camera_does_not_rotate_falling_leaves() {
        let leaves = |yaw| {
            let mut meshes = DynamicMeshes::default();
            append_atmosphere(
                &mut meshes,
                ActiveSector::Courtyard,
                CameraView { yaw, ..CAMERA },
                1.,
                2,
                None,
            );
            meshes
                .particle_verts
                .into_iter()
                .filter(|v| v.material_id == SOLID)
                .map(|v| v.position)
                .collect::<Vec<_>>()
        };
        let before = leaves(0.);
        let after = leaves(0.15);
        assert!(before.len() <= 84 * 4);
        assert!(
            before
                .as_chunks::<4>()
                .0
                .iter()
                .any(|leaf| after.as_chunks::<4>().0.contains(leaf))
        );
    }

    #[test]
    fn particles_sort_with_existing_effects_and_obey_quality() {
        let mut meshes = DynamicMeshes::default();
        for z in [10., -100.] {
            quad(&mut meshes, Vec3::Z * z, Vec3::X, Vec3::Y, [1.; 4], GLOW);
        }
        append_atmosphere(&mut meshes, ActiveSector::Courtyard, CAMERA, 1., 0, None);
        assert_eq!(meshes.particle_verts.len(), 8);
        append_atmosphere(&mut meshes, ActiveSector::Courtyard, CAMERA, 1., 2, None);
        assert_eq!(meshes.particle_indices[0], 4);
        assert!(meshes.particle_indices.contains(&0));
        assert!(meshes.particle_verts.iter().any(|v| v.material_id == SOLID));
    }

    #[test]
    fn fires_and_beacon_follow_their_emitters_and_clear_between_sectors() {
        let mut meshes = DynamicMeshes::default();
        let mut lights = |sector, t, quality| {
            meshes.clear();
            append_atmosphere(&mut meshes, sector, CAMERA, t, quality, None);
            meshes.weather_lights
        };
        let fort = ActiveSector::CoastalStarFort;
        let a = lights(fort, 0., 2);
        let b = lights(fort, 1., 2);
        assert!(a.fires.iter().all(|p| p[3] > 0.));
        assert_ne!(a.fires[0][3], b.fires[0][3]);
        assert_eq!(a.beacon, b.beacon);
        let axis = |p: WeatherLights| glam::Vec4::from_array(p.beam).truncate();
        assert!((axis(a).length() - 1.).abs() < 1e-5);
        assert!(axis(a).dot(axis(b)) < 0.9);
        let valley = lights(ActiveSector::ConcordValley, 1., 2);
        assert_eq!(valley.beacon[3], 0.);
        assert_eq!(valley.fires.iter().filter(|p| p[3] > 0.).count(), 1);
        let off = lights(fort, 2., 0);
        assert_eq!(off.fires, [[0.; 4]; 10]);
        assert_eq!(off.beacon, [0.; 4]);
    }

    #[test]
    fn high_weather_adds_breakers_without_changing_low_particle_materials() {
        for quality in [1, 2] {
            let mut meshes = DynamicMeshes::default();
            append_atmosphere(
                &mut meshes,
                ActiveSector::CoastalStarFort,
                CAMERA,
                1.25,
                quality,
                None,
            );
            let has = |id| meshes.particle_verts.iter().any(|v| v.material_id == id);
            assert!(has(RAIN));
            assert_eq!(has(BEACON), quality == 2);
            assert_eq!(has(SPRAY) && has(SMOKE) && has(FLAME), quality == 2);
            assert!(has(GLOW));
        }
    }

    #[test]
    fn all_sectors_emit_finite_repeatable_quads() {
        for sector in [
            ActiveSector::Courtyard,
            ActiveSector::ConcordValley,
            ActiveSector::BarnHangar,
            ActiveSector::CoastalStarFort,
        ] {
            let render = |time| {
                let mut meshes = DynamicMeshes::default();
                append_atmosphere(&mut meshes, sector, CAMERA, time, 1, None);
                meshes.particle_verts
            };
            let vertices = render(2.);
            assert!(!vertices.is_empty() && vertices.len().is_multiple_of(4));
            assert!(vertices.iter().all(|v| {
                Vec3::from_array(v.position).is_finite() && (0.0..=1.0).contains(&v.color[3])
            }));
            assert!(vertices == render(2.));
            assert!(vertices != render(2.5));
        }
    }
}
