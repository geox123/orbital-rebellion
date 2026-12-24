//! Short, fixed-tick transients triggered by actual melee contact.
use crate::{CameraView, DynamicMeshes, FIXED_DT, HeadlessSimulation, KnoxRadioAudio};
use glam::{Vec3, vec3};
use orbital_rebellion_engine::{MeleeHit, SceneVertex};

#[derive(Default)]
pub struct Feedback {
    bursts: Vec<(MeleeHit, f32, bool)>,
    previous_phase: f32,
}

impl Feedback {
    pub fn tick(
        &mut self,
        sim: &mut HeadlessSimulation,
        sound: &mut KnoxRadioAudio,
        marker: &mut f32,
    ) {
        self.bursts.retain_mut(|(_, age, _)| {
            *age += FIXED_DT;
            *age < 0.55
        });
        sound.belt_tool(sim.belt_tool_pose(), sim.active_frame().map(|f| f.kind));
        let phase = sim.melee_pose().map_or(0., |p| p.phase);
        if self.previous_phase <= 0.3 && phase > 0.3 {
            sound.swing();
        }
        self.previous_phase = phase;
        for hit in sim.drain_melee_hits() {
            // Sparks belong to the world. Only the Pilot's strike activates
            // the local hit marker, contact sound and camera impulse.
            let local = sim.active_frame().is_some_and(|f| f.id == hit.frame_id);
            if local {
                sound.strike(hit.power, hit.blocked);
                *marker = 0.13;
            }
            self.bursts.push((hit, 0., local));
        }
    }

    pub fn shake(&self, mut camera: CameraView) -> CameraView {
        if let Some((hit, t, _)) = self.bursts.iter().rev().find(|(_, _, local)| *local) {
            let weight = if hit.breached { 0.42 } else { 1. };
            let amp = 0.021 * hit.power * weight * (-15. * t).exp();
            camera.pitch += amp * (70. * t + 0.9).sin();
            camera.roll += amp * (44. * t).sin() * 0.7;
        }
        camera
    }

    pub fn draw(&self, out: &mut DynamicMeshes, camera: CameraView, density: u32) {
        for &(hit, t, _) in &self.bursts {
            let center = hit.position - hit.direction * 0.19;
            let tint = if hit.blocked {
                vec3(0.35, 0.74, 1.)
            } else {
                vec3(1., 0.54, 0.17)
            };
            if t < 0.16 {
                out.lights[0].include(
                    camera.eye,
                    center,
                    4.1 * hit.power,
                    tint * (12. * hit.power * (-26. * t).exp()),
                );
            }
            let count = if hit.breached { 12 } else { 29 } * density.min(2);
            for i in 0..count {
                let j = i as f32;
                let a = j * 2.39996;
                let lifetime = 0.17 + 0.34 * (0.41 * j).sin().abs();
                let fade = (1. - t / lifetime).max(0.);
                if fade <= 0. {
                    continue;
                }
                let tangent = hit.direction.cross(Vec3::Y).normalize_or(Vec3::X);
                let velocity = (tangent * a.sin() + Vec3::Y * a.cos()
                    - hit.direction * (0.12 + 0.51 * (j * 13.).cos().abs()))
                    * (4.2 + 8.6 * (j * 1.27).sin().abs())
                    * hit.power;
                let p = center + velocity * t - Vec3::Y * (9. * t * t);
                if p.y < 0.03 {
                    continue;
                }
                let tip = velocity - Vec3::Y * 18. * t;
                let normal = (camera.eye - p).normalize_or(Vec3::Y);
                let side = tip.cross(normal).normalize_or(Vec3::X) * 0.022 * fade.sqrt();
                let tail = p - tip * (0.041 * fade);
                let b = out.tracer_verts.len() as u32;
                for (v, k) in [
                    (tail, 0.11),
                    (p + side, 2.9),
                    (p + tip * 0.005, 4.),
                    (p - side, 2.9),
                ] {
                    out.tracer_verts.push(SceneVertex {
                        position: v.to_array(),
                        normal: normal.to_array(),
                        outline_normal: normal.to_array(),
                        color: (tint * (k * fade)).extend(1.).to_array(),
                        uv: [0.; 2],
                        material_id: 0,
                    });
                }
                out.tracer_indices
                    .extend_from_slice(&[b, b + 1, b + 2, b, b + 2, b + 3]);
            }
        }
    }
}
