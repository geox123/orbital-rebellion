use glam::Vec3;
use serde::{Deserialize, Serialize};

pub const DEFAULT_HOLDOUT_DURATION_SEC: f32 = 12.0;
pub const FORCE_SEVER_DAMAGE: f32 = 9999.0;
pub const PILOT_THROW_PHASE_SEC: f32 = 1.6;
pub const BATTERED_DETACH_PHASE_SEC: f32 = 1.6;
pub const VERTICAL_LOCK_PHASE_SEC: f32 = 1.4;
pub const SKYWARD_BEAM_PHASE_SEC: f32 = 3.2;
pub const SKYWARD_BEAM_HEIGHT_M: f32 = 320.0;
pub const RUBBLE_SAFETY_POS: Vec3 = Vec3::new(0.0, 0.35, 16.5);
pub const BASTION_PEDESTAL_POS: Vec3 = Vec3::new(0.0, 0.16, 0.0);
pub const KNOX_THROW_BARK: &str =
    "KNOX: \"Hatch locked! Stay in the trench, Pilot — you're not dying with this Chassis!\"";
pub const KNOX_LAST_SHOOTING_BARK: &str =
    "KNOX: \"Lantern Core at critical overload... Tell the valley, the sky belongs to all of us!\"";

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FinaleConfig {
    pub holdout_duration_sec: f32,
    pub rubble_safety_pos: [f32; 3],
}

impl Default for FinaleConfig {
    fn default() -> Self {
        Self {
            holdout_duration_sec: DEFAULT_HOLDOUT_DURATION_SEC,
            rubble_safety_pos: RUBBLE_SAFETY_POS.to_array(),
        }
    }
}

/// Ordered phases of the Coastal Star-Fort *Last Shooting* sacrifice climax.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum FinalePhase {
    BastionHoldout {
        elapsed_sec: f32,
        holdout_target_sec: f32,
    },
    PilotThrownClear {
        timer_sec: f32,
    },
    BatteredSacrifice {
        timer_sec: f32,
    },
    VerticalSkywardLock {
        timer_sec: f32,
    },
    LastShootingBeam {
        timer_sec: f32,
    },
    EndCredits {
        elapsed_sec: f32,
    },
}

