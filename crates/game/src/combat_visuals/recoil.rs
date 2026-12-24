//! Presentation only. The stock loads first, then the fore-end rises and
//! settles. Sample each impulse at its actual age, including between ticks.
use glam::Vec2;
use orbital_rebellion_engine::{
    FIXED_DT, FrameCombatSnapshot, FrameWeaponKind, LimbSocket, TracerSnapshot, WeaponKind,
    WeaponState,
};

use super::{DynamicMeshes, viewmodel::smooth};

// Unit displacement of a critically damped spring after a velocity impulse.
// The second axis has a delayed peak and a small dip on the return stroke.
fn stroke(age: f32, peak_time: f32) -> Vec2 {
    let u = age / peak_time;
    let stock = u * (1. - u).exp();
    Vec2::new(stock, stock * u * (0.99 - 0.20 * u))
}

impl DynamicMeshes {
    /// Move the wrist before the two-arm solve. The shoulder and torso use
    /// their own slower spring in Motion. Keep the bore direction unchanged.
    pub fn recoil(
        &self,
        frame: &mut FrameCombatSnapshot,
        tracers: &[TracerSnapshot],
        subtick: f32,
    ) {
        use FrameWeaponKind::*;
        if self.frame_shots.is_empty()
            || frame.downed
            || frame.active_graft.is_some()
            || frame.limb(LimbSocket::RightArm).severed
        {
            return;
        }
        // Time to full compression, travel along the bore, lift in metres.
        let (peak, travel, lift) = match frame.primary_weapon {
            Some(RangerScatterCarbine | SpectrePulseCarbine) => (0.014, 0.15, 0.065),
            Some(CrownHeavyAutocannon) => (0.020, 0.235, 0.115),
            Some(FrameRailMusket) => (0.024, 0.32, 0.155),
            Some(FoundryBreachCannon | AegisSiegeProjector) => (0.027, 0.35, 0.125),
            Some(LonghunterHeavyRailgun | ArbalestLinearCannon) => (0.031, 0.39, 0.18),
            None => return,
        };
        let mut response = Vec2::ZERO;
        for t in tracers {
            let age = t.age + subtick;
            if age < t.lifetime
                && self
                    .frame_shots
                    .iter()
                    .any(|s| s.frame_id == frame.frame_id && s.matches(t))
            {
                // Fade the tail smoothly before the engine retires the tracer.
                let fade = smooth((1. - age / t.lifetime) / 0.30);
                response += stroke(age, peak) * fade;
            }
        }
        let arm = &mut frame.right_arm_pose;
        let up = frame.ground_normal.reject_from_normalized(arm.aim_dir);
        let kick = up * (lift * response.y.clamp(-0.15, 1.2))
            - arm.aim_dir * (travel * response.x.min(1.2));
        arm.wrist += kick;
        arm.elbow += kick * 0.64;
    }
}

/// The fastest Pilot weapon can start a third shot before the first settles.
/// Keep the firing ticks so repeated draws of one snapshot never add energy.
#[derive(Clone, Copy, Default)]
pub(super) struct PilotRecoil {
    kind: Option<WeaponKind>,
    shots: [Option<u64>; 3],
}

