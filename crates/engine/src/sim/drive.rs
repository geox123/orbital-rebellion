//! Piloted Frame propulsion. The launch impulse and sustained drive share one
//! collision sweep, but only a fresh impulse spends the dash cooldown.
use super::*;
use crate::frame::AirDash;
use crate::variants::FrameVariantSpec;

const LIFT_DELAY: f32 = 0.2;
pub(super) const CEILING: f32 = 48.;

impl FrameSnapshot {
    pub fn boosting(&self) -> bool {
        self.ground_boost || self.dash_remaining > 0.
    }

    pub fn flying(&self) -> bool {
        self.kind == FrameModelKind::Spectre && self.lift_hold >= LIFT_DELAY
    }

    pub fn air_dashing(&self) -> bool {
        matches!(self.air_dash, AirDash::Active(_))
    }

    pub fn dash_ready(&self) -> bool {
        if self.grounded {
            self.dash_cooldown <= 0. && self.dash_remaining <= 0.
        } else {
            matches!(self.air_dash, AirDash::Ready)
                || (self.flying() && !self.air_dashing() && self.dash_cooldown <= 0.)
        }
    }

    pub(super) fn reset_drive(&mut self) {
        if self.air_dashing() {
            self.end_air_dash();
        }
        self.boost_held = false;
        self.air_dash = AirDash::Ready;
        self.ground_boost = false;
        self.dash_remaining = 0.;
        self.lift_hold = 0.;
    }

    pub(super) fn update_lift(&mut self, input: PilotInput, dt: f32) {
        if self.kind != FrameModelKind::Spectre || self.flying() {
            return;
        }
        // A tap still performs the normal hop. Latch only after takeoff.
        if input.jump && !input.crouch && (!self.grounded || self.hop_cooldown <= 0.) {
            self.lift_hold = (self.lift_hold + dt).min(LIFT_DELAY);
        } else {
            self.lift_hold = 0.;
        }
    }

    pub(super) fn tick_dash(&mut self, dt: f32) {
        self.dash_cooldown = (self.dash_cooldown - dt).max(0.);
        self.dash_remaining = (self.dash_remaining - dt).max(0.);
        if self.air_dashing() && self.dash_remaining <= 0. {
            self.end_air_dash();
        }
    }

    pub(super) fn start_dash(&mut self, spec: &FrameVariantSpec, direction: Vec3) {
        self.ground_boost = false;
        self.dash_remaining = spec.dash_duration;
        self.dash_cooldown =
            spec.dash_cooldown * self.mobility.dash_cooldown * self.overdrive.dash_cooldown_mult();
        if !self.grounded {
            self.air_dash = AirDash::Active(direction);
        }
    }

    pub(super) fn drive(
        &mut self,
        spec: &FrameVariantSpec,
        input: PilotInput,
        wish: Vec3,
        pitch: f32,
        dt: f32,
    ) -> bool {
        let speed = self.overdrive.speed_mult();
        let walk = spec.walk_speed * self.mobility.walk * speed;
        let boost = spec.dash_speed * self.mobility.dash * speed;
        self.tick_dash(dt);
        // Crossing a ledge while holding boost never spends the airborne charge.
        let pressed = input.dash_pressed || (input.sprint && !self.boost_held);
        self.boost_held = input.sprint;
        let launch = pressed && self.dash_ready();
        let forward = yaw_basis(self.yaw).0;
        if launch {
            // Keep a world-space heading while the sights turn independently.
            let direction = if self.grounded {
                wish.normalize_or(forward)
            } else {
                let lift = (input.jump as i8 - input.crouch as i8) as f32;
                let axes = Vec3::new(input.move_right, lift, -input.move_forward);
                (Quat::from_rotation_y(self.yaw) * axes)
                    .normalize_or(look_direction(self.yaw, pitch))
            };
            self.start_dash(spec, direction);
        }
        if let AirDash::Active(direction) = self.air_dash {
            self.velocity = direction * boost;
            return launch;
        }
        let prev = self.velocity.with_y(0.);
        let driving = input.sprint && wish != Vec3::ZERO && (self.grounded || self.flying());
        let velocity = if launch {
            wish.normalize_or(forward) * boost
        } else if self.dash_remaining > 0. {
            prev.normalize_or(forward) * boost
        } else if driving {
            // Redirect thrust over several ticks. A reversal must shed momentum.
            self.ground_boost = true;
            prev.move_towards(wish * boost, boost * 6. * dt)
        } else if self.ground_boost || self.flying() {
            let target = wish * if self.flying() { walk * 1.5 } else { walk };
            let braked = prev.move_towards(target, boost * 8. * dt);
            self.ground_boost = self.ground_boost && braked.length() > target.length() + 0.01;
            braked
        } else {
            wish * walk
        };
        self.velocity = velocity.with_y(self.velocity.y);
        launch
    }

    fn end_air_dash(&mut self) {
        self.air_dash = AirDash::Spent;
        self.dash_remaining = 0.;
        // The burst is thrust for a fixed distance. Resume gravity without residual lift.
        self.velocity.y = 0.;
    }

    pub(super) fn resolve_air_dash(&mut self, applied: Vec3, dt: f32, was_grounded: bool) {
        if let AirDash::Active(dir) = self.air_dash {
            // Keep glancing slides. Cut power when the sweep stops a head-on dash.
            if self.grounded || applied.dot(dir) <= self.velocity.length() * dt * 0.25 {
                self.end_air_dash();
                self.velocity = applied.with_y(0.) / dt;
            }
        }
        if self.grounded && was_grounded {
            self.air_dash = AirDash::Ready;
        }
    }
}

impl HeadlessSimulation {
    pub(super) fn fly_spectre(&self, frame: &mut FrameSnapshot, input: PilotInput, dt: f32) {
        let vertical = if input.crouch {
            -16.
        } else if input.jump {
            18.
        } else {
            0.
        };
        frame.velocity.y += (vertical - frame.velocity.y).clamp(-80. * dt, 80. * dt);
        self.limit_airspace(frame, dt);
    }

    pub(super) fn limit_airspace(&self, frame: &mut FrameSnapshot, dt: f32) {
        let climb = frame.velocity.y;
        // Anchor the ceiling to the Sector, so landing on rooftops cannot ratchet it up.
        let mut room = (self.spawn_pos.y + CEILING - frame.position.y).max(0.);
        if climb > 0. {
            // Prevent repeated upward pressure from nudging the capsule into a flat soffit.
            // The full sweep still handles edges, angled roofs and lateral movement.
            let half = self.frame_tuning.capsule_half_height + self.frame_tuning.capsule_radius;
            let origin = frame.position + Vec3::Y * half;
            let ray = Ray::new(
                Vector::new(origin.x, origin.y, origin.z),
                Vector::new(0., 1., 0.),
            );
            if let Some((_, gap)) = self
                .environment_query_pipeline(&DefaultQueryDispatcher)
                .cast_ray(&ray, half + climb * dt + 0.05, true)
            {
                room = room.min((gap - half - 0.05).max(0.));
            }
        }
        frame.velocity.y = climb.min(room / dt);
        // Refuse to fly out beyond the last playable surface.
        let next = frame.position + frame.velocity.with_y(0.) * dt + Vec3::Y;
        if self.ground_below(next, CEILING + 48.).is_none() {
            frame.velocity.x = 0.;
            frame.velocity.z = 0.;
        }
    }
}
