//! Render-time sole contacts. Use the same fixed geometry as movement so
//! removing a bridge span also releases a planted boot on the next picture.
use super::{Motion, Stride, ease, leg_pivots};
use glam::{Quat, Vec3, vec3};
use orbital_rebellion_engine::{
    FrameCombatSnapshot, FrameModelKind, HeadlessSimulation, SceneVertex,
};
use std::sync::OnceLock;

#[derive(Clone, Copy)]
struct Sole {
    toe: f32,
    heel: f32,
    radius: f32,
}

const FALLBACK: Sole = Sole {
    toe: -0.57,
    heel: 0.35,
    radius: 0.27,
};
static SOLES: [OnceLock<[Sole; 2]>; 8] = [const { OnceLock::new() }; 8];

/// Measure the armored boot after fitting the Chassis. Ankles on some rigs
/// sit over the heel, while others sit almost midway along the sole.
pub(crate) fn fit_soles(kind: FrameModelKind, vertices: &[SceneVertex]) {
    let Some(slot) = SOLES.get(kind as usize) else {
        return;
    };
    let legs = leg_pivots(Some(kind), kind.base_rig());
    slot.get_or_init(|| {
        std::array::from_fn(|i| {
            let mut min = Vec3::splat(f32::INFINITY);
            let mut max = Vec3::splat(f32::NEG_INFINITY);
            for v in vertices {
                let p = Vec3::from_array(v.position);
                if p.y < 0.12 && usize::from(p.x > 0.) == i {
                    min = min.min(p);
                    max = max.max(p);
                }
            }
            if max.z - min.z < 0.5 {
                return FALLBACK;
            }
            // Inset the checks from beveled and projecting toes.
            Sole {
                toe: (min.z - legs[i][2].z) * 0.84,
                heel: (max.z - legs[i][2].z) * 0.84,
                radius: (max.x - min.x) * 0.37,
            }
        })
    });
}

#[derive(Clone, Copy)]
struct Contact {
    height: f32,
    normal: Vec3,
}

impl Sole {
    fn sample(
        self,
        ankle: Vec3,
        height: f32,
        orientation: Quat,
        floor: &impl Fn(Vec3) -> Option<f32>,
    ) -> Option<Contact> {
        let mid = 0.5 * (self.toe + self.heel);
        let hits = [
            vec3(0., -height, self.toe),
            vec3(0., -height, self.heel),
            vec3(-self.radius, -height, mid),
            vec3(self.radius, -height, mid),
        ]
        .map(|local| {
            let point = ankle + orientation * local;
            floor(point).map(|y| point.with_y(y))
        });
        // Both diagonals cross at the same elevation on a slope. A tread or
        // broken edge gives a discontinuity, so bear on the highest support
        // without pitching the entire foot into an imaginary ramp.
        let up = orientation * Vec3::Y;
        let normal = if let [Some(t), Some(h), Some(l), Some(r)] = hits
            && (t.y + h.y - l.y - r.y).abs() < 0.09
        {
            let n = (h - t).cross(r - l).normalize_or(up);
            if n.y > 0.79 { n } else { up }
        } else {
            up
        };
        // Account for the change in sole height when rotating about the
        // ankle. On a ramp the shell may already be tilted by the simulation.
        let dy = hits
            .into_iter()
            .flatten()
            .map(|hit| ((hit - ankle).dot(normal) + height) / normal.y.max(0.5))
            .reduce(f32::max)?;
        Some(Contact {
            height: ankle.y + dy.clamp(-0.71, 0.79),
            normal,
        })
    }
}

#[derive(Default)]
pub(super) struct Footing {
    contacts: [Option<Contact>; 2],
    pub(super) unsupported: [bool; 2],
    balance: f32,
    unload: [f32; 2],
}

