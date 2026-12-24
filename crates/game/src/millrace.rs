//! Operation Millrace is a single sortie. Its clock and objectives belong to
//! this simulation only and never enter the campaign or a network session.
mod crew;
mod panel;
mod route;
mod sentry;

use crate::{
    ActiveSector, AppScreen, AppState, AssetPaths, GameMode, SectorSetup, load_sector,
    set_cursor_capture,
};
use crate::{
    Faction, FrameModelKind, HeadlessSimulation, LimbSocket, PilotInput, SectorScene,
    SkirmishConfig, TacticalCommand,
};
use glam::{Vec3, vec3};
use orbital_rebellion_engine::{CapturePointId, FrameSpawn};
pub(crate) use panel::{Action, draw};
pub(crate) use route::route;
use sentry::Sentry;
use std::f32::consts::FRAC_PI_2;

pub(crate) fn open(state: &mut AppState, paths: &AssetPaths) -> Result<(), String> {
    load_sector(
        state,
        paths,
        ActiveSector::ConcordValley,
        SectorSetup::Millrace,
    )?;
    state.story_campaign = None;
    state.game_mode = GameMode::MultiplayerSkirmish;
    state.tactical_map_open = false;
    state.hangar_ui_open = false;
    state.foundry_return_to_title = false;
    state.screen = AppScreen::Operation;
    state.toast = None;
    set_cursor_capture(&state.window, &mut state.cursor_captured, false);
    Ok(())
}

pub(crate) fn deploy(
    state: &mut AppState,
    paths: &AssetPaths,
    interactive: bool,
) -> Result<(), String> {
    if state.mission.as_ref().is_none_or(Mission::finished) {
        open(state, paths)?;
    }
    state.screen = AppScreen::Playing;
    state.accumulator = 0.;
    state.last_frame = std::time::Instant::now();
    state.keys.clear();
    state.pending_look = (0., 0.);
    state.fire_held = false;
    state.rmb_held = false;
    if interactive {
        set_cursor_capture(&state.window, &mut state.cursor_captured, true);
    }
    Ok(())
}

pub(crate) fn backdrop(t: f32) -> crate::CameraView {
    // Frame the Sapper on the open side of the briefing sheet.
    let eye = vec3(-53.6 + 0.7 * (0.24 * t).sin(), 2.2, 4.);
    let dir = (vec3(-68., 3.9, -2.8) - eye).normalize();
    crate::CameraView {
        eye,
        yaw: (-dir.x).atan2(-dir.z),
        pitch: dir.y.asin(),
        roll: 0.,
    }
}

const DEADLINE: u32 = 240 * 60;
const HOLD: u32 = 10 * 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    Board,
    Breach,
    Duel,
    Hold,
    Won,
    Lost,
}

pub(crate) struct Mission {
    sapper: u32,
    sentry: Sentry,
    stage: Stage,
    completed: usize,
    ticks: u32,
    hold_ticks: u32,
    breach_x: f32,
    hull: f32,
    failure: Option<&'static str>,
}

// Reserve one pad for the Pilot. Leave all infantry and squad spawners alone.
pub(crate) fn prepare(scene: &mut SectorScene) -> Result<(), String> {
    if !scene
        .capture_zones
        .iter()
        .any(|z| z.id == CapturePointId::B)
        || !scene.colliders.iter().any(|c| is_bay(&c.name))
    {
        return Err("Operation Millrace needs the Concord Valley foundry".into());
    }
    let pad = vec3(-62., 0.25, -5.5);
    scene.pilot_spawn = pad + vec3(-2.18, 0.06, 0.);
    scene.pilot_spawn_yaw = -FRAC_PI_2;
    scene.frame_spawns = vec![FrameSpawn {
        name: "MillraceSapper".into(),
        position: pad,
        yaw: scene.pilot_spawn_yaw,
        kind: FrameModelKind::IronwallSapper,
    }];
    Ok(())
}

pub(crate) fn start(sim: &mut HeadlessSimulation, scene: &SectorScene) -> Result<Mission, String> {
    let sapper = sim
        .nearby_frame()
        .filter(|f| f.kind == FrameModelKind::IronwallSapper)
        .ok_or("Sapper out of boarding range")?
        .id;
    sim.set_pilot_pose(scene.pilot_spawn, scene.pilot_spawn_yaw, 0.41);
    sim.enable_skirmish(
        scene,
        SkirmishConfig {
            // A timed evacuation ends on the objective clock, never on ticket bleed.
            starting_tickets: 10_000.,
            ticket_bleed_per_sec: 0.,
            ..Default::default()
        },
    );
    sim.issue_tactical_command(TacticalCommand::OrderSquadObjective(CapturePointId::B));
    sim.deploy_enemy_reserves(CapturePointId::C, CapturePointId::B, 1, 0);
    let sentry = Sentry::deploy(sim);
    Ok(Mission {
        sapper,
        sentry,
        stage: Stage::Board,
        completed: 0,
        ticks: 0,
        hold_ticks: 0,
        breach_x: 0.,
        hull: 1.,
        failure: None,
    })
}