/// Active colossal skyward golden-blue Rail-Musket beam piercing the descending flagship reactor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SkywardBeamSnapshot {
    pub origin: Vec3,
    pub apex: Vec3,
    pub intensity: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FinaleSnapshot {
    pub prototype_frame_id: u32,
    pub phase: FinalePhase,
    pub holdout_progress: f32,
    pub pilot_thrown_to_safety: bool,
    pub core_overloaded: bool,
    pub vertical_aim_locked: bool,
    pub active_skyward_beam: Option<SkywardBeamSnapshot>,
    pub storm_flagship_factor: f32,
    pub credits_complete: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum FinaleEvent {
    HoldoutThresholdReached,
    PilotLaunchedToSafety { landing_pos: Vec3 },
    SacrificeSocketsDetached { frame_id: u32 },
    CoreOverloaded { frame_id: u32 },
    VerticalAimLocked { frame_id: u32 },
    LastShootingFired {
        frame_id: u32,
        origin: Vec3,
        apex: Vec3,
    },
    KnoxSubtitle { text: String },
    FinaleCompleted,
}

/// Internal side effects emitted by `StarFortFinaleDirector::advance` for `HeadlessSimulation` to apply.
pub(crate) struct FinaleTickActions {
    pub protect_sacrifice: bool,
    pub launch_pilot_to: Option<Vec3>,
    pub detach_head_and_left_arm: bool,
    pub lock_right_arm_vertical: bool,
    pub fire_skyward_beam: bool,
}

pub(crate) struct StarFortFinaleDirector {
    pub prototype_frame_id: u32,
    pub config: FinaleConfig,
    pub phase: FinalePhase,
    pub pilot_thrown_to_safety: bool,
    pub core_overloaded: bool,
    pub vertical_aim_locked: bool,
    pub active_skyward_beam: Option<SkywardBeamSnapshot>,
    pub storm_flagship_factor: f32,
}

impl StarFortFinaleDirector {
    pub fn new(prototype_frame_id: u32, config: FinaleConfig) -> Self {
        let target = config.holdout_duration_sec.max(0.5);
        Self {
            prototype_frame_id,
            config,
            phase: FinalePhase::BastionHoldout {
                elapsed_sec: 0.0,
                holdout_target_sec: target,
            },
            pilot_thrown_to_safety: false,
            core_overloaded: false,
            vertical_aim_locked: false,
            active_skyward_beam: None,
            storm_flagship_factor: 1.0,
        }
    }

    pub fn snapshot(&self) -> FinaleSnapshot {
        let holdout_progress = match self.phase {
            FinalePhase::BastionHoldout {
                elapsed_sec,
                holdout_target_sec,
            } => (elapsed_sec / holdout_target_sec.max(0.1)).clamp(0.0, 1.0),
            _ => 1.0,
        };
        FinaleSnapshot {
            prototype_frame_id: self.prototype_frame_id,
            phase: self.phase,
            holdout_progress,
            pilot_thrown_to_safety: self.pilot_thrown_to_safety,
            core_overloaded: self.core_overloaded,
            vertical_aim_locked: self.vertical_aim_locked,
            active_skyward_beam: self.active_skyward_beam,
            storm_flagship_factor: self.storm_flagship_factor,
            credits_complete: matches!(self.phase, FinalePhase::EndCredits { .. }),
        }
    }

    pub fn is_boarding_locked(&self) -> bool {
        !matches!(self.phase, FinalePhase::BastionHoldout { .. })
    }

    pub fn advance(&mut self, dt: f32, events: &mut Vec<FinaleEvent>) -> FinaleTickActions {
        let mut actions = FinaleTickActions {
            protect_sacrifice: self.is_boarding_locked(),
            launch_pilot_to: None,
            detach_head_and_left_arm: false,
            lock_right_arm_vertical: matches!(
                self.phase,
                FinalePhase::VerticalSkywardLock { .. } | FinalePhase::LastShootingBeam { .. }
            ),
            fire_skyward_beam: false,
        };
        let fid = self.prototype_frame_id;

        match &mut self.phase {
            FinalePhase::BastionHoldout {
                elapsed_sec,
                holdout_target_sec,
            } => {
                *elapsed_sec += dt;
                self.storm_flagship_factor = 1.0;
                if *elapsed_sec >= *holdout_target_sec {
                    let landing = Vec3::from_array(self.config.rubble_safety_pos);
                    self.phase = FinalePhase::PilotThrownClear { timer_sec: 0.0 };
                    self.pilot_thrown_to_safety = true;
                    actions.protect_sacrifice = true;
                    actions.launch_pilot_to = Some(landing);
                    events.push(FinaleEvent::HoldoutThresholdReached);
                    events.push(FinaleEvent::PilotLaunchedToSafety {
                        landing_pos: landing,
                    });
                    events.push(FinaleEvent::KnoxSubtitle {
                        text: KNOX_THROW_BARK.to_string(),
                    });
                }
            }
            FinalePhase::PilotThrownClear { timer_sec } => {
                *timer_sec += dt;
                self.storm_flagship_factor = 1.05;
                if *timer_sec >= PILOT_THROW_PHASE_SEC {
                    self.phase = FinalePhase::BatteredSacrifice { timer_sec: 0.0 };
                    self.core_overloaded = true;
                    actions.detach_head_and_left_arm = true;
                    events.push(FinaleEvent::SacrificeSocketsDetached { frame_id: fid });
                    events.push(FinaleEvent::CoreOverloaded { frame_id: fid });
                }
            }
            FinalePhase::BatteredSacrifice { timer_sec } => {
                *timer_sec += dt;
                self.storm_flagship_factor = 1.15;
                if *timer_sec >= BATTERED_DETACH_PHASE_SEC {
                    self.phase = FinalePhase::VerticalSkywardLock { timer_sec: 0.0 };
                    self.vertical_aim_locked = true;
                    actions.lock_right_arm_vertical = true;
                    events.push(FinaleEvent::VerticalAimLocked { frame_id: fid });
                }
            }
            FinalePhase::VerticalSkywardLock { timer_sec } => {
                *timer_sec += dt;
                self.storm_flagship_factor = 1.25;
                actions.lock_right_arm_vertical = true;
                if *timer_sec >= VERTICAL_LOCK_PHASE_SEC {
                    self.phase = FinalePhase::LastShootingBeam { timer_sec: 0.0 };
                    actions.fire_skyward_beam = true;
                    self.storm_flagship_factor = 1.75;
                    events.push(FinaleEvent::KnoxSubtitle {
                        text: KNOX_LAST_SHOOTING_BARK.to_string(),
                    });
                }
            }
            FinalePhase::LastShootingBeam { timer_sec } => {
                *timer_sec += dt;
                actions.lock_right_arm_vertical = true;
                let fade = 1.0 - (*timer_sec / SKYWARD_BEAM_PHASE_SEC).clamp(0.0, 1.0) * 0.35;
                self.storm_flagship_factor = 1.45 + fade * 0.35;
                if *timer_sec >= SKYWARD_BEAM_PHASE_SEC {
                    self.active_skyward_beam = None;
                    self.storm_flagship_factor = 0.85;
                    self.phase = FinalePhase::EndCredits { elapsed_sec: 0.0 };
                    events.push(FinaleEvent::FinaleCompleted);
                }
            }
            FinalePhase::EndCredits { elapsed_sec } => {
                *elapsed_sec += dt;
                self.storm_flagship_factor = (self.storm_flagship_factor - dt * 0.15).max(0.45);
            }
        }
        actions
    }
}