impl Motion {
    /// Place only nearby, powered Frames. All adjustments are confined to
    /// the interpolated render copy. Neither combat rays nor gait ticks move.
    pub fn ground(
        &mut self,
        stride: &mut Stride,
        c: &FrameCombatSnapshot,
        sim: &HeadlessSimulation,
        eye: Vec3,
        dt: f32,
    ) {
        let Some(track) = self.tracks.get_mut(&c.frame_id) else {
            return;
        };
        let lod = 1. - ease((eye.distance(c.position) - 30.) / 16.);
        if !stride.powered || c.downed || c.active_graft.is_some() || lod == 0. {
            track.footing = Footing::default();
            return;
        }
        // Probe the fixed world directly. Avoid eight full weapon traces
        // against the limbs and Infantry of the whole Sector per Frame.
        if track.in_flight {
            // A jump releases both contacts. A missing span, in contrast,
            // must unload just the unsupported side of a grounded Frame.
            track.footing = Footing::default();
            if track.vertical_speed < 0.
                && let Some(y) = sim.ground_below(c.position + Vec3::Y * 0.1, 1.4)
            {
                // Open the legs for touchdown but leave the torso in flight
                // until the simulation reports an actual landing.
                let height = (c.position.y - y).max(0.);
                let reach = lod * ease(-track.vertical_speed / 3.) * ease(1. - height / 1.3);
                for (foot, toe) in stride.feet.iter_mut().zip(&mut stride.toe) {
                    foot.y *= 1. - reach;
                    *toe *= 1. - reach;
                }
            }
            return;
        }
        let floor = |p: Vec3| sim.ground_below(p + Vec3::Y * 0.85, 1.7);
        track.footing.fit(
            stride,
            c,
            track.last_velocity,
            dt.clamp(0., 0.1),
            lod,
            &floor,
        );
        let root = c.tilt_rotation();
        let legs = leg_pivots(Some(c.kind), c.kind.base_rig());
        for (i, [_, _, ankle]) in legs.into_iter().enumerate() {
            if track.footing.unsupported[i] {
                track.plants[i] = None;
            } else if let Some(plant) = track.plants[i] {
                // The gait stores a horizontal world-space lock before the
                // shell is banked. Undo the drift from that bank within the
                // contact plane, keeping both heel and toe on the surface.
                let normal = root * stride.sole_tilt[i] * Vec3::Y;
                let sole = c.position + root * (ankle + stride.feet[i]) - normal * ankle.y;
                let planar = (plant - sole).with_y(0.);
                let slide = planar.with_y(-normal.dot(planar) / normal.y.max(0.5));
                stride.feet[i] += root.inverse() * slide.clamp_length_max(0.25) * stride.footing;
            }
        }
    }
}

impl Footing {
    fn fit(
        &mut self,
        stride: &mut Stride,
        c: &FrameCombatSnapshot,
        velocity: Vec3,
        dt: f32,
        lod: f32,
        floor: &impl Fn(Vec3) -> Option<f32>,
    ) {
        let root = c.tilt_rotation();
        let inv = root.inverse();
        let up = root * Vec3::Y;
        let legs = leg_pivots(Some(c.kind), c.kind.base_rig());
        let soles = SOLES
            .get(c.kind as usize)
            .and_then(OnceLock::get)
            .copied()
            .unwrap_or([FALLBACK; 2]);
        let mut balance = 0.;
        stride.footing = lod * (1. - stride.airborne) * (1. - stride.dash);
        for i in 0..2 {
            let side = if i == 0 { -1. } else { 1. };
            let foot = legs[i][2];
            let lift = ease(stride.feet[i].y / 0.44);
            let ankle = c.position + root * (foot + stride.feet[i].with_y(0.));
            // A moving boot reads the next tread. A planted boot always
            // measures its current contact, even during a fast pivot.
            let lead = lift * 0.084;
            let probe = ankle + (velocity * lead).clamp_length_max(0.57);
            let shoe = root * Quat::from_rotation_y(stride.shoe_yaw[i] + stride.turn * lead);
            let support = soles[i].sample(probe, foot.y, shoe, floor);
            self.unsupported[i] = support.is_none();
            let target = support.unwrap_or(Contact {
                height: ankle.y - 0.15,
                normal: up,
            });
            let contact = self.contacts[i].get_or_insert(target);
            let speed = if target.height > contact.height {
                35.
            } else {
                21.
            };
            contact.height += (target.height - contact.height) * (1. - (-speed * dt).exp());
            contact.normal = contact
                .normal
                .lerp(target.normal, 1. - (-20. * dt).exp())
                .normalize_or(up);
            let dy = (contact.height - ankle.y).clamp(-0.71, 0.79);
            let weight = stride.footing * (1. - 0.6 * lift);
            stride.feet[i] += inv * Vec3::Y * (dy * weight);
            let tilt = Quat::from_rotation_arc(Vec3::Y, inv * contact.normal);
            stride.sole_tilt[i] = Quat::IDENTITY.slerp(tilt, weight);
            self.unload[i] +=
                ((self.unsupported[i] as u8 as f32) - self.unload[i]) * (1. - (-16. * dt).exp());
            stride.toe[i] -= 0.13 * weight * self.unload[i];
            if support.is_none() {
                balance -= side * 0.11;
            } else {
                balance += side * dy * 0.14 * (1. - lift);
            }
        }
        self.balance += (balance.clamp(-0.13, 0.13) - self.balance) * (1. - (-14. * dt).exp());
        stride.balance = self.balance * stride.footing;
    }
}