fn is_bay(name: &str) -> bool {
    matches!(
        name.as_bytes().split_last(),
        Some((b'0'..=b'4', b"FoundryNorthBay"))
    )
}

fn in_mill(position: Vec3, mill: &orbital_rebellion_engine::CaptureZoneState) -> bool {
    (position - mill.position).with_y(0.).length_squared() <= mill.radius * mill.radius
}

pub(crate) struct Orders {
    pub step: usize,
    pub seconds: u32,
    pub title: &'static str,
    pub hint: &'static str,
    pub marker: Option<Vec3>,
    pub lock: f32,
    pub progress: Option<(&'static str, f32)>,
    pub escorting: bool,
    pub counterattack: Option<(&'static str, f32)>,
}

impl Mission {
    pub(crate) fn orders(
        &self,
        sim: &HeadlessSimulation,
        sk: &orbital_rebellion_engine::SkirmishSnapshot,
    ) -> Orders {
        let frame = sim.active_frame().filter(|f| f.id == self.sapper);
        let mut orders = Orders {
            step: self.completed + 1,
            seconds: (DEADLINE - self.ticks).div_ceil(60),
            title: "BOARD THE IRONWALL SAPPER",
            hint: "Approach the Sapper and press E to board.",
            marker: None,
            lock: self.sentry.lock(),
            progress: None,
            escorting: false,
            counterattack: None,
        };
        let Some(frame) = frame else {
            if self.completed > 0 {
                orders.title = "RETURN TO THE SAPPER";
            }
            if !sim.nearby_frame().is_some_and(|f| self.can_board(f.id)) {
                orders.marker = sim
                    .frame_combat_snapshot(self.sapper)
                    .map(|f| f.position + 3. * Vec3::Y);
            }
            return orders;
        };
        let feet = frame.position;
        let (title, hint, marker) = match self.stage {
            Stage::Breach if feet.x < -17. => {
                let x = if feet.x < -50. { -48.5 } else { -16. };
                (
                    "CROSS THE CREEK",
                    "Cross north of the bridge. Press Shift to dash.",
                    Some(vec3(x, 1.6, -8.5)),
                )
            }
            Stage::Breach if feet.x < -8. => (
                "REACH THE MILL",
                "Pass the wall. Turn left toward the mill.",
                Some(vec3(0., 1.6, -1.)),
            ),
            Stage::Breach => (
                "BREACH THE FOUNDRY",
                "Fire at the bricks above the balcony.",
                Some(vec3(0., 6., -12.)),
            ),
            Stage::Duel => {
                orders.progress = Some(("ARBALEST", self.sentry.health(sim)));
                (
                    "SILENCE THE ARBALEST",
                    "Aim for the torso or weapon arm. Click each shot.",
                    Some(self.sentry.position(sim) + Vec3::Y * 4.35),
                )
            }
            Stage::Hold => {
                let mill = sk
                    .zones
                    .iter()
                    .find(|z| z.id == CapturePointId::B)
                    .expect("validated foundry");
                if !in_mill(feet, mill) {
                    (
                        "RETURN TO FOUNDRY MILL  [B]",
                        "Stay inside the zone to cover the crew.",
                        Some(mill.position + 1.6 * Vec3::Y),
                    )
                } else if let Some(enemy) = sim.nearest_assault_frame(CapturePointId::B) {
                    let inside = in_mill(enemy.position, mill);
                    orders.counterattack = sim.frame_combat_snapshot(enemy.id).map(|combat| {
                        let core = combat.limb(LimbSocket::Core);
                        (
                            enemy.kind.display_name(),
                            core.durability / core.max_durability.max(1.),
                        )
                    });
                    let pinned = inside || mill.owner != Some(Faction::ContinentalMilitia);
                    orders.progress = Some((
                        if pinned { "PAUSED" } else { "EVACUATION" },
                        self.hold_ticks as f32 / HOLD as f32,
                    ));
                    (
                        if inside {
                            "CLEAR THE MILL  [B]"
                        } else {
                            "CROWN COUNTERATTACK  [B]"
                        },
                        if inside {
                            "Crew pinned. Destroy the Frame or its weapon arm."
                        } else if pinned {
                            "Take back the mill. Keep the Sapper inside B."
                        } else {
                            "Stay inside B. Stop the Crown Frames at the gate."
                        },
                        Some(enemy.position + Vec3::Y * 4.35),
                    )
                } else if mill.owner != Some(Faction::ContinentalMilitia) {
                    orders.progress = Some(("CONTROL", (mill.control + 1.) * 0.5));
                    (
                        "CAPTURE FOUNDRY MILL  [B]",
                        "Keep the Sapper inside. Clear Crown troops.",
                        None,
                    )
                } else {
                    orders.escorting = true;
                    orders.progress = Some(("EVACUATION", self.hold_ticks as f32 / HOLD as f32));
                    (
                        "HOLD FOUNDRY MILL  [B]",
                        "Cover the crew. Leaving pauses the evacuation.",
                        Some(self.crew_focus() + Vec3::Y * 1.45),
                    )
                }
            }
            _ => return orders,
        };
        orders.title = title;
        orders.hint = hint;
        orders.marker = marker;
        orders
    }

    pub(crate) fn summary(&self) -> String {
        format!(
            "stage={:?} ticks={} objectives={} hull={:.0}%",
            self.stage,
            self.ticks,
            self.completed,
            100. * self.hull
        )
    }

    pub(crate) fn can_board(&self, id: u32) -> bool {
        id == self.sapper
    }

    pub(crate) fn finished(&self) -> bool {
        matches!(self.stage, Stage::Won | Stage::Lost)
    }

    pub(crate) fn filter_input(&self, sim: &HeadlessSimulation, input: &mut PilotInput) {
        // The extraction order belongs to this specific Chassis. The sentry
        // and allied squad members are not spare boarding pads.
        if sim.active_frame().is_none() && sim.nearby_frame().is_some_and(|f| f.id != self.sapper) {
            input.interact = false;
            input.extract_core = false;
        }
    }

    fn fail(&mut self, reason: &'static str) {
        self.failure = Some(reason);
        self.stage = Stage::Lost;
    }

    fn advance(&mut self, stage: Stage) {
        self.completed += 1;
        self.stage = stage;
    }

    pub(crate) fn step(&mut self, sim: &mut HeadlessSimulation) {
        if self.finished() {
            return;
        }
        self.ticks += 1;
        self.sentry.tick(sim, self.sapper);
        let Some(frame) = sim.frame_combat_snapshot(self.sapper).filter(|f| !f.downed) else {
            self.hull = 0.;
            return self.fail("The Ironwall Sapper was destroyed.");
        };
        let core = frame.limb(LimbSocket::Core);
        self.hull = (core.durability / core.max_durability).clamp(0., 1.);
        let aboard = sim.active_frame().is_some_and(|f| f.id == self.sapper);
        match self.stage {
            Stage::Board if aboard => self.advance(Stage::Breach),
            Stage::Breach if aboard => {
                if let Some(gap) = sim.broken_cover().iter().find(|c| is_bay(&c.name)) {
                    self.breach_x = gap.center.x;
                    sim.deploy_enemy_reserves(CapturePointId::C, CapturePointId::B, 3, 0);
                    self.advance(Stage::Duel);
                }
            }
            Stage::Duel if aboard && self.sentry.neutralized(sim) => {
                self.advance(Stage::Hold);
                sim.deploy_enemy_reserves(CapturePointId::C, CapturePointId::B, 3, 2);
                sim.issue_tactical_command(TacticalCommand::OrderSquadObjective(CapturePointId::B));
            }
            Stage::Hold => {
                let held = aboard
                    && sim.skirmish_snapshot().is_some_and(|sk| {
                        sk.zones.iter().any(|z| {
                            z.id == CapturePointId::B
                                && z.owner == Some(Faction::ContinentalMilitia)
                                && in_mill(frame.position, z)
                                && !sim
                                    .nearest_assault_frame(z.id)
                                    .is_some_and(|enemy| in_mill(enemy.position, z))
                        })
                    });
                // The crew stop when they lose cover and resume from the same spot.
                if held {
                    self.hold_ticks += 1;
                }
                if self.hold_ticks >= HOLD {
                    self.advance(Stage::Won);
                }
            }
            _ => {}
        }
        if !self.finished() && self.ticks >= DEADLINE {
            self.fail("Time ran out before the crew could evacuate.");
        }
    }
}