impl PilotRecoil {
    pub(super) fn sample(
        &mut self,
        weapon: WeaponState,
        peak: f32,
        tick: u64,
        subtick: f32,
    ) -> Vec2 {
        if weapon.recoil_kick <= 0.00001 || peak <= 0. {
            *self = Self::default();
            return Vec2::ZERO;
        }
        // Recover the last firing tick from step_weapon's exponential decay.
        // Cooldown alone reaches zero while the barrel is still returning.
        let elapsed = (peak / weapon.recoil_kick).ln() / (18. * FIXED_DT);
        let fired = tick.saturating_sub(elapsed.round() as u64);
        if self.kind != Some(weapon.kind) || self.shots[0].is_some_and(|t| fired < t) {
            self.shots = [None; 3];
            self.kind = Some(weapon.kind);
        }
        if self.shots[0] != Some(fired) {
            self.shots.rotate_right(1);
            self.shots[0] = Some(fired);
        }
        let peak_time = match weapon.kind {
            WeaponKind::CrownCoilCarbine => 0.019,
            WeaponKind::M76MinutemanRifle => 0.026,
            WeaponKind::PilotRailMusket => 0.034,
        };
        let mut response = Vec2::ZERO;
        for &shot in self.shots.iter().flatten() {
            let age = (tick - shot) as f32 * FIXED_DT + subtick;
            if age < 0.30 {
                response += stroke(age, peak_time) * smooth((0.30 - age) / 0.06);
            }
        }
        // Metres and radians. Keep the stock outside the near plane.
        Vec2::new(
            (peak * 0.82 * response.x).min(0.076),
            (peak * 1.16 * response.y).clamp(-0.024, 0.13),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::{Vec3, vec3};
    use orbital_rebellion_engine::{FrameModelKind, TRACER_LIFETIME_SEC, WeaponCatalog};

    #[test]
    fn pilot_stock_moves_before_the_barrel_then_the_nose_dips_and_settles() {
        let catalog = WeaponCatalog::default();
        for peak in [0.045, 0.06, 0.11] {
            let at = |kind, age: f32| {
                let mut weapon = WeaponState::from_spec(catalog.spec(kind));
                let tick = (age / FIXED_DT).floor() as u64;
                weapon.recoil_kick = peak * (-18. * tick as f32 * FIXED_DT).exp();
                PilotRecoil::default().sample(weapon, peak, tick, age - tick as f32 * FIXED_DT)
            };
            let rifle = |t| at(WeaponKind::M76MinutemanRifle, t);
            assert_eq!(rifle(0.), Vec2::ZERO);
            assert!(rifle(0.008).x > 0.);
            assert!(rifle(0.026).x > rifle(0.05).x);
            assert!(rifle(0.026).y < rifle(0.04).y);
            assert!(at(WeaponKind::CrownCoilCarbine, 0.11).x < rifle(0.11).x);
            assert!(rifle(0.11).x < at(WeaponKind::PilotRailMusket, 0.11).x);
            assert!(rifle(0.19).y < 0. && rifle(0.19).x < rifle(0.008).x);
            assert_eq!(rifle(1.), Vec2::ZERO);
        }
    }

    #[test]
    fn pilot_bursts_carry_residual_motion_at_30_60_and_240_hz() {
        let catalog = WeaponCatalog::default();
        let spec = catalog.spec(WeaponKind::M76MinutemanRifle);
        let run = |step| {
            let mut weapon = WeaponState::from_spec(spec);
            let mut history = PilotRecoil::default();
            let mut poses = vec![];
            // Measure every 1/30 s while sampling at each display rate.
            for quarter in (0..=160).step_by(step) {
                let tick = quarter / 4;
                let age = (tick % 7) as f32 * FIXED_DT;
                weapon.recoil_kick = spec.recoil_kick * (-18. * age).exp();
                let pose = history.sample(
                    weapon,
                    spec.recoil_kick,
                    tick,
                    (quarter % 4) as f32 * FIXED_DT * 0.25,
                );
                if quarter % 8 == 0 {
                    poses.push(pose);
                }
            }
            poses
        };
        let poses = run(1);
        assert_eq!(poses, run(4));
        assert_eq!(poses, run(8));
        // At tick 14 a new impulse has just begun. The previous one is still settling.
        assert!(poses[7].x > 0.001);
        assert!(poses.iter().all(|p| p.x <= 0.076 && p.y.abs() <= 0.13));
    }

    #[test]
    fn frame_stroke_tracks_fractional_time_without_losing_the_support_grip() {
        let shot = TracerSnapshot {
            start: Vec3::ZERO,
            end: -Vec3::Z * 25.,
            age: 0.,
            lifetime: TRACER_LIFETIME_SEC,
            weapon: WeaponKind::PilotRailMusket,
            hit_target: false,
        };
        let mut meshes = DynamicMeshes::default();
        meshes.frame_shot(1, shot.start, shot.end);
        let stroke = |kind, age: f32, subtick: f32| {
            let mut c = FrameCombatSnapshot::new(1, kind, Vec3::ZERO, 0., &Default::default());
            let aim = vec3(0., 0.26, -1.).normalize();
            c.right_arm_pose.aim_dir = aim;
            crate::frame_visuals::brace_weapon(&mut c, 0.);
            crate::chassis::align(&mut c);
            let start = c.right_arm_pose.wrist;
            meshes.recoil(&mut c, &[TracerSnapshot { age, ..shot }], subtick);
            let travel = (start - c.right_arm_pose.wrist).dot(aim);
            let mut stride = crate::motion::Stride::default();
            stride.powered = true;
            stride.brace(&mut c);
            assert_eq!(c.right_arm_pose.aim_dir, aim);
            crate::frame_visuals::assert_support_grip(c);
            travel
        };
        let light = stroke(FrameModelKind::RangerCourier, FIXED_DT, 0.);
        let heavy = stroke(FrameModelKind::LonghunterRifleman, FIXED_DT, FIXED_DT * 0.5);
        assert!(heavy > light && light > 0.);
        assert!(heavy > stroke(FrameModelKind::LonghunterRifleman, FIXED_DT, 0.));
        assert_eq!(
            heavy,
            stroke(FrameModelKind::LonghunterRifleman, FIXED_DT * 1.5, 0.)
        );
        assert_eq!(
            stroke(FrameModelKind::LonghunterRifleman, shot.lifetime, 0.),
            0.
        );
    }
}