impl Stride {
    /// Endpoints of the fitted contact patches, using the ankle skin transforms
    /// that the renderer applies to the actual soles. W is the contact radius.
    pub(crate) fn sole_capsules(self, kind: FrameModelKind, model: glam::Mat4) -> [[f32; 4]; 4] {
        let soles = SOLES
            .get(kind as usize)
            .and_then(OnceLock::get)
            .copied()
            .unwrap_or([FALLBACK; 2]);
        let legs = leg_pivots(Some(kind), kind.base_rig());
        let matrices = self.matrices(kind.base_rig());
        std::array::from_fn(|j| {
            let i = j / 2;
            let sole = soles[i];
            let z = if j % 2 == 0 { sole.heel } else { sole.toe };
            let local = legs[i][2].with_y(0.) + Vec3::Z * z;
            let skin = glam::Mat4::from_cols_array_2d(&matrices[i * 3 + 2]);
            (model * skin)
                .transform_point3(local)
                .extend(sole.radius.clamp(0.18, 0.61))
                .to_array()
        })
    }

    /// Lower the pelvis just enough for the downhill leg to remain bent.
    /// Use the same hip origin, rotation and lengths as the two-bone solve.
    pub(super) fn make_room_for_stance(&mut self, kind: FrameModelKind) {
        let mut required = self.drop;
        for (i, [hip, knee, foot]) in leg_pivots(Some(kind), kind.base_rig())
            .into_iter()
            .enumerate()
        {
            let center = vec3(0., hip.y, 0.12);
            let pivot = center + self.sway + self.hips * (hip - center);
            let line = foot + self.feet[i] - pivot;
            let length = hip.distance(knee) + knee.distance(foot) - 0.016;
            let extension = (length * length - line.with_y(0.).length_squared())
                .max(0.)
                .sqrt();
            required = required.max(-line.y - extension);
        }
        self.drop += (required - self.drop).min(0.43) * self.footing;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Mat4;
    use orbital_rebellion_engine::{ColliderSpec, PilotTuning, SceneCollider, SectorScene};

    #[test]
    fn sole_shadows_follow_raised_boot_and_world_transform() {
        let model = Mat4::from_rotation_translation(Quat::from_rotation_y(0.7), vec3(3., 1., -5.));
        for kind in FrameModelKind::ROSTER_ALL {
            let stride = Stride {
                kind: Some(kind),
                feet: [Vec3::Y * 0.56, Vec3::ZERO],
                ..Default::default()
            };
            let soles = stride.sole_capsules(kind, model);
            for (i, p) in soles.into_iter().enumerate() {
                assert!((p[1] - if i < 2 { 1.56 } else { 1. }).abs() < 0.001);
                assert!((0.18..=0.61).contains(&p[3]));
            }
        }
    }

    #[test]
    fn both_soles_follow_a_ramp_after_chest_motion_without_doubling_the_tilt() {
        let n = vec3(-0.17, 1., 0.11).normalize();
        let road = |p: Vec3| Some(-(p.x * n.x + p.z * n.z) / n.y);
        for kind in FrameModelKind::ROSTER_ALL {
            let mut c =
                FrameCombatSnapshot::new(1, kind, Vec3::Y * 0.06, 0.81, &Default::default());
            // Let the interpolated shell be halfway into its bank.
            c.ground_normal = (Vec3::Y + n).normalize();
            let mut stride = Stride {
                powered: true,
                drop: 0.045,
                ..Default::default()
            };
            Footing::default().fit(&mut stride, &c, Vec3::ZERO, 1. / 60., 1., &road);
            stride.brace(&mut c);
            assert!(c.ground_normal.y > 0.995, "{kind:?} chest leans downhill");
            let matrices = stride.matrices(kind.base_rig());
            for (i, [_, knee, ankle]) in leg_pivots(Some(kind), kind.base_rig())
                .into_iter()
                .enumerate()
            {
                let shoe = Mat4::from_cols_array_2d(&matrices[i * 3 + 2]);
                let shin = Mat4::from_cols_array_2d(&matrices[i * 3 + 1]);
                let thigh = Mat4::from_cols_array_2d(&matrices[i * 3]);
                let knee_gap = thigh
                    .transform_point3(knee)
                    .distance(shin.transform_point3(knee));
                assert!(knee_gap < 0.001, "{kind:?} knee separation {knee_gap}");
                let gap = shoe
                    .transform_point3(ankle)
                    .distance(shin.transform_point3(ankle));
                assert!(gap < 0.001, "{kind:?} ankle separation {gap}");
                for z in [-0.55, 0.25] {
                    let local = ankle.with_y(0.) + Vec3::Z * z;
                    let sole = c.position + c.tilt_rotation() * shoe.transform_point3(local);
                    assert!(
                        (sole.y - road(sole).unwrap()).abs() < 0.001,
                        "{kind:?} {sole:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn climbing_a_steep_ramp_loads_the_front_of_the_boot() {
        let kind = FrameModelKind::IronwallSapper;
        let mut c = FrameCombatSnapshot::new(1, kind, Vec3::ZERO, 0., &Default::default());
        c.ground_normal = vec3(0., 1., 0.56).normalize();
        let mut stride = Stride {
            powered: true,
            travel: Vec3::NEG_Z,
            weight: 1.,
            drop: 0.23,
            ..Default::default()
        };
        Footing::default().fit(&mut stride, &c, Vec3::NEG_Z * 4., 1. / 60., 1., &|p| {
            Some(-0.56 * p.z)
        });
        stride.brace(&mut c);
        assert!(
            c.ground_normal.z < -0.10,
            "the chest should lead the hips uphill"
        );
        let matrices = stride.matrices(kind.base_rig());
        for (i, [_, _, ankle]) in leg_pivots(Some(kind), kind.base_rig())
            .into_iter()
            .enumerate()
        {
            let shoe = Mat4::from_cols_array_2d(&matrices[i * 3 + 2]);
            for z in [-0.48, 0.38] {
                let local = ankle.with_y(0.) + Vec3::Z * z;
                let sole = c.position + c.tilt_rotation() * shoe.transform_point3(local);
                assert!((sole.y + 0.56 * sole.z).abs() < 0.001);
            }
        }
    }

    #[test]
    fn a_step_supports_the_toe_without_rolling_the_heel_into_it() {
        let step = |p: Vec3| Some(if p.z < -0.3 { 0.34 } else { 0. });
        let contact = FALLBACK
            .sample(Vec3::Y * 0.65, 0.65, Quat::IDENTITY, &step)
            .unwrap();
        assert_eq!(contact.normal, Vec3::Y);
        assert!((contact.height - 0.99).abs() < 0.001);
    }

    #[test]
    fn easing_up_onto_a_step_is_independent_of_refresh_rate() {
        let height = |hz| {
            let mut footing = Footing::default();
            let c = FrameCombatSnapshot::new(
                1,
                FrameModelKind::Aegis,
                Vec3::ZERO,
                0.,
                &Default::default(),
            );
            let mut rise = 0.;
            for i in 0..=hz / 6 {
                let mut stride = Stride::default();
                let y = if i == 0 { 0. } else { 0.43 };
                footing.fit(&mut stride, &c, Vec3::ZERO, 1. / hz as f32, 1., &|_| {
                    Some(y)
                });
                rise = stride.feet[0].y;
            }
            rise
        };
        let y = height(60);
        assert!((0.42..0.43).contains(&y));
        for rate in [30, 144] {
            assert!((height(rate) - y).abs() < 1e-5);
        }
    }

    #[test]
    fn vertical_hop_reaches_for_the_street_then_loads_both_boots() {
        use orbital_rebellion_engine::{FIXED_DT, PilotInput};
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let mut scene =
            SectorScene::load_glb(assets.join("scenes/colonial_courtyard.glb")).unwrap();
        let shot = crate::showcase::Shot::Pivot;
        shot.dress_set(&mut scene);
        let mut sim = HeadlessSimulation::new(
            &scene,
            PilotTuning::load_ron(assets.join("tuning/pilot.ron")).unwrap(),
        );
        shot.prepare_scene(&mut sim, &scene);
        let mut motion = Motion::default();
        let mut descending = false;
        let mut landed = false;
        for tick in 0..120 {
            sim.step(
                PilotInput {
                    jump: tick == 2,
                    ..Default::default()
                },
                FIXED_DT,
            );
            let frame = sim.active_frame().unwrap();
            let mut combat = sim
                .frame_combat_snapshots()
                .into_iter()
                .find(|c| c.frame_id == frame.id)
                .unwrap();
            let mut stride = motion.step(&[frame], FIXED_DT)[&frame.id];
            let tuck = stride.feet[1].y;
            motion.ground(&mut stride, &combat, &sim, combat.position, FIXED_DT);
            if !frame.grounded && frame.velocity.y < -4. && frame.position.y < 0.45 {
                assert!(stride.feet[1].y < tuck * 0.4);
                assert_eq!(stride.footing, 0.);
                descending = true;
            } else if descending && frame.grounded {
                stride.brace(&mut combat);
                let model =
                    Mat4::from_rotation_translation(combat.tilt_rotation(), combat.position);
                assert!(stride.impact > 0.);
                for [_, y, _, _] in stride.sole_capsules(frame.kind, model) {
                    assert!((y - frame.position.y).abs() < 0.025, "sole height {y}");
                }
                landed = true;
                break;
            }
        }
        assert!(landed);
    }

    #[test]
    fn removing_a_span_releases_just_the_unsupported_foot() {
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let mut scene =
            SectorScene::load_glb(assets.join("scenes/colonial_courtyard.glb")).unwrap();
        scene.frame_spawns.clear();
        scene.target_dummies.clear();
        scene.colliders = [-1., 1.]
            .map(|s| SceneCollider {
                name: format!("Plank{s}"),
                spec: ColliderSpec::Cuboid {
                    center: vec3(s, -0.1, 0.),
                    half_extents: vec3(1., 0.1, 2.),
                    rotation: Quat::IDENTITY,
                },
            })
            .into();
        let mut sim = HeadlessSimulation::new(
            &scene,
            PilotTuning::load_ron(assets.join("tuning/pilot.ron")).unwrap(),
        );
        let c = FrameCombatSnapshot::new(
            1,
            FrameModelKind::IronwallSapper,
            Vec3::ZERO,
            0.,
            &Default::default(),
        );
        let mut motion = Motion::default();
        let anchors = [Some(Vec3::NEG_X), Some(Vec3::X)];
        motion.tracks.entry(1).or_default().plants = anchors;
        let place = |motion: &mut Motion, sim: &HeadlessSimulation| {
            let mut stride = Stride {
                powered: true,
                ..Default::default()
            };
            motion.ground(&mut stride, &c, sim, Vec3::ZERO, 1. / 60.);
            stride
        };
        place(&mut motion, &sim);
        assert_eq!(motion.tracks[&1].plants, anchors);
        scene.colliders.pop();
        sim.reload_scene(&scene);
        let released = place(&mut motion, &sim);
        assert_eq!(motion.tracks[&1].plants, [anchors[0], None]);
        assert!(released.balance < 0. && released.toe[1] < 0.);
    }
}
