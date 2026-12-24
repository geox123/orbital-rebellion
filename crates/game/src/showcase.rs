//! Fixed-step camera moves for the offline clip recorder. These are enabled
//! only on explicitly named, local smoke runs.
use crate::{
    ActiveSector, CameraView, FrameModelKind, FrameSnapshot, HeadlessSimulation, PilotInput,
};
use glam::{Vec3, vec3};
use orbital_rebellion_engine::{ChassisLoadout, FIXED_DT};

mod overwatch;

#[derive(Clone, Copy)]
pub enum Shot {
    Hangar(usize),
    Portrait(usize),
    Machinery(FrameModelKind),
    Grip(FrameModelKind),
    Deck,
    Rehearsal,
    Operation,
    Fireteams,
    Intercept,
    Overwatch,
    Clash,
    Support,
    Escort,
    Lanes,
    Clearance,
    Wing,
    Relief,
    Breakout,
    Reserve,
    NorthWall,
    Ridge,
    Reinforce,
    Crossfire,
    Partner,
    Skyline,
    Vector { hud: bool },
    Yard,
    Hammer,
    Duel,
    Belt(FrameModelKind),
    Ascent { follow: bool },
    Flank { follow: bool },
    Slide,
    Volley,
    Reload,
    Pivot,
    Brace,
    WallRun,
    Mantle,
    Grapple,
    Dive,
    GuardStrike,
    Street,
    Harbor,
    Bridge,
    Paving,
    Creek,
    Atlantic,
    Parapet,
    Gaslight,
    Millrace,
    SeaGlass,
    SilverStreet,
    Porcelain,
    Timberline,
    FirstLight,
    Stormfront,
    Broadside,
    Lamplight,
    BlueHour,
    Patrol,
    Charge,
    Guard,
    Action,
    Detour,
    Crush,
    Splinter,
    Ironwall,
    Timber,
    Brick,
    Crossing,
    Undertow,
    Smokestack,
    River,
}

impl Shot {
    pub fn parse(s: &str, sector: ActiveSector) -> Result<Self, String> {
        let bad = || format!("Unknown shot or incompatible Sector: {s}");
        Ok(match (s, sector) {
            ("sapper_grip", ActiveSector::BarnHangar) => Self::Grip(FrameModelKind::IronwallSapper),
            ("aegis_grip", ActiveSector::BarnHangar) => Self::Grip(FrameModelKind::Aegis),
            ("forge_sapper", ActiveSector::BarnHangar) => {
                Self::Machinery(FrameModelKind::IronwallSapper)
            }
            ("forge_vanguard", ActiveSector::BarnHangar) => {
                Self::Machinery(FrameModelKind::Vanguard)
            }
            ("forge_spectre", ActiveSector::BarnHangar) => Self::Machinery(FrameModelKind::Spectre),
            ("forge_minuteman", ActiveSector::BarnHangar) => {
                Self::Machinery(FrameModelKind::Minuteman)
            }
            ("deck", ActiveSector::BarnHangar) => Self::Deck,
            ("rehearsal", ActiveSector::BarnHangar) => Self::Rehearsal,
            ("operation", ActiveSector::ConcordValley) => Self::Operation,
            ("fireteams", ActiveSector::ConcordValley) => Self::Fireteams,
            ("intercept", ActiveSector::ConcordValley) => Self::Intercept,
            ("overwatch", ActiveSector::ConcordValley) => Self::Overwatch,
            ("clash", ActiveSector::ConcordValley) => Self::Clash,
            ("support", ActiveSector::ConcordValley) => Self::Support,
            ("escort", ActiveSector::ConcordValley) => Self::Escort,
            ("lanes", ActiveSector::ConcordValley) => Self::Lanes,
            ("clearance", ActiveSector::ConcordValley) => Self::Clearance,
            ("wing", ActiveSector::ConcordValley) => Self::Wing,
            ("relief", ActiveSector::ConcordValley) => Self::Relief,
            ("breakout", ActiveSector::ConcordValley) => Self::Breakout,
            ("reserve", ActiveSector::ConcordValley) => Self::Reserve,
            ("north_wall", ActiveSector::ConcordValley) => Self::NorthWall,
            ("ridge", ActiveSector::ConcordValley) => Self::Ridge,
            ("reinforce", ActiveSector::ConcordValley) => Self::Reinforce,
            ("crossfire", ActiveSector::ConcordValley) => Self::Crossfire,
            ("partner", ActiveSector::ConcordValley) => Self::Partner,
            ("skyline", ActiveSector::ConcordValley) => Self::Skyline,
            ("vector", ActiveSector::ConcordValley) => Self::Vector { hud: false },
            ("vector_hud", ActiveSector::ConcordValley) => Self::Vector { hud: true },
            ("yard", ActiveSector::Courtyard) => Self::Yard,
            ("hammer", ActiveSector::Courtyard) => Self::Hammer,
            ("duel", ActiveSector::Courtyard) => Self::Duel,
            ("pick", ActiveSector::Courtyard) => Self::Belt(FrameModelKind::Minuteman),
            ("axe", ActiveSector::Courtyard) => Self::Belt(FrameModelKind::Vanguard),
            ("ascent" | "sapper_boost", ActiveSector::Courtyard) => Self::Ascent {
                follow: s == "sapper_boost",
            },
            ("flank" | "spectre_boost", ActiveSector::CoastalStarFort) => Self::Flank {
                follow: s == "spectre_boost",
            },
            ("slide", ActiveSector::Courtyard) => Self::Slide,
            ("volley", ActiveSector::Courtyard) => Self::Volley,
            ("reload", ActiveSector::Courtyard) => Self::Reload,
            ("pivot", ActiveSector::Courtyard) => Self::Pivot,
            ("brace", ActiveSector::Courtyard) => Self::Brace,
            ("wall_run", ActiveSector::Courtyard) => Self::WallRun,
            ("mantle", ActiveSector::Courtyard) => Self::Mantle,
            ("grapple", ActiveSector::Courtyard) => Self::Grapple,
            ("dive", ActiveSector::Courtyard) => Self::Dive,
            ("bash", ActiveSector::Courtyard) => Self::GuardStrike,
            ("timber", ActiveSector::Courtyard) => Self::Timber,
            ("brick", ActiveSector::ConcordValley) => Self::Brick,
            ("ironwall", ActiveSector::Courtyard) => Self::Ironwall,
            ("crossing", ActiveSector::ConcordValley) => Self::Crossing,
            ("undertow", ActiveSector::ConcordValley) => Self::Undertow,
            ("smokestack", ActiveSector::ConcordValley) => Self::Smokestack,
            ("river", ActiveSector::ConcordValley) => Self::River,
            ("street", ActiveSector::Courtyard) => Self::Street,
            ("harbor", ActiveSector::CoastalStarFort) => Self::Harbor,
            ("bridge", ActiveSector::ConcordValley) => Self::Bridge,
            ("paving", ActiveSector::Courtyard) => Self::Paving,
            ("creek", ActiveSector::ConcordValley) => Self::Creek,
            ("atlantic", ActiveSector::CoastalStarFort) => Self::Atlantic,
            ("parapet", ActiveSector::CoastalStarFort) => Self::Parapet,
            ("gaslight", ActiveSector::Courtyard) => Self::Gaslight,
            ("millrace", ActiveSector::ConcordValley) => Self::Millrace,
            ("sea_glass", ActiveSector::CoastalStarFort) => Self::SeaGlass,
            ("silver_street", ActiveSector::Courtyard) => Self::SilverStreet,
            ("porcelain", ActiveSector::Courtyard) => Self::Porcelain,
            ("timberline", ActiveSector::ConcordValley) => Self::Timberline,
            ("first_light", ActiveSector::CoastalStarFort) => Self::FirstLight,
            ("stormfront", ActiveSector::Courtyard) => Self::Stormfront,
            ("broadside", ActiveSector::Courtyard) => Self::Broadside,
            ("lamplight", ActiveSector::Courtyard) => Self::Lamplight,
            ("bluehour", ActiveSector::Courtyard) => Self::BlueHour,
            ("patrol", ActiveSector::ConcordValley) => Self::Patrol,
            ("guard", ActiveSector::ConcordValley) => Self::Guard,
            ("charge", ActiveSector::ConcordValley) => Self::Charge,
            ("action", ActiveSector::Courtyard) => Self::Action,
            ("detour", ActiveSector::ConcordValley) => Self::Detour,
            ("crush", ActiveSector::Courtyard) => Self::Crush,
            ("splinter", ActiveSector::Courtyard) => Self::Splinter,
            (_, ActiveSector::BarnHangar) => {
                let index = |prefix: &str| {
                    s.strip_prefix(prefix)
                        .and_then(|n| n.parse::<usize>().ok())
                        .filter(|&i| i < FrameModelKind::ROSTER_ALL.len())
                };
                index("portrait")
                    .map(Self::Portrait)
                    .or_else(|| index("frame").map(Self::Hangar))
                    .ok_or_else(bad)?
            }
            _ => return Err(bad()),
        })
    }

    // Clear training props before spawning either visuals or colliders.
    pub fn dress_set(self, scene: &mut orbital_rebellion_engine::SectorScene) {
        if matches!(self, Self::Overwatch) {
            overwatch::deploy(scene);
        }
        if self.live_fire() || self.west_lane() {
            scene.target_dummies.clear();
            scene.weapon_pickups.clear();
            scene.frame_weapon_pickups.clear();
        }
    }

    pub fn valley_config(self) -> orbital_rebellion_engine::SkirmishConfig {
        let mut config = orbital_rebellion_engine::SkirmishConfig::default();
        if matches!(
            self,
            Self::Escort
                | Self::Lanes
                | Self::Clearance
                | Self::Wing
                | Self::Relief
                | Self::NorthWall
                | Self::Ridge
                | Self::Reinforce
                | Self::Crossfire
        ) {
            config.pilot_faction = orbital_rebellion_engine::Faction::OrbitalCrown;
        }
        config
    }

    fn live_fire(self) -> bool {
        matches!(self, Self::Stormfront | Self::Broadside)
    }

    fn west_lane(self) -> bool {
        matches!(
            self,
            Self::Lamplight | Self::BlueHour | Self::Pivot | Self::Brace | Self::Reload
        )
    }

    /// Let the skirmish director run a short encounter down the west lane.
    pub fn prepare_scene(
        self,
        sim: &mut HeadlessSimulation,
        scene: &orbital_rebellion_engine::SectorScene,
    ) {
        if !self.live_fire() {
            if self.west_lane() {
                for f in sim.frames() {
                    if f.kind == FrameModelKind::Minuteman {
                        sim.set_frame_pose(f.id, vec3(16.23, 0.05, 16.4), 0.);
                    }
                }
            }
            self.prepare(sim);
            return;
        }
        use Faction::{ContinentalMilitia as militia, OrbitalCrown as crown};
        use SpawnerUnitKind::{Frame, Infantry};
        use orbital_rebellion_engine::{
            CapturePointId, CaptureZoneSpawn, Faction, SkirmishConfig, SpawnerUnitKind, UnitSpawner,
        };
        // Stow the training Chassis on the paved east side of the
        // cooperage, behind the firing line and clear of the Sapper's pad.
        for f in sim.frames() {
            let z = match f.kind {
                FrameModelKind::Minuteman => 16.4,
                FrameModelKind::Vanguard => 9.5,
                _ => continue,
            };
            sim.set_frame_pose(f.id, vec3(16.23, 0.05, z), 0.);
        }
        let mut encounter = scene.clone();
        let start = vec3(-6.05, 0.06, 13.2);
        let lane = start.x + sim.frame_tuning().chase_offset_right;
        encounter.unit_spawners = [
            (militia, Frame(FrameModelKind::Minuteman), start),
            (
                crown,
                Frame(FrameModelKind::Vanguard),
                vec3(lane, 0.05, -14.2),
            ),
            (militia, Infantry, vec3(-0.78, 0.09, 10.77)),
            (militia, Infantry, vec3(1.06, 0.09, 11.97)),
            (crown, Infantry, vec3(4.02, 0.07, -11.44)),
            (crown, Infantry, vec3(2.08, 0.06, -13.13)),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (faction, unit, position))| UnitSpawner {
            name: format!("Street patrol {i}"),
            faction,
            unit,
            position,
            yaw: if faction == militia {
                0.
            } else {
                std::f32::consts::PI
            },
        })
        .collect();
        encounter.capture_zones = [
            (CapturePointId::A, vec3(4.2, 0., -1.5)),
            (CapturePointId::B, vec3(lane, 0., 0.25)),
            (CapturePointId::C, vec3(2.78, 0., 0.1)),
        ]
        .into_iter()
        .map(|(id, position)| CaptureZoneSpawn {
            id,
            position,
            title: "Town square".into(),
            radius: 4.,
        })
        .collect();
        sim.enable_skirmish(&encounter, SkirmishConfig::default());
        let pitch = -0.08;
        sim.set_pilot_pose(start + vec3(0., 0.06, 2.), 0., pitch);
        sim.step(
            PilotInput {
                interact: true,
                ..Default::default()
            },
            FIXED_DT,
        );
        sim.sync_pilot_pose_keep_state(start, 0., pitch);
        for _ in 0..10 {
            sim.step(PilotInput::default(), FIXED_DT);
        }
    }

    /// Stage the offline shots in the real Sector. Leave pathfinding, collision
    /// and weapon hits to the same fixed-step simulation as a playable match.
    pub fn prepare(self, sim: &mut HeadlessSimulation) {
        // Operation Millrace loads the same live Sector as the title menu.
        if matches!(self, Self::Operation | Self::Overwatch) {
            return;
        }
        if matches!(self, Self::Partner) {
            use orbital_rebellion_engine::{CapturePointId, KnoxPosture, TacticalCommand};
            // Start at the west gate once the first squads have crossed the creek.
            for _ in 0..328 {
                sim.step(PilotInput::default(), FIXED_DT);
            }
            let frame = sim
                .frames()
                .into_iter()
                .find(|f| f.kind == FrameModelKind::IronwallSapper)
                .unwrap();
            let pad = vec3(-4., 0.26, -4.);
            let yaw = -std::f32::consts::FRAC_PI_2;
            sim.set_frame_pose(frame.id, pad, yaw);
            sim.set_pilot_pose(pad - Vec3::X * 2., yaw, 0.);
            sim.step(
                PilotInput {
                    interact: true,
                    ..Default::default()
                },
                FIXED_DT,
            );
            sim.step(
                PilotInput {
                    eject: true,
                    ..Default::default()
                },
                FIXED_DT,
            );
            sim.issue_tactical_command(TacticalCommand::OrderPartnerPosture(KnoxPosture::Guard));
            sim.issue_tactical_command(TacticalCommand::OrderSquadObjective(CapturePointId::B));
            for _ in 0..88 {
                sim.step(PilotInput::default(), FIXED_DT);
            }
            let pos = sim.snapshot().position;
            sim.sync_pilot_pose_keep_state(pos, yaw, 0.16);
            return;
        }
        if self.pilot_view() {
            let (start, yaw, pitch) = match self {
                // Between the two field pickups, clear of the Frame cannon.
                Self::Slide => (vec3(-0.18, 0.05, 16.2), 0., -0.115),
                // Start on the timber crate, then sweep right onto stone cover.
                Self::Volley => (vec3(-7.8, 0.05, 2.9), 0.565, -0.309),
                Self::Reload => (vec3(-7.3, 0.05, 14.3), 0.05, -0.09),
                // Kick into the alley before the west door pediment.
                Self::WallRun => (vec3(-19.25, 0.05, 1.6), 0.18, -0.13),
                Self::Mantle => (vec3(10.6, 0.05, -6.21), -std::f32::consts::FRAC_PI_2, -0.28),
                Self::Grapple => {
                    // Look up the alley, then center the sight on the actual
                    // chimney socket using the Pilot's normal target selection.
                    let start = vec3(-17., 0.05, -4.);
                    sim.set_pilot_pose(start, 0.146, 0.63);
                    let anchor = sim.best_grapple_candidate().expect("Foundry chimney");
                    let sight = look(sim.snapshot().eye_position, anchor.position);
                    (start, sight.yaw, sight.pitch)
                }
                _ => unreachable!(),
            };
            sim.set_pilot_pose(start, yaw, pitch);
            for _ in 0..20 {
                sim.step(PilotInput::default(), FIXED_DT);
            }
            return;
        }
        if matches!(
            self,
            Self::Reserve | Self::NorthWall | Self::Ridge | Self::Reinforce | Self::Crossfire
        ) {
            use orbital_rebellion_engine::{CapturePointId, TacticalCommand};
            if matches!(self, Self::Reinforce | Self::Crossfire) {
                for _ in 0..300 {
                    sim.step(PilotInput::default(), FIXED_DT);
                }
            }
            sim.issue_tactical_command(TacticalCommand::OrderSquadObjective(CapturePointId::B));
            let start = match self {
                Self::Reinforce => 4440,
                Self::Crossfire => 5656,
                Self::Ridge => 56 * 60,
                Self::NorthWall => 2440,
                _ => 2160,
            };
            for _ in 0..start {
                sim.step(PilotInput::default(), FIXED_DT);
            }
            return;
        }
        if matches!(self, Self::Relief | Self::Breakout) {
            use orbital_rebellion_engine::{
                CapturePointId::{A, C},
                TacticalCommand::OrderSquadObjective,
            };
            // Hold the home objective for half a minute, then cross the mill.
            let (home, target, approach) = match self {
                Self::Relief => (C, A, 180),
                _ => (A, C, 120),
            };
            for (zone, ticks) in [(home, 1800), (target, approach)] {
                sim.issue_tactical_command(OrderSquadObjective(zone));
                for _ in 0..ticks {
                    sim.step(PilotInput::default(), FIXED_DT);
                }
            }
            return;
        }
        if matches!(self, Self::Clash) {
            use orbital_rebellion_engine::{CapturePointId, TacticalCommand};
            // On the second assault the Vanguard approaches the bridge.
            // Send the Militia east through the same lane and film the crossing.
            for _ in 0..850 {
                sim.step(PilotInput::default(), FIXED_DT);
            }
            sim.issue_tactical_command(TacticalCommand::OrderSquadObjective(CapturePointId::C));
            for _ in 0..12 {
                sim.step(PilotInput::default(), FIXED_DT);
            }
            return;
        }
        if matches!(
            self,
            Self::Fireteams
                | Self::Intercept
                | Self::Support
                | Self::Escort
                | Self::Lanes
                | Self::Clearance
                | Self::Wing
        ) {
            use orbital_rebellion_engine::{CapturePointId, TacticalCommand};
            let (point, approach) = match self {
                Self::Clearance => (CapturePointId::C, 510),
                Self::Wing => (CapturePointId::C, 570),
                Self::Support | Self::Escort | Self::Lanes => (CapturePointId::B, 0),
                Self::Intercept => (CapturePointId::B, 153),
                _ => (CapturePointId::B, 200),
            };
            sim.issue_tactical_command(TacticalCommand::OrderSquadObjective(point));
            for _ in 0..approach {
                sim.step(PilotInput::default(), FIXED_DT);
            }
            return;
        }
        if matches!(self, Self::Detour) {
            for _ in 0..180 {
                sim.step(PilotInput::default(), FIXED_DT);
            }
            return;
        }
        let (pos, pitch) = match self {
            Self::Machinery(_) => (vec3(0., 0.26, -2.58), -0.04),
            Self::Paving => (vec3(-3.95, 0.065, 9.85), -0.09),
            Self::Gaslight => (vec3(-5.05, 0.065, 16.65), -0.04),
            Self::SilverStreet => (vec3(-10.48, 0.065, 16.48), -0.07),
            Self::Porcelain => (vec3(-10.48, 0.065, 8.46), -0.16),
            Self::Lamplight => (vec3(-8.25, 0.06, 14.34), -0.2),
            Self::BlueHour | Self::Pivot => (vec3(-7.55, 0.06, 15.65), -0.04),
            Self::Brace => (vec3(-7.55, 0.06, 11.95), -0.08),
            Self::Timber | Self::Ironwall => (vec3(9., 0.055, 18.), 0.),
            Self::Crossing => (vec3(-36., 0.1, 14.), 0.),
            Self::Undertow => (vec3(-36., 0.1, -8.35), 0.),
            Self::Brick | Self::Smokestack => (vec3(9.7, 0.25, -1.3), 0.),
            Self::Crush => (vec3(-9.20, 0.055, 7.73), -0.16),
            Self::Splinter => {
                // Aim the third-person shoulder camera through the lower box.
                let target = vec3(9.6, 0.48, -0.9);
                let ft = sim.frame_tuning();
                let pos = vec3(target.x - ft.chase_offset_right, 0.055, 4.7);
                let pitch = (target.y - pos.y - ft.chase_offset_up).atan2(pos.z - target.z);
                (pos, pitch)
            }
            _ => return,
        };
        let heavy = matches!(
            self,
            Self::Timber
                | Self::Brick
                | Self::Ironwall
                | Self::Crossing
                | Self::Undertow
                | Self::Smokestack
        );
        let kind = if let Self::Machinery(kind) = self {
            kind
        } else if matches!(self, Self::Porcelain) || self.west_lane() {
            FrameModelKind::Vanguard
        } else if heavy {
            FrameModelKind::IronwallSapper
        } else {
            FrameModelKind::Minuteman
        };
        let id = sim
            .frames()
            .iter()
            .find(|f| f.kind == kind)
            .unwrap_or(&sim.frames()[0])
            .id;
        let loadout = ChassisLoadout::standard(kind, sim.frame_variants());
        sim.apply_chassis_loadout(id, &loadout)
            .expect("Showcase Chassis");
        sim.set_frame_pose(id, pos, 0.);
        sim.set_pilot_pose(
            pos + if heavy {
                vec3(2.3, 0.06, 0.)
            } else {
                vec3(0., 0.06, 2.)
            },
            0.,
            pitch,
        );
        sim.step(
            PilotInput {
                interact: true,
                ..Default::default()
            },
            FIXED_DT,
        );
        assert_eq!(
            sim.snapshot().active_frame_id,
            Some(id),
            "Shot failed to board"
        );
        let yaw = if matches!(self, Self::Machinery(_)) {
            std::f32::consts::PI
        } else {
            0.
        };
        sim.sync_pilot_pose_keep_state(pos, yaw, pitch);
        for _ in 0..26 {
            sim.step(PilotInput::default(), FIXED_DT);
        }
    }

    pub fn with_ui(self) -> bool {
        matches!(
            self,
            Self::Deck
                | Self::Yard
                | Self::Rehearsal
                | Self::Operation
                | Self::Partner
                | Self::Vector { hud: true }
                | Self::Support
        )
    }
    pub fn pilot_view(self) -> bool {
        matches!(
            self,
            Self::Operation
                | Self::Partner
                | Self::Slide
                | Self::WallRun
                | Self::Mantle
                | Self::Grapple
                | Self::Volley
                | Self::Reload
        )
    }
    pub fn practice(
        self,
        state: &mut crate::AppState,
        paths: &crate::AssetPaths,
    ) -> Result<(), String> {
        use crate::practice;
        if matches!(self, Self::Operation) {
            return crate::millrace::open(state, paths);
        }
        if matches!(self, Self::Machinery(_)) {
            state.hangar_ui_open = false;
        }
        if matches!(self, Self::Deck | Self::Rehearsal) {
            return practice::open(state, paths);
        }
        if let Some(order) = self.maneuver_order() {
            practice::deploy(state, paths, order, false)?;
            self.stage_maneuver(&mut state.sim);
            return Ok(());
        }
        if !matches!(
            self,
            Self::Yard | Self::Hammer | Self::Duel | Self::Dive | Self::GuardStrike | Self::Belt(_)
        ) {
            return Ok(());
        }
        let mut order = practice::Sortie::from_deck(&state.deployment);
        if matches!(self, Self::GuardStrike | Self::Dive) {
            order.kind = FrameModelKind::Aegis;
        }
        if let Self::Belt(kind) = self {
            order.kind = kind;
        }
        practice::deploy(state, paths, order, false)?;
        self.place_sparring_frames(&mut state.sim);
        Ok(())
    }

    fn maneuver_order(self) -> Option<crate::practice::Sortie> {
        let (kind, sector) = match self {
            Self::Ascent { .. } => (FrameModelKind::IronwallSapper, ActiveSector::Courtyard),
            Self::Flank { .. } => (FrameModelKind::Spectre, ActiveSector::CoastalStarFort),
            Self::Skyline => (FrameModelKind::Spectre, ActiveSector::ConcordValley),
            Self::Vector { .. } => (FrameModelKind::Vanguard, ActiveSector::ConcordValley),
            _ => return None,
        };
        Some(crate::practice::Sortie {
            kind,
            sector,
            yard: false,
            aboard: true,
        })
    }

    // Set the start marks once. The ramp climb, flight and touchdown
    // come entirely from the same PilotInput sequence used in the test.
    fn stage_maneuver(self, sim: &mut HeadlessSimulation) {
        let start = match self {
            Self::Ascent { .. } => vec3(14.68, 0.08, 6.15),
            Self::Flank { .. } => vec3(16.9, 0.08, 17.95),
            // Start clear of the carrier wing, facing west down the valley.
            Self::Skyline => vec3(75., 0.25, 14.),
            Self::Vector { .. } => vec3(22., 0.25, 5.6),
            _ => return,
        };
        let id = sim.active_frame().unwrap().id;
        let yaw = if matches!(self, Self::Skyline | Self::Vector { .. }) {
            std::f32::consts::FRAC_PI_2
        } else {
            0.
        };
        sim.set_frame_pose(id, start, yaw);
        sim.sync_pilot_pose_keep_state(start, yaw, -0.08);
        // Let the front rank pass the camera before the Vanguard moves.
        let settle = if matches!(self, Self::Vector { .. }) {
            255
        } else {
            16
        };
        for _ in 0..settle {
            sim.step(PilotInput::default(), FIXED_DT);
        }
    }

    pub(crate) fn place_sparring_frames(self, sim: &mut HeadlessSimulation) {
        if matches!(
            self,
            Self::Duel | Self::GuardStrike | Self::Dive | Self::Belt(_)
        ) {
            let (p, yaw) = if matches!(self, Self::Dive) {
                (vec3(0., 0.07, -4.9), 0.)
            } else {
                (vec3(-4.35, 0.06, 4.5), std::f32::consts::PI)
            };
            let id = sim.active_frame().unwrap().id;
            sim.set_frame_pose(id, p, yaw);
            sim.sync_pilot_pose_keep_state(p, yaw, 0.);
            if !matches!(self, Self::Dive) {
                let target = sim.frames().into_iter().find(|f| f.id != id).unwrap();
                let mut pos = target.position.with_x(p.x);
                if matches!(self, Self::Belt(_)) {
                    pos.z = p.z + 3.89;
                }
                sim.set_frame_pose(target.id, pos, 0.);
            }
        }
        for _ in 0..16 {
            sim.step(PilotInput::default(), FIXED_DT);
        }
    }

    // These nine-second battles have authored cut and input frames. Stopping
    // early for a screenshot must not move the last camera to an earlier tick.
    pub fn camera_progress(self, frame: u64, duration: u64) -> f32 {
        let last = match self {
            Self::Fireteams
            | Self::Intercept
            | Self::Overwatch
            | Self::Clash
            | Self::Support
            | Self::Escort
            | Self::Lanes
            | Self::Clearance
            | Self::Wing
            | Self::Relief
            | Self::Breakout
            | Self::Reserve
            | Self::NorthWall
            | Self::Ridge
            | Self::Reinforce
            | Self::Crossfire
            | Self::Partner
            | Self::Skyline
            | Self::Vector { .. } => 539,
            _ => duration.saturating_sub(1).max(1),
        };
        frame.min(last) as f32 / last as f32
    }

    pub fn elapsed(self, frame: u64) -> f32 {
        self.tick(frame as f32) * FIXED_DT
    }

    // Spend two output frames per tick on the belt handoff and short
    // traversal contacts. The simulation itself always runs at 60 Hz.
    pub fn tick(self, frame: f32) -> f32 {
        let extra = |start: f32, end: f32| (frame - start).clamp(0., end - start) * 0.5;
        frame
            - match self {
                Self::Belt(_) => extra(12., 60.) + extra(180., 232.),
                Self::Overwatch => extra(20., 140.) + extra(212., 476.),
                Self::Slide => extra(20., 80.),
                Self::WallRun => extra(2., 98.),
                Self::Mantle => extra(12., 124.),
                Self::Grapple => extra(8., 104.),
                Self::Undertow => extra(22., 118.),
                Self::Pivot => extra(34., 190.),
                Self::Reload => extra(8., 80.),
                Self::Machinery(_)
                | Self::Brace
                | Self::Volley
                | Self::SilverStreet
                | Self::Porcelain
                | Self::Stormfront
                | Self::Broadside
                | Self::Lamplight
                | Self::BlueHour => frame * 0.5,
                Self::Gaslight => frame * 0.25,
                Self::Millrace | Self::Timberline => frame * 0.42,
                _ => 0.,
            }
    }

    pub fn melee(self, frame: u64) -> (bool, bool) {
        match self {
            Self::Yard | Self::Hammer => ((12..69).contains(&frame), matches!(frame, 12 | 126)),
            Self::Rehearsal => (false, matches!(frame, 22 | 76)),
            Self::Duel => (false, matches!(frame, 13 | 39 | 73)),
            Self::Belt(_) => (
                false,
                matches!(self.tick(frame as f32) as u64, 12 | 58 | 90),
            ),
            Self::GuardStrike => (false, matches!(frame, 31 | 67)),
            Self::Dive => (false, frame == 34),
            _ => (false, false),
        }
    }

    pub fn input(self, frame: u64) -> PilotInput {
        let tick = self.tick(frame as f32) as u64;
        match self {
            Self::Stormfront | Self::Broadside => PilotInput {
                move_forward: if tick < 28 || (155..170).contains(&tick) {
                    1.
                } else {
                    0.
                },
                sprint: tick == 155,
                fire: matches!(tick, 16 | 75 | 130 | 184 | 237),
                ..Default::default()
            },
            Self::BlueHour => PilotInput {
                move_forward: if (9..73).contains(&tick) { 1. } else { 0. },
                jump: tick == 21,
                sprint: tick == 32,
                ..Default::default()
            },
            Self::Undertow => PilotInput {
                move_forward: if tick < 79 { 1. } else { 0. },
                jump: tick == 24,
                sprint: tick == 37,
                ..Default::default()
            },
            Self::Gaslight | Self::SilverStreet | Self::Lamplight => PilotInput {
                move_forward: 1.,
                ..Default::default()
            },
            Self::Porcelain => PilotInput {
                look_delta_x: pan(tick, 7., 47., -89.),
                ..Default::default()
            },
            Self::Machinery(_) => PilotInput {
                move_forward: if (4..46).contains(&tick) { 1. } else { 0. },
                look_delta_x: pan(tick, 37., 65., 113.),
                ..Default::default()
            },
            Self::Volley => PilotInput {
                fire: (8..27).contains(&tick) || (47..66).contains(&tick),
                look_delta_x: pan(tick, 25., 46., 300.),
                look_delta_y: pan(tick, 25., 46., -68.),
                ..Default::default()
            },
            Self::Pivot => PilotInput {
                move_forward: if (6..32).contains(&tick) || (107..124).contains(&tick) {
                    1.
                } else {
                    0.
                },
                look_delta_x: pan(tick, 48., 96., -714.),
                ..Default::default()
            },
            Self::Brace => PilotInput {
                look_delta_x: pan(tick, 3., 35., -74.),
                fire: tick == 29,
                ..Default::default()
            },
            Self::Reload => PilotInput {
                move_right: match tick {
                    4..35 => 1.,
                    54..85 => -1.,
                    _ => 0.,
                },
                move_forward: if (84..139).contains(&tick) { 1. } else { 0. },
                look_delta_x: pan(tick, 4., 35., -94.) + pan(tick, 54., 85., 94.),
                fire: (10..29).contains(&tick) || tick == 151,
                reload: tick == 39,
                ..Default::default()
            },
            Self::Slide => PilotInput {
                move_forward: if tick < 76 { 1. } else { 0. },
                sprint: tick < 20,
                crouch: (20..58).contains(&tick),
                look_delta_x: pan(tick, 48., 86., -365.),
                ..Default::default()
            },
            Self::WallRun => PilotInput {
                move_forward: 1.,
                sprint: true,
                jump: matches!(tick, 0 | 26),
                look_delta_y: pan(tick, 27., 64., 67.) - pan(tick, 64., 92., 104.),
                ..Default::default()
            },
            Self::Mantle => PilotInput {
                move_forward: if tick < 55 { 1. } else { 0. },
                jump: matches!(tick, 0 | 18),
                look_delta_y: pan(tick, 6., 24., 79.) - pan(tick, 41., 76., 154.),
                look_delta_x: pan(tick, 41., 82., 963.),
                ..Default::default()
            },
            Self::Grapple => PilotInput {
                grapple: tick == 10,
                look_delta_y: pan(tick, 24., 59., 499.),
                look_delta_x: pan(tick, 24., 65., 1096.),
                ..Default::default()
            },
            Self::Skyline => {
                // Accelerate past the carrier, climb, hover over the creek
                // approach, then turn back to descend into the mill yard.
                let boost = matches!(frame, 12..258 | 399..473);
                PilotInput {
                    move_forward: if boost { 1. } else { 0. },
                    sprint: boost,
                    jump: (68..195).contains(&frame),
                    look_delta_x: pan(frame, 254., 388., 1225.),
                    crouch: (353..519).contains(&frame),
                    ..Default::default()
                }
            }
            Self::Vector { .. } => PilotInput {
                // Keep the sights on the mill through the sidestep and retreat.
                // Reverse the first hop in midair, then climb and dive on the next two.
                move_right: match frame {
                    24..76 | 150..172 | 278 | 440..475 => 1.,
                    172 | 329..366 | 398 => -1.,
                    _ => 0.,
                },
                move_forward: match frame {
                    121 => -1.,
                    300..329 | 398 => 1.,
                    _ => 0.,
                },
                sprint: matches!(frame, 24 | 121 | 172 | 278 | 398),
                jump: matches!(frame, 150 | 257 | 278 | 375),
                crouch: frame == 398,
                shield_block: (98..149).contains(&frame),
                fire: matches!(
                    frame,
                    12 | 53 | 88 | 192 | 216 | 249 | 309 | 355 | 418 | 459 | 501
                ),
                ..Default::default()
            },
            Self::Ascent { .. } => PilotInput {
                move_forward: if matches!(frame, 4..=147 | 176..=234) {
                    1.
                } else {
                    0.
                },
                look_delta_x: pan(frame, 142., 173., -686.) + pan(frame, 195., 249., -516.),
                shield_block: (143..181).contains(&frame),
                jump: frame == 166,
                sprint: frame == 178,
                ..Default::default()
            },
            Self::Flank { .. } => PilotInput {
                // Release forward to drive the air dash along the sights, toward the quay.
                move_forward: if (5..174).contains(&frame) && frame != 112 {
                    1.
                } else {
                    0.
                },
                look_delta_y: pan(frame, 91., 112., 97.) - pan(frame, 114., 134., 97.),
                move_right: if (174..212).contains(&frame) { 1. } else { 0. },
                jump: frame == 75,
                sprint: matches!(frame, 31 | 112),
                look_delta_x: pan(frame, 68., 108., -650.) + pan(frame, 172., 213., -440.),
                fire: matches!(frame, 218 | 231),
                ..Default::default()
            },
            Self::Timber | Self::Brick | Self::Ironwall | Self::Crossing | Self::Smokestack => {
                let (start, dash, stop) = match self {
                    Self::Timber | Self::Ironwall => (23, 48, 136),
                    Self::Crossing => (3, 65, 208),
                    _ => (0, 76, 169),
                };
                PilotInput {
                    move_forward: if (start..stop).contains(&frame) {
                        1.
                    } else {
                        0.
                    },
                    sprint: frame == dash,
                    ..Default::default()
                }
            }
            Self::Yard | Self::Hammer => PilotInput {
                move_forward: if (87..210).contains(&frame) { 1. } else { 0. },
                sprint: frame == 126,
                ..Default::default()
            },
            Self::Rehearsal => PilotInput {
                interact: frame == 152,
                ..Default::default()
            },
            Self::GuardStrike => PilotInput {
                shield_block: frame < 51,
                ..Default::default()
            },
            Self::Dive => PilotInput {
                jump: frame == 19,
                move_forward: if (10..65).contains(&frame) { 1. } else { 0. },
                ..Default::default()
            },
            Self::Action => PilotInput {
                move_forward: if frame < 104 { 0.56 } else { 0. },
                look_delta_x: if frame < 30 { 9. } else { 0. },
                fire: matches!(frame, 40 | 95 | 152 | 207 | 262),
                ..Default::default()
            },
            Self::Crush if frame < 75 => PilotInput {
                move_forward: 1.,
                ..Default::default()
            },
            Self::Splinter if frame == 55 => PilotInput {
                fire: true,
                ..Default::default()
            },
            _ => PilotInput::default(),
        }
    }

    pub fn camera(
        self,
        u: f32,
        sim: &HeadlessSimulation,
        active: Option<FrameSnapshot>,
        default: CameraView,
    ) -> CameraView {
        let t = u * (0.78 + 0.22 * u * (3. - 2. * u));
        match self {
            Self::Deck
            | Self::Yard
            | Self::Rehearsal
            | Self::Operation
            | Self::Partner
            | Self::Grip(_)
            | Self::Volley
            | Self::Reload
            | Self::Slide
            | Self::WallRun
            | Self::Mantle
            | Self::Grapple
            | Self::Vector { hud: true } => default,
            Self::Overwatch => overwatch::camera(u, sim).unwrap_or(default),
            Self::Skyline => {
                let Some(f) = active else { return default };
                // Follow the actual climb. Rise above the shoulders for the
                // turn, revealing the bridge, then the mill on the way down.
                let high = ease(f.position.y, 0., 33.);
                let back = vec3(f.yaw.sin(), 0., f.yaw.cos());
                let right = Vec3::Y.cross(back);
                let sweep = 1. - 2. * ease(u, 0.49, 0.76);
                let eye = f.position + back * (9.5 + 3. * high) - right * (4. * sweep)
                    + Vec3::Y * (5.3 + 15. * high);
                let focus = f.position + Vec3::Y * 3.6 + right * (2.4 * sweep) - back * 2.;
                look(eye, focus)
            }
            Self::Vector { hud: false } => {
                let Some(f) = active else { return default };
                // Track across the road more slowly than the Vanguard so its
                // sideways bursts read against the fixed gates of the mill.
                let p = f.position;
                let flank = ease(u, 0.06, 0.21) - ease(u, 0.26, 0.42);
                let sweep = ease(u, 0.43, 0.69);
                let finish = ease(u, 0.78, 1.);
                let angle = 0.29 + 1.25 * flank - 0.85 * sweep - 1.35 * finish;
                let radius = 8.6 + 2. * sweep - 4. * finish;
                let center = vec3(p.x, p.y, p.z * 0.40).lerp(vec3(24.8, p.y, p.z), flank);
                let eye = center
                    + vec3(
                        radius * angle.cos(),
                        4.6 - 0.48 * p.y - 2.5 * flank + 4.7 * sweep - 6.6 * finish,
                        -radius * angle.sin(),
                    );
                look(eye, center + vec3(-0.7, 3.5 - 0.23 * p.y, 0.))
            }
            Self::Ascent { follow: true } | Self::Flank { follow: true } => {
                let Some(f) = active else { return default };
                // The same inputs and audio cues as the wide shots, this time
                // tracking each engine from ignition to the landing.
                let heavy = matches!(self, Self::Ascent { .. });
                let n = u * 263.;
                let open = if heavy {
                    ease(n, 49., 172.)
                } else {
                    ease(n, 9., 103.)
                };
                let drift = if heavy { -0.47 } else { 0.31 };
                let angle = f.yaw + drift * (0.85 - 1.39 * u) + drift * ease(n, 152., 241.);
                let back = vec3(angle.sin(), 0., angle.cos());
                let height = if heavy { 5.32 } else { 4.98 };
                // Keep both wing nacelles in view on the first frame.
                let tail = if heavy { 3.21 } else { 4.56 };
                let eye = f.position
                    + back * (tail + (7.0 - tail) * open)
                    + Vec3::Y * (height + 0.66 - open * 1.73);
                look(eye, f.position + Vec3::Y * (height - 1.65 * open))
            }
            Self::Ascent { .. } => {
                let Some(f) = active else { return default };
                let p = f.position;
                let n = 263. * u;
                if n < 166. {
                    // Pull off the first planted boot and rise above the
                    // streetlamp as the shield comes around on the balcony.
                    let open = ease(n, 10., 74.);
                    let turn = ease(n, 97., 184.);
                    let eye = p + vec3(
                        -3.77 - 3.4 * open,
                        1.22 + 2.97 * open,
                        -3.09 + 1.68 * open + 3.28 * turn,
                    );
                    look(eye, p + vec3(0., 1.84 + 1.62 * open, -0.61 + 0.61 * turn))
                } else {
                    let drop = ease(n, 170., 251.);
                    // The dolly tracks the horizontal boost. Keep vertical
                    // camera travel smaller than the fall to show its weight.
                    let eye = p.with_y(6.25 - 4.76 * drop)
                        + vec3(-1.94 - 3.82 * drop, 0., 7.13 - 3.21 * drop);
                    look(eye, p + vec3(-0.82 + 0.82 * drop, 3.24, 0.))
                }
            }
            Self::Flank { .. } => {
                let Some(f) = active else { return default };
                let p = f.position;
                let n = 263. * u;
                if n < 112. {
                    let angle = 2.54 - 1.38 * n / 112.;
                    let radius = 6.76 + 0.89 * ease(n, 60., 105.);
                    let eye = p.with_y(1.47 + n * 0.016 + p.y * 0.46)
                        + vec3(radius * angle.sin(), 0., -radius * angle.cos());
                    look(eye, p + vec3(-0.53 * ease(n, 62., 106.), 3.27, -0.69))
                } else {
                    let arc = ease(n, 127., 261.);
                    let angle = -0.46 + 0.91 * arc;
                    let radius = 7.39 - 2.47 * ease(n, 180., 263.);
                    let eye = p.with_y(1.66 + 2.21 * arc + p.y * 0.52)
                        + vec3(radius * angle.sin(), 0., radius * angle.cos());
                    look(eye, p + vec3(-0.72, 3.25 + 1.25 * arc, 0.42 * arc))
                }
            }
            Self::Hammer => {
                let z = active.map_or(2.78, |f| f.position.z);
                if u < 0.598 {
                    let a = 0.89 + u * 0.96;
                    let radius = 9.89 - 2.26 * u;
                    look(
                        vec3(9. - radius * a.sin(), 4.7 - u * 2.45, z - radius * a.cos()),
                        vec3(9., 4.98, z + 1.25),
                    )
                } else {
                    let v = (u - 0.598) / 0.402;
                    look(
                        vec3(5.1 - 3.1 * v, 3.3 + 2.8 * v, 18.55 + v * 0.57),
                        vec3(9., 3.6, z.max(12.7)),
                    )
                }
            }
            Self::Belt(kind) => {
                let side = if kind == FrameModelKind::Minuteman {
                    -1.
                } else {
                    1.
                };
                let tick = self.tick(u * 251.);
                let hip = vec3(-4.35 + side * 1.31, 4.1, 4.44);
                if tick < 33. {
                    let f = tick / 33.;
                    let rise = ((tick - 24.) / 9.).clamp(0., 1.).powi(2);
                    look(
                        hip + vec3(
                            side * (3.26 - 1.21 * f + 0.98 * rise),
                            0.47 - 0.44 * f + 0.42 * rise,
                            1.44 - 1.13 * f,
                        ),
                        hip + vec3(0., 0.51 - 0.32 * f + 0.96 * rise, 0.58 + 0.33 * rise),
                    )
                } else if tick < 148. {
                    let f = (tick - 33.) / 115.;
                    let a = -0.27 + 0.64 * f;
                    look(
                        vec3(-4.35 + side * 6.78 * a.cos(), 3.1 + f, 6.1 + 6.78 * a.sin()),
                        vec3(-4.35, 4.63, 6.1),
                    )
                } else {
                    let t = ((tick - 148.) / 53.).clamp(0., 1.);
                    let f = t * t;
                    look(
                        hip + vec3(side * (2.57 + 2.39 * f), 0.28 + f, -0.72 + 4.1 * t),
                        hip + vec3(-side * 0.87 * f, 0.38 + 0.38 * f, 0.50),
                    )
                }
            }
            Self::Duel | Self::GuardStrike => {
                let side = if matches!(self, Self::Duel) { -1. } else { 1. };
                // Stay inside the lamp post and frame the apex of the swing.
                let height = if matches!(self, Self::Duel) {
                    5.02
                } else {
                    4.23
                };
                let a = -0.41 + 0.82 * t;
                let eye = vec3(
                    -4.35 + side * 7.25 * a.cos(),
                    2.69 + 1.42 * t,
                    6.3 + 7.25 * a.sin(),
                );
                look(eye, vec3(-4.35, height, 6.3))
            }
            Self::Dive => {
                let f = active.unwrap().position;
                look(
                    vec3(6.4 + 1.2 * t, 3.1 + 2.7 * t, -3.93 - 4.3 * t),
                    f + vec3(0., 3.8, -1.2),
                )
            }
            Self::Timber => {
                let z = active.map_or(9., |f| f.position.z);
                // Lead the raised hammer on the weapon side, then cut to
                // the far side of the building just before the rear impact.
                if u < 0.32 {
                    let r = u / 0.32;
                    look(
                        vec3(13.65, 4.24, 14.39).lerp(vec3(16.45, 2.84, 16.54), r),
                        vec3(9.58, 5.06, z - 0.77),
                    )
                } else {
                    let r = (u - 0.32) / 0.68;
                    look(
                        vec3(12.25, 4.94, 0.58).lerp(vec3(7.18, 4.27, -4.43), r),
                        vec3(9.22, 4.23 - r * 0.57, z.min(7.39) - 0.44),
                    )
                }
            }
            Self::Brick => {
                let z = active.map_or(-10., |f| f.position.z);
                if u < 0.323 {
                    let r = u / 0.323;
                    look(
                        vec3(14.18, 3.64, -4.57).lerp(vec3(14.46, 5.89, -4.61), r),
                        vec3(9.7, 4.89, z - 0.51),
                    )
                } else if u < 0.60 {
                    let r = (u - 0.323) / 0.277;
                    look(
                        vec3(5.42, 3.39, -18.64).lerp(vec3(3.79, 1.86, -22.18), r),
                        vec3(9.34, 3.63 - r * 0.67, z.min(-12.) - 0.24),
                    )
                } else {
                    let r = (u - 0.60) / 0.40;
                    look(
                        vec3(14.41, 1.36, -24.99).lerp(vec3(13.88, 3.28, -27.42), r),
                        vec3(9.72, 3.31 + 1.23 * r, z),
                    )
                }
            }
            Self::Ironwall => {
                let z = active.map_or(8., |f| f.position.z);
                if u < 0.275 {
                    let v = u / 0.275;
                    look(
                        vec3(18.43, 2.24, 14.86).lerp(vec3(17.59, 3.24, 17.35), v),
                        vec3(9., 4.31, z - 1.12),
                    )
                } else {
                    let v = (u - 0.275) / 0.725;
                    look(
                        vec3(4.16, 3.88, -4.4).lerp(vec3(6.46, 2.22, -4.29), v),
                        vec3(9., 4.65 - 0.79 * v, z.min(8.28)),
                    )
                }
            }
            Self::Crossing => {
                let z = active.map_or(6., |f| f.position.z);
                if u < 0.31 {
                    let v = u / 0.31;
                    look(
                        vec3(-26.2, 1.68, 12.7).lerp(vec3(-29.45, 3.33, 14.5), v),
                        vec3(-36., 3.71, z - 1.55),
                    )
                } else {
                    let v = (u - 0.31) / 0.69;
                    look(
                        vec3(-35.3, 6.9, -18.8).lerp(vec3(-28.3, 10.32, -18.73), v),
                        vec3(-36., 3.51 - 0.89 * v, z.min(-0.14)),
                    )
                }
            }
            Self::Undertow => {
                let Some(f) = active else { return default };
                // Back away from the covered bridge. Swing around the cannon
                // side during the hop, then watch the rings behind the boots.
                let close = ease(u, 0.08, 0.46);
                let arc = 0.28 + 1.41 * t;
                let radius = 5.95 - 2.04 * close + 0.81 * ease(u, 0.63, 1.);
                let eye = vec3(
                    f.position.x + radius * arc.sin(),
                    0.38 + 2.21 * t,
                    f.position.z - radius * arc.cos(),
                );
                let focus = f.position + vec3(0., 3.48 - 2.68 * close, 0.72 * ease(u, 0.68, 1.));
                look(eye, focus)
            }
            Self::Smokestack => look(
                vec3(19.44, 3.43, -23.4).lerp(vec3(13.45, 3.27, -27.8), t),
                vec3(8., 4.93, -9.).lerp(vec3(9.2, 3.8, -16.), t),
            ),
            Self::River => look(
                vec3(-39.1, 0.77, 25.).lerp(vec3(-34.5, 1.15, 13.3), t),
                vec3(-34., 0.54, 13.7).lerp(vec3(-24., 2.45, 5.6), t),
            ),
            Self::Machinery(kind) => {
                let Some(f) = active else { return default };
                // Match the sweep past the shoulder to a low pass by the
                // Spectre knee. Lift back into the worn shoulder on the last cut.
                let arc = 0.54 * u + 0.46 * ease(u, 0., 1.);
                let (angle, radius, h, eye, side) = match kind {
                    FrameModelKind::IronwallSapper => (
                        -0.13 - 0.27 * arc,
                        3.62 - 0.21 * arc,
                        5.99 - 0.53 * arc,
                        6.63 - 1.89 * arc,
                        -1.,
                    ),
                    FrameModelKind::Vanguard => (
                        0.08 + 1.89 * arc,
                        3.24 + 0.20 * arc,
                        6.03 - 0.61 * arc,
                        5.12 + 1.48 * arc,
                        1.,
                    ),
                    FrameModelKind::Spectre => (
                        -2.21 + 1.05 * arc,
                        2.86 + 0.19 * arc,
                        2.05 + 0.68 * arc,
                        1.32 + 1.73 * arc,
                        -1.,
                    ),
                    _ => (
                        -0.91 + 0.92 * arc,
                        3.36 - 0.52 * arc,
                        4.65 + 1.01 * arc,
                        4.9 + 1.09 * arc,
                        -1.,
                    ),
                };
                let p = f.position;
                look(
                    p + vec3(radius * angle.sin(), eye, radius * angle.cos()),
                    p + vec3(0.84 * side * angle.sin().abs(), h, 0.19),
                )
            }
            Self::Portrait(i) => {
                // The hanging canvas covers the Militia's left shoulder.
                // Approach from the bare side. Reverse for the Arbalest
                // sight and rise above its housing on the way in.
                let kind = FrameModelKind::ROSTER_ALL[i];
                let side = match kind {
                    FrameModelKind::RangerCourier
                    | FrameModelKind::Vanguard
                    | FrameModelKind::Arbalest => 1.,
                    _ => -1.,
                };
                let arc = 0.62 * u + 0.38 * ease(u, 0., 1.);
                let angle = side * (0.75 - 0.48 * arc);
                let radius = 3.69 - 0.32 * arc;
                let height = if kind == FrameModelKind::Arbalest {
                    5.76
                } else {
                    5.29
                };
                look(
                    vec3(
                        radius * angle.sin(),
                        height + 0.76 * arc,
                        radius * angle.cos(),
                    ),
                    vec3(0.17 * side, 5.61 + 0.11 * arc, 0.02),
                )
            }
            Self::Hangar(i) => {
                let direction = if i.is_multiple_of(2) { 1. } else { -1. };
                let angle = direction * (-0.59 + 0.87 * t);
                let radius = 7.42 - 0.96 * t;
                look(
                    vec3(angle.sin() * radius, 2.08 + 1.71 * t, angle.cos() * radius),
                    vec3(0., 3.32 + 0.33 * t, 0.),
                )
            }
            Self::Street => look(
                vec3(2.62, 1.23, 11.48).lerp(vec3(4.32, 1.95, 5.30), t),
                vec3(4.6, 3.54, -4.6).lerp(vec3(-1.4, 4.1, -11.), t),
            ),
            Self::Harbor => look(
                vec3(5.2, 3.7, -10.2).lerp(vec3(5.2, 10.3, -25.), t),
                vec3(-2., 2.5, -27.).lerp(vec3(-10., 4., -70.), t),
            ),
            Self::Bridge => look(
                vec3(-57., 6.5, 18.).lerp(vec3(-54., 3.1, 4.5), t),
                vec3(-37., 4.4, 0.).lerp(vec3(-43., 3.8, 0.), t),
            ),
            Self::Paving => {
                // Crane from wet flagstones up the Minuteman's right shoulder,
                // keeping the belfry between the two Frames.
                let rise = ease(u, 0.03, 0.98);
                look(
                    vec3(-0.38 - 1.03 * t, 0.34 + 4.56 * rise, 16.72 - 2.58 * t),
                    vec3(0.06, -1.65 + 5.51 * rise, -0.6 - 7.4 * t),
                )
            }
            // Pass the moored skiff on the north side of the covered bridge.
            Self::Creek => look(
                vec3(-37.4, 0.38, -20.6).lerp(vec3(-34.65, 1.24, -15.85), t),
                vec3(-37.72, 1.32, -6.7).lerp(vec3(-35.93, 2.53, -4.26), t),
            ),
            // Clear the sea wall, framing the schooner against the lighthouse.
            Self::Atlantic => look(
                vec3(-30.6, 2.43, -46.8).lerp(vec3(-23.7, 7.35, -56.4), t),
                vec3(-36.55, 5.62, -91.).lerp(vec3(-31.32, 4.63, -89.), t),
            ),
            Self::Parapet => {
                // Cross the wet terrace west of the north parapet. Keep the
                // beacon and sails in view as their reflections reach the sea.
                let lift = ease(u, 0.11, 0.96);
                look(
                    vec3(-23.1 - 5.5 * t, 0.94 + 4.44 * lift, -30.4 - 18.35 * t),
                    vec3(-34.8, 1.5 + 2.6 * lift, -90.),
                )
            }
            Self::Gaslight => {
                // Track from the open side of the street, clear of the west
                // autocannon, and descend to follow the planted sole.
                let Some(f) = active else { return default };
                let drop = ease(u, 0.22, 0.88);
                look(
                    vec3(1.62 - 0.32 * t, 3.22 - 2.58 * drop, 6.75 - 2.12 * t),
                    vec3(
                        f.position.x,
                        2.64 - 0.24 * drop,
                        f.position.z - 1.13 + 1.86 * t,
                    ),
                )
            }
            Self::Crossfire => {
                // Follow the west rifleman back to cover and travel along
                // the sheltered side of the wall to the east firing lane.
                let n = 539. * u;
                let west = ease(n, 0., 35.) - ease(n, 45., 106.);
                let traverse = ease(n, 90., 435.);
                let east = ease(n, 465., 526.);
                let center = vec3(
                    -6.2 - 6. * west + 10.6 * traverse + 6.6 * east,
                    1.,
                    -14.8 + 1.5 * (west + east),
                );
                let eye = center
                    + vec3(
                        -4.4 + 8.8 * traverse,
                        1.2 + 6.4 * traverse * (1. - traverse),
                        -4.65,
                    );
                look(eye, center)
            }
            Self::Reinforce => {
                // Let the west guard run past us on the crest, then rise to
                // show the second line forming behind the Carrier patrol.
                let n = 539. * u;
                let crest = (n / 90.).min(1.);
                let descent = ((n - 90.) / 318.).clamp(0., 1.);
                let arrival = ease(n, 341., 502.);
                let center = vec3(
                    29.7 + 10.9 * crest + 14. * descent + 1.3 * arrival,
                    1.2 - 0.6 * crest + ease(n, 93., 194.) - 0.6 * ease(n, 252., 359.),
                    -52. + 36.5 * descent + arrival,
                );
                // Swing behind the runners before the tree at the wreck.
                let swing = ease(n, 207., 394.);
                let angle = 1.05 - 2.3 * ease(n, 0., 172.) + 1.62 * swing - 0.3 * arrival;
                let eye = center
                    + vec3(
                        6.4 * angle.sin(),
                        1.5 + 2.4 * swing - arrival,
                        -6.4 * angle.cos(),
                    );
                look(eye, center)
            }
            Self::Ridge => {
                // Follow the patrol along the crest, then arc round the line
                // as it turns downhill toward the Crashed Carrier.
                let n = u * 539.;
                let crest = (n / 134.).min(1.);
                let descent = ((n - 134.) / 381.).clamp(0., 1.);
                let center = vec3(
                    19.5 + 16.5 * crest + 20.8 * descent,
                    1.35 - 0.35 * descent,
                    -54.5 + 41.8 * descent,
                );
                let angle = 0.82 + 0.36 * ease(n, 0., 185.) + 0.65 * ease(n, 355., 530.);
                let eye = center
                    + vec3(
                        6.6 * angle.sin(),
                        1.2 + 1.6 * ease(n, 300., 510.),
                        -6.6 * angle.cos(),
                    );
                look(eye, center)
            }
            Self::NorthWall => {
                // Start ahead of the Militia at the creek and follow the
                // line to the north wall, leaving room to see the corner.
                let n = u * 539.;
                let run = ((n - 23.) / 233.).clamp(0., 1.);
                let bend = ease(n, 228., 364.);
                let post = ease(n, 337., 529.);
                let center = vec3(-38. + 28.5 * run - post, 1., -25.6 + 2.3 * run + 8.4 * bend);
                let eye = center
                    + vec3(
                        5. - 7. * ease(n, 8., 173.) - 4. * bend + 2. * post,
                        2.2 - 1.5 * ease(n, 0., 126.) + 1.6 * bend - post,
                        -6.8 + 1.5 * run + 2.9 * bend - 0.8 * post,
                    );
                look(eye, center)
            }
            Self::Reserve => {
                // Round the Carrier with the Arbalest, then look over its
                // shoulder as it takes up a firing position at the Mill.
                let n = u * 539.;
                let turn = ease(n, 0., 107.);
                let lane = ((n - 80.) / 228.).clamp(0., 1.);
                let aim = ease(n, 268., 435.);
                // Swing ahead of the barrel while the tree line is close.
                let angle = 0.58 - 1.87 * ease(n, 0., 92.) + 1.03 * ease(n, 104., 183.);
                let side = ease(n, 141., 183.);
                let sweep = ease(n, 369., 569.);
                let focus = vec3(
                    62. - 7. * turn - 37.5 * lane - 5. * aim - 4. * sweep,
                    3.3 - 0.8 * aim,
                    -3. - 11. * turn + 8. * ease(n, 196., 332.) + 1.7 * aim + 2. * sweep,
                );
                let eye = focus
                    + vec3(
                        10.7 * angle.sin() * (1. - side)
                            + side * (-4. + 16. * ease(n, 140., 348.) + 5. * sweep),
                        2. - 1.5 * turn + 3. * ease(n, 183., 336.) - 1.4 * sweep,
                        -10.7 * angle.cos() * (1. - side)
                            + side * (-11.5 + 6.8 * ease(n, 216., 405.) - 1.5 * sweep),
                    );
                look(eye, focus)
            }
            Self::Breakout => {
                // Track the Minuteman from the covered bridge. Back away
                // for the jump and slide between the mill walls on landing.
                let n = u * 539.;
                let draw = ease(n, 0., 130.);
                let rush = ease(n, 220., 311.);
                let leap = ease(n, 280., 319.) - ease(n, 332., 369.);
                let exit = ((n - 350.) / 189.).clamp(0., 1.);
                let center = vec3(
                    -36. + 8. * draw + 16.5 * rush + 24. * exit,
                    3. + 2.6 * leap,
                    8. - 3.5 * rush + 2.6 * exit,
                );
                let eye = center
                    + vec3(
                        -4. + 3. * draw - 8. * ease(n, 240., 345.),
                        4.5 - 0.5 * draw + 2.5 * leap,
                        10. + draw - 7. * rush - 2.5 * exit,
                    );
                look(eye, center)
            }
            Self::Relief => {
                // Run beside the column and turn in behind it at the mill.
                let focus = vec3(52. - 53. * u, 2.5, 13. - 5.5 * ease(u, 0.1, 0.63));
                let swing = ease(u, 0.52, 0.79);
                let offset = vec3(
                    -4. + 9. * t + 7. * swing,
                    1. + 5. * t,
                    10. + 2. * t - 9.5 * swing,
                );
                look(focus + offset, focus)
            }
            Self::Wing => {
                // Drift down the outer file as the Militia close on the wreck.
                let eye = vec3(65.5 - 7.5 * t, 4.6 - 2.35 * t, 18.5 - 1.2 * t);
                look(eye, vec3(54. - 7. * t, 1.35, 10.5 + 1.2 * t))
            }
            Self::Clearance => {
                // Slide along the east side of the carrier. Rise to keep the
                // two pairs of boots in view as the Aegis flanks and returns.
                let n = u * 539.;
                let flank = ease(n, 95., 231.) - ease(n, 284., 423.);
                let eye = vec3(69.25 - t, 7.0 + flank, 5.0 * flank);
                let focus = vec3(61.8, 2.8, 0.2 + 3.1 * flank);
                look(eye, focus)
            }
            Self::Lanes => {
                // Dolly along the outside of the Crashed Carrier wing. Let
                // individual riflemen change lanes without pulling the camera.
                let n = u * 539.;
                let bend = ease(n, 340., 539.);
                let focus = vec3(69.25 - 0.082 * n, 1.1, 13.35 - 6.25 * bend);
                let eye = focus + vec3(2.8 + 2.2 * bend, 2.5 + 1.3 * t, 5.3);
                look(eye, focus)
            }
            Self::Escort => {
                let Some((_, _, _, p)) = sim
                    .bot_frames_snapshot()
                    .into_iter()
                    .find(|b| b.2 == FrameModelKind::Vanguard)
                else {
                    return default;
                };
                // Track the shield side above the riflemen, then let the
                // Vanguard pull ahead. Rise clear of the following Aegis.
                let n = u * 539.;
                let run = ease(n, 113., 176.);
                let turn = ease(n, 181., 295.);
                let mill = ease(n, 330., 480.);
                let eye = p
                    + vec3(5.4, 3.5, 6.6)
                    + vec3(6., -0.6, -1.1) * run
                    + vec3(-7., 6.5, 5.5) * turn
                    + vec3(4.6, 2.6, -14.) * mill;
                let focus = p + vec3(1.25 - 3. * turn, 2.65 + 0.7 * run, -0.5 * mill);
                look(eye, focus)
            }
            Self::Support => {
                let bots = sim.bot_frames_snapshot();
                let n = u * 539.;
                let Some(minuteman) = bots
                    .iter()
                    .find(|b| b.2 == FrameModelKind::Minuteman)
                    .map(|b| b.3)
                else {
                    return default;
                };
                if n < 154. {
                    // Include the rifle pair behind the shield as they cross open ground.
                    let t = ease(n, 0., 154.);
                    return look(
                        minuteman + vec3(-9. + 6. * t, 3.6 + 3. * t, 8.),
                        minuteman + vec3(-1., 2.4, 0.),
                    );
                }
                let t = ease(n, 154., 539.);
                // Look past the bridge roof to keep both firing lanes visible.
                let focus = vec3(-12. + 7. * t, 3., 0.);
                look(vec3(-25.5 + 3.5 * t, 15. + 7. * t, -8. + 15. * t), focus)
            }
            Self::Clash => {
                let bots = sim.bot_frames_snapshot();
                let at = |kind| bots.iter().find(|b| b.2 == kind).map(|b| b.3);
                let (Some(militia), Some(crown)) =
                    (at(FrameModelKind::Minuteman), at(FrameModelKind::Vanguard))
                else {
                    return default;
                };
                // Clear the dry-stone wall to see both tool hands from the east.
                // Keep the lens outside the lunge, then pull back as they part.
                let n = u * 539.;
                let draw = ease(n, 52., 112.);
                let center = militia.lerp(crown, 0.5 * draw);
                let focus = center + vec3(0.8 * (1. - draw), 3.7, 0.);
                let eye = vec3(-39.7, 3.5, 11.8)
                    + vec3(14., 3.5, 8.) * ease(n, 4., 91.)
                    + vec3(4., -4., -4.) * ease(n, 87., 153.)
                    + vec3(6.4, -0.5, -5.) * ease(n, 141., 211.)
                    + vec3(-3.5, 1.7, -4.1) * ease(n, 212., 310.)
                    + vec3(1.7, 1.4, 5.5) * ease(n, 300., 397.)
                    + vec3(0., 3., -6.) * ease(n, 385., 465.)
                    + vec3(2.5, 1.4, -2.) * ease(n, 416., 535.);
                look(eye, focus)
            }
            // Follow the Spectre from the carrier flank. Leave some vertical and
            // lateral travel in the picture, then look down its firing lane.
            Self::Intercept => {
                let Some((_, _, _, p)) = sim
                    .bot_frames_snapshot()
                    .into_iter()
                    .find(|(_, _, kind, _)| *kind == FrameModelKind::Spectre)
                else {
                    return default;
                };
                let enter = ease(u, 0., 0.21);
                let reveal = ease(u, 0.18, 0.53);
                let finish = ease(u, 0.54, 1.);
                let angle = 2.64 - 1.98 * enter - 0.86 * reveal + 1.45 * finish;
                let radius = 8.3 + 1.8 * enter + 2.8 * reveal - 5.2 * finish;
                let height =
                    2.8 + 4. * enter + 7.5 * reveal - 10. * finish + 5. * ease(p.y, 3., 17.);
                let eye = vec3(
                    p.x + radius * angle.cos(),
                    p.y * 0.72 + height,
                    p.z * 0.65 - 1.75 + radius * angle.sin(),
                );
                look(eye, p + vec3(-1. - 1.5 * reveal, 3.4, 0.))
            }
            // Four cuts on one continuous 60 Hz skirmish. Only the camera
            // changes. Both forces come from the regular Valley spawners.
            Self::Fireteams => {
                let n = u * 539.;
                if n < 165. {
                    let s = n / 165.;
                    look(
                        vec3(-28.6, 0.82, 14.8).lerp(vec3(-15., 3.7, 12.5), s),
                        vec3(-36., 1.9, 8.).lerp(vec3(-21., 2.2, 6.), s),
                    )
                } else if n < 310. {
                    let s = (n - 165.) / 145.;
                    look(
                        vec3(24., 1.5, -3.).lerp(vec3(14., 1.12, 0.), s),
                        vec3(34., 2.4, -6.).lerp(vec3(23., 2.15, -4.), s),
                    )
                } else if n < 426. {
                    let s = (n - 310.) / 116.;
                    look(
                        vec3(-14., 1.74, -2.8).lerp(vec3(-10.8, 1.32, -1.2), s),
                        vec3(-4., 1.45, 0.9).lerp(vec3(2., 1.73, 1.4), s),
                    )
                } else {
                    let s = (n - 426.) / 113.;
                    look(
                        vec3(-14.7, 6.8, 10.5).lerp(vec3(-9.8, 8.9, 10.6), s),
                        vec3(4., 2.3, -0.7).lerp(vec3(5., 2.1, -1.1), s),
                    )
                }
            }
            // Follow the reflection upriver to the west abutment. Keep the
            // near reeds under the lens and the Militia in the open approach.
            Self::Millrace => look(
                vec3(-37.35, 0.31, 14.47).lerp(vec3(-38.0, 1.31, 11.52), t),
                vec3(-47.5, 0.56, 5.76).lerp(vec3(-51.64, 3.28, 4.95), t),
            ),
            Self::SeaGlass => {
                // Start beyond the northern point of the fort. Climb from
                // the trough into the beam as it passes the mainmast.
                let lift = ease(u, 0.02, 0.98);
                look(
                    vec3(-3.46 - 9.08 * t, -1.36 + 5.28 * lift, -66.58 + 5.74 * t),
                    vec3(-27.62, 5.48, -93.43).lerp(vec3(-32.8, 5.3, -90.), t),
                )
            }
            Self::Stormfront | Self::Broadside => {
                let Some(f) = active else { return default };
                let p = f.position;
                let frame = u * if matches!(self, Self::Broadside) {
                    179.
                } else {
                    527.
                };
                // Keep the action on the same side of the lens axis. The
                // cuts share one continuous Skirmish, including live rounds.
                let (eye, focus) = if matches!(self, Self::Broadside) {
                    (
                        p + vec3(6.6, 1.26, -5.2).lerp(vec3(4.85, 4.04, -5.86), t),
                        p + vec3(1.26, 4.03, -1.87),
                    )
                } else if frame < 179.5 {
                    (
                        p + vec3(3.58, 4.62, 4.86).lerp(vec3(3.25, 5.38, 4.29), frame / 180.),
                        p + vec3(2.31, 4.11, -6.),
                    )
                } else if frame < 303.5 {
                    let Some((_, _, _, target)) = sim
                        .bot_frames_snapshot()
                        .into_iter()
                        .find(|(_, _, kind, _)| *kind == FrameModelKind::Vanguard)
                    else {
                        return default;
                    };
                    (
                        target
                            + vec3(4.45, 2.74, 4.25)
                                .lerp(vec3(2.88, 4.97, 3.82), (frame - 180.) / 124.),
                        target + vec3(0., 4.33, 0.32),
                    )
                } else if frame < 391.5 {
                    (
                        vec3(-0.2, 1.24, 5.5).lerp(vec3(-1.13, 2.51, 2.81), (frame - 304.) / 88.),
                        p + vec3(0., 3.25, -1.75),
                    )
                } else {
                    (
                        p + vec3(3.38, 4.74, 4.51)
                            .lerp(vec3(3.03, 5.45, 3.91), (frame - 392.) / 135.),
                        p + vec3(2.28, 4.18, -5.8),
                    )
                };
                // The operator feels the concussive thump and recovers over
                // several frames, with less kick at the other end of the street.
                let age = [475., 369., 261., 151., 33.]
                    .into_iter()
                    .find(|&at| frame >= at)
                    .map_or(80., |at| frame - at);
                let pulse = (-age * 0.19).exp() * (0.57 * age).sin();
                look(
                    eye + vec3(0.021, -0.078, 0.063) * pulse,
                    focus + Vec3::Y * (0.095 * pulse),
                )
            }
            Self::Lamplight => {
                let Some(f) = active else { return default };
                let eye = vec3(-11.51, 3.28, 3.77).lerp(vec3(-13.45, 1.15, 1.85), t);
                look(eye, f.position + vec3(-0.66, 3.56, 0.))
            }
            Self::BlueHour => {
                let Some(f) = active else { return default };
                // Track the boosters, then let the Vanguard overtake the
                // camera so its landing reads against the reflected windows.
                let eye = vec3(-5.01, 4.36, 19.13).lerp(vec3(-1.79, 1.12, 3.22), t);
                look(
                    eye + Vec3::Y * (0.44 * f.position.y),
                    f.position + vec3(0., 4.28 - 1.45 * t, 0.),
                )
            }
            Self::Pivot => {
                let Some(f) = active else { return default };
                // Stay low against the reflected windows through the turn,
                // then rise for the second stride.
                let rise = ease(u, 0.49, 0.97);
                look(
                    vec3(-5.15 - 4.4 * t, 0.55 + 1.23 * rise, 5.72 - 0.29 * rise),
                    f.position + vec3(-0.6 * rise, 2.65 + 0.55 * rise, 0.),
                )
            }
            Self::Brace => {
                let Some(f) = active else { return default };
                // Look along the handguard as the supporting arm takes the recoil.
                look(
                    f.position + vec3(2.14 - 0.84 * t, 4.61 + 0.67 * t, -2.82 - 0.66 * t),
                    f.position + vec3(0.54, 5.38, -1.46),
                )
            }
            Self::SilverStreet => {
                // Open on the puddle between the two western pickups. As the
                // boot swings forward, tilt past the knee to the chest lamp.
                let Some(f) = active else { return default };
                let rise = ease(u, 0.13, 0.94);
                look(
                    vec3(-4.36 - 1.59 * t, 0.32 + 1.92 * rise, 9.65 - 5.62 * t),
                    f.position + vec3(-0.26, -0.29 + 3.85 * rise, -0.33),
                )
            }
            Self::Porcelain => {
                // Cross the line of the west lantern high on the support
                // side, above the raised barrel and below the maple crown.
                let Some(f) = active else { return default };
                let arc = 0.62 * u + 0.38 * ease(u, 0., 1.);
                let angle = -0.91 + 0.74 * arc;
                let radius = 3.63 - 0.53 * arc;
                look(
                    f.position
                        + vec3(
                            radius * angle.sin(),
                            5.12 + 1.09 * arc,
                            -radius * angle.cos(),
                        ),
                    f.position + vec3(-0.31 + 0.22 * arc, 5.46 + 0.37 * arc, -0.12),
                )
            }
            // Stay inside the south truss, clear of the approaching Infantry.
            // The north lamp emerges behind the post at the western portal.
            Self::Timberline => look(
                vec3(-36.52, 1.12, 3.41).lerp(vec3(-42.84, 2.01, 2.5), t),
                vec3(-50.33, 2.81, 1.43).lerp(vec3(-52.06, 3.47, -1.93), t),
            ),
            Self::FirstLight => {
                // Rise beside the schooner's stern, keeping the beacon in
                // the gap between the rigging and the distant headland.
                let lift = ease(u, 0.07, 0.98);
                look(
                    vec3(-27.0 + 8.73 * t, -2.88 + 8.83 * lift, -68.34 - 5.29 * t),
                    vec3(-30. + 0.34 * t, 1.68 + 6.52 * lift, -90.5),
                )
            }
            Self::Patrol | Self::Guard | Self::Charge => {
                let guard = matches!(self, Self::Guard);
                let Some(squad) = sim.skirmish_snapshot() else {
                    return default;
                };
                let Some(bot) = squad
                    .infantry
                    .iter()
                    .filter(|b| (b.faction == crate::Faction::OrbitalCrown) == guard)
                    .nth(if guard { 11 } else { 0 })
                else {
                    return default;
                };
                // Concord deployments advance along the X axis. Keep the dolly
                // in world space so a navigation turn cannot whip the camera.
                let rel = if guard {
                    vec3(-2.04, 1.02, -0.67).lerp(vec3(-1.45, 1.38, -1.25), t)
                } else if matches!(self, Self::Patrol) {
                    vec3(1.13, 1.56, -0.83).lerp(vec3(2.14, 1.28, -0.62), t)
                } else {
                    vec3(-1.32, 1.18, 1.46).lerp(vec3(-3.8, 1.78, 0.84), t)
                };
                look(
                    bot.position + rel,
                    bot.position
                        + Vec3::Y
                            * if guard {
                                1.1 + 0.26 * t
                            } else if matches!(self, Self::Patrol) {
                                1.36 - 0.27 * t
                            } else {
                                1.12
                            },
                )
            }
            // Start three seconds into the advance. The Crown squad skirts
            // the south wing and turns toward the mill at its western tip.
            Self::Detour => look(
                vec3(45.82, 0.98, 16.52).lerp(vec3(32.24, 1.68, 14.53), u),
                vec3(48.93, 1.12, 13.19).lerp(vec3(37.26, 1.53, 10.43), u),
            ),
            Self::Crush => {
                // Track down to the feet, then tilt up as the dust settles.
                let press = 1. - (1. - 1.63 * u).max(0.).powi(2);
                let recover = ((u - 0.55) / 0.45).clamp(0., 1.);
                let lift = recover * recover * (3. - 2. * recover);
                let eye = vec3(-3.05, 1.67, 5.37).lerp(vec3(-5.92, 0.55, 1.18), press)
                    + vec3(0.81, 0.21, -1.04) * lift;
                let focus = vec3(-9.24, 2.74, 4.59).lerp(vec3(-9.14, 0.97, -0.18), press)
                    + vec3(0., 1.32, -0.42) * lift;
                impact_camera(sim, eye, focus)
            }
            Self::Splinter => impact_camera(
                sim,
                // Skim the stone cap from the balcony side. The cart and
                // powder barrel stay behind the target throughout the move.
                vec3(12.53, 2.69, -2.56).lerp(vec3(10.88, 1.96, -2.38), t),
                vec3(9.51, 1.92, 0.67).lerp(vec3(9.57, 1.71, -0.31), t),
            ),
            Self::Action => {
                let Some(f) = active else { return default };
                if u < 0.37 {
                    // Track on the support side through the first two
                    // shots, then show the target over the other shoulder.
                    let r = u / 0.37;
                    let eye =
                        f.position + vec3(-1.35, 4.44, -4.94).lerp(vec3(-3.89, 5.71, -4.71), r);
                    return look(eye, f.position + vec3(0.66, 4.91, -0.93));
                }
                let a = 0.08 + 0.48 * t;
                let radius = 6.2 - 1.3 * t;
                let eye = f.position + vec3(radius * a.sin(), 4.75 + 1.1 * t, radius * a.cos());
                look(eye, f.position + vec3(3.46, 4.35, -2.12 - 1.1 * t))
            }
        }
    }
}

/// Smoke-test consecutive deployments in one live renderer, including
/// restoring a collapsed wall and reusing its baked geometry.
pub fn rehearse(state: &mut crate::AppState, paths: &crate::AssetPaths) -> Result<(), String> {
    use crate::practice;
    match state.frames_rendered {
        12 | 64 | 137 => {
            let options = practice::Sortie::from_deck(&state.deployment);
            practice::deploy(state, paths, options, false)?;
            if !state.sim.broken_cover().is_empty()
                || state.sim.active_frame().is_some() != options.aboard
            {
                return Err("Unexpected practice starting state".into());
            }
        }
        48 | 111 => {
            if state.sim.broken_cover().len() != 1 {
                return Err("Workshop strike failed after deployment".into());
            }
        }
        121 => {
            practice::open(state, paths)?;
            state.deployment.kind = FrameModelKind::Aegis;
            state.deployment.aboard = false;
        }
        166 if state.sim.active_frame().map(|f| f.kind) != Some(FrameModelKind::Aegis) => {
            return Err("Failed to board after changing Chassis".into());
        }
        _ => {}
    }
    Ok(())
}

pub fn turntable(deck: &mut crate::deployment::Deck, frame: u64) {
    let roster = [
        FrameModelKind::Vanguard,
        FrameModelKind::LonghunterRifleman,
        FrameModelKind::Aegis,
        FrameModelKind::IronwallSapper,
    ];
    deck.kind = roster[((frame / 60) as usize).min(3)];
    deck.rotate_to((frame % 60) as f32 * 0.016 - 0.36);
}

/// Recorded Pilot controls for the live squad and Knox demonstration.
pub fn partner_input(sim: &mut HeadlessSimulation, frame: u64) -> PilotInput {
    use orbital_rebellion_engine::{KnoxCoreState, KnoxPosture};
    let mut input = PilotInput::default();
    let KnoxCoreState::AutonomousFrame { frame_id, .. } = sim.knox_snapshot().state else {
        return input;
    };
    let partner = sim.frame_combat_snapshot(frame_id).unwrap().position;
    let pilot = sim.snapshot();
    let threat = sim
        .bot_frames_snapshot()
        .into_iter()
        .find(|(_, _, kind, _)| *kind == FrameModelKind::Vanguard)
        .map(|(_, _, _, p)| p + Vec3::Y * 4.35);
    let focus = if !(85..390).contains(&frame) {
        partner + Vec3::Y * 3.7
    } else {
        threat.unwrap_or(partner + Vec3::Y * 3.7)
    };
    let dir = (focus - pilot.eye_position).normalize_or_zero();
    let yaw = pilot.yaw - (-dir.x).atan2(-dir.z);
    let pitch = pilot.pitch - dir.y.asin();
    let turn = |delta: f32| (delta * 0.16).clamp(-0.026, 0.026) / sim.tuning().mouse_sensitivity;
    input.look_delta_x = turn(yaw.sin().atan2(yaw.cos()));
    input.look_delta_y = turn(pitch);
    input.move_right = if (10..97).contains(&frame) { 1. } else { 0. };
    input.move_forward = if (95..124).contains(&frame) { 1. } else { 0. };
    if (157..185).contains(&frame) && !sim.knox_snapshot().priority_target {
        sim.mark_knox_target();
    }
    if frame == 389 {
        input.knox_posture = Some(KnoxPosture::Embark);
    }
    input
}

fn ease(frame: f32, start: f32, end: f32) -> f32 {
    let t = ((frame - start) / (end - start)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

// Convert an eased turn to the relative mouse movement for one tick.
fn pan(frame: u64, start: f32, end: f32, distance: f32) -> f32 {
    let n = frame as f32;
    (ease(n + 1., start, end) - ease(n, start, end)) * distance
}

fn impact_camera(sim: &HeadlessSimulation, eye: Vec3, focus: Vec3) -> CameraView {
    let mut camera = look(eye, focus);
    if let Some(hit) = sim.broken_cover().first() {
        let pulse = 0.024 * (-9. * hit.age).exp();
        camera.pitch += pulse * (63. * hit.age).sin();
        camera.roll += pulse * (36. * hit.age).sin();
    }
    camera
}

/// Follow the fully posed wrist. Start outside the knuckles, then
/// cross to the thumb for the second half of each inspection.
pub fn grip_camera(arm: orbital_rebellion_engine::ArmPoseSnapshot, frame: u64) -> CameraView {
    let (center, rot) = crate::frame_visuals::hammer_center(arm);
    let t = (frame % 75) as f32 / 74.;
    let (offset, focus) = if frame < 75 {
        (
            vec3(2.08, 0.21, -0.49).lerp(vec3(0.64, -0.13, -0.07), t),
            vec3(0., 0.07, -0.81).lerp(vec3(0., 0.04, 0.), t),
        )
    } else {
        (
            vec3(-0.57, -0.31, -0.17).lerp(vec3(-0.58, 0.04, -0.53), t),
            vec3(-0.11, -0.028, -0.03).lerp(vec3(-0.10, 0.015, -0.05), t),
        )
    };
    look(center + rot * offset, center + rot * focus)
}

fn look(eye: Vec3, focus: Vec3) -> CameraView {
    let d = (focus - eye).normalize_or(Vec3::NEG_Z);
    CameraView {
        eye,
        yaw: (-d.x).atan2(-d.z),
        pitch: d.y.clamp(-1., 1.).asin(),
        roll: 0.,
    }
}

#[test]
fn battle_cuts_and_subtitles_keep_their_authored_time_on_short_captures() {
    for shot in [
        Shot::Fireteams,
        Shot::Overwatch,
        Shot::Crossfire,
        Shot::NorthWall,
        Shot::Ridge,
    ] {
        for n in [0, 164, 165, 309, 310, 311, 425, 426, 539] {
            assert_eq!(shot.camera_progress(n, n + 1), shot.camera_progress(n, 540));
            assert!((shot.camera_progress(n, 540) * 539. - n as f32).abs() < 0.0001);
        }
        assert_eq!(shot.camera_progress(850, 851), 1.);
    }
    assert_eq!(Shot::Operation.elapsed(300), 300. * FIXED_DT);
    assert_eq!(Shot::Broadside.elapsed(120), 60. * FIXED_DT);
    assert_eq!(Shot::Broadside.camera_progress(153, 154), 1.);
}

#[test]
fn shots_are_scoped_to_their_sectors() {
    for (name, sector) in [
        ("gaslight", ActiveSector::Courtyard),
        ("millrace", ActiveSector::ConcordValley),
        ("operation", ActiveSector::ConcordValley),
        ("fireteams", ActiveSector::ConcordValley),
        ("intercept", ActiveSector::ConcordValley),
        ("overwatch", ActiveSector::ConcordValley),
        ("clash", ActiveSector::ConcordValley),
        ("support", ActiveSector::ConcordValley),
        ("escort", ActiveSector::ConcordValley),
        ("lanes", ActiveSector::ConcordValley),
        ("clearance", ActiveSector::ConcordValley),
        ("wing", ActiveSector::ConcordValley),
        ("relief", ActiveSector::ConcordValley),
        ("breakout", ActiveSector::ConcordValley),
        ("reserve", ActiveSector::ConcordValley),
        ("north_wall", ActiveSector::ConcordValley),
        ("ridge", ActiveSector::ConcordValley),
        ("reinforce", ActiveSector::ConcordValley),
        ("crossfire", ActiveSector::ConcordValley),
        ("partner", ActiveSector::ConcordValley),
        ("skyline", ActiveSector::ConcordValley),
        ("vector", ActiveSector::ConcordValley),
        ("vector_hud", ActiveSector::ConcordValley),
        ("undertow", ActiveSector::ConcordValley),
        ("sea_glass", ActiveSector::CoastalStarFort),
        ("parapet", ActiveSector::CoastalStarFort),
        ("silver_street", ActiveSector::Courtyard),
        ("porcelain", ActiveSector::Courtyard),
        ("timberline", ActiveSector::ConcordValley),
        ("first_light", ActiveSector::CoastalStarFort),
        ("stormfront", ActiveSector::Courtyard),
        ("broadside", ActiveSector::Courtyard),
        ("lamplight", ActiveSector::Courtyard),
        ("bluehour", ActiveSector::Courtyard),
        ("pivot", ActiveSector::Courtyard),
        ("brace", ActiveSector::Courtyard),
        ("reload", ActiveSector::Courtyard),
    ] {
        assert!(Shot::parse(name, sector).is_ok());
        assert!(Shot::parse(name, ActiveSector::BarnHangar).is_err());
    }
    assert!(Shot::parse("axe", ActiveSector::Courtyard).is_ok());
    assert!(Shot::parse("pick", ActiveSector::BarnHangar).is_err());
    assert!(Shot::parse("sapper_grip", ActiveSector::BarnHangar).is_ok());
    assert!(Shot::parse("aegis_grip", ActiveSector::Courtyard).is_err());
    assert!(Shot::parse("frame7", ActiveSector::BarnHangar).is_ok());
    assert!(Shot::parse("frame8", ActiveSector::BarnHangar).is_err());
    for i in 0..FrameModelKind::ROSTER_ALL.len() {
        assert!(
            matches!(Shot::parse(&format!("portrait{i}"), ActiveSector::BarnHangar), Ok(Shot::Portrait(j)) if j == i)
        );
    }
    assert!(Shot::parse("portrait8", ActiveSector::BarnHangar).is_err());
    assert!(Shot::parse("portrait0", ActiveSector::Courtyard).is_err());
    assert!(Shot::parse("action", ActiveSector::BarnHangar).is_err());
    assert!(Shot::parse("patrol", ActiveSector::Courtyard).is_err());
    assert!(Shot::parse("detour", ActiveSector::Courtyard).is_err());
    assert!(Shot::parse("crush", ActiveSector::ConcordValley).is_err());
    assert!(Shot::parse("splinter", ActiveSector::ConcordValley).is_err());
}

#[cfg(test)]
pub(crate) fn valley_skirmish(shot: Shot) -> HeadlessSimulation {
    valley_skirmish_after(shot, 0)
}

#[cfg(test)]
pub(crate) fn valley_skirmish_after(shot: Shot, delay: usize) -> HeadlessSimulation {
    use orbital_rebellion_engine::{DualScaleNavMaps, PilotTuning, SectorScene};
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let mut scene = SectorScene::load_glb(assets.join("scenes/concord_valley.glb")).unwrap();
    shot.dress_set(&mut scene);
    let tuning = PilotTuning::load_ron(assets.join("tuning/pilot.ron")).unwrap();
    let nav = DualScaleNavMaps::load_files(
        assets.join("nav/concord_valley_pilot.nav"),
        assets.join("nav/concord_valley_frame.nav"),
    )
    .unwrap();
    let mut sim = HeadlessSimulation::new(&scene, tuning).with_nav_maps(nav);
    sim.enable_skirmish(&scene, shot.valley_config());
    for _ in 0..delay {
        sim.step(PilotInput::default(), FIXED_DT);
    }
    shot.prepare_scene(&mut sim, &scene);
    sim
}

#[cfg(test)]
fn clip_projection(view: &CameraView) -> glam::Mat4 {
    // Use the same lens as the offline 16:9 capture in Renderer::view_proj_matrix.
    let projection =
        glam::camera::rh::proj::directx::perspective(72_f32.to_radians(), 16. / 9., 0.1, 400.);
    let (sy, cy) = view.yaw.sin_cos();
    let (sp, cp) = view.pitch.sin_cos();
    let forward = vec3(-sy * cp, sp, -cy * cp);
    projection * glam::camera::rh::view::look_to_mat4(view.eye, forward, Vec3::Y)
}

#[cfg(test)]
fn in_frame(ndc: Vec3) -> bool {
    ndc.x.abs() < 0.96 && ndc.y.abs() < 0.96 && (0.0..1.0).contains(&ndc.z)
}

#[cfg(test)]
fn visible_rifleman_height(
    sim: &HeadlessSimulation,
    eye: Vec3,
    project: glam::Mat4,
    index: usize,
    position: Vec3,
) -> Option<f32> {
    use orbital_rebellion_engine::sim::CombatHitTarget;
    let feet = project.project_point3(position);
    let head = project.project_point3(position + 1.8 * Vec3::Y);
    if !in_frame(feet) || !in_frame(head) {
        return None;
    }
    // Check for intervening cover or teammates before measuring at 720p.
    let to = position + Vec3::Y - eye;
    let (_, hit) = sim.raycast_combat_targets_pub(eye, to.normalize(), to.length(), None);
    matches!(hit, Some(CombatHitTarget::Infantry(i)) if i == index)
        .then_some((head.y - feet.y) * 720. / 2.)
}

#[test]
fn crossfire_shows_each_mill_corner_firing_in_turn() {
    use orbital_rebellion_engine::{CapturePointId::B, Faction::ContinentalMilitia};
    let shot = Shot::Crossfire;
    let mut sim = valley_skirmish(shot);
    assert_eq!(sim.squad_report().unwrap().zone, B);
    let mut on_screen = [0; 2];
    let mut fired = [false; 2];
    for n in 0..540 {
        sim.step(shot.input(n), FIXED_DT);
        let view = shot.camera(n as f32 / 539., &sim, None, look(Vec3::ZERO, Vec3::NEG_Z));
        let project = clip_projection(&view);
        let mut visible = [false; 2];
        for (i, s) in sim.skirmish_snapshot().unwrap().infantry.iter().enumerate() {
            if !s.alive
                || s.faction != ContinentalMilitia
                || s.objective != B
                || s.position.z > -13.
                || s.position.z < -16.
                || !visible_rifleman_height(&sim, view.eye, project, i, s.position)
                    .is_some_and(|h| h > 65.)
            {
                continue;
            }
            let side = usize::from(s.position.x > 0.);
            visible[side] = true;
            if ((side == 0 && n < 90) || (side == 1 && n >= 450))
                && s.position.x.abs() > 11.
                && project.project_point3(s.position + Vec3::Y).x.abs() <= 0.6
                && sim.active_tracers().iter().any(|t| {
                    t.age == FIXED_DT
                        && t.start.distance_squared(s.position + Vec3::Y * 1.25) < 0.0001
                })
            {
                fired[side] = true;
            }
        }
        for side in 0..2 {
            on_screen[side] += usize::from(visible[side]);
        }
    }
    println!("Corner visibility {on_screen:?}, fired {fired:?}");
    assert_eq!(fired, [true, true]);
    assert!(on_screen.iter().all(|&frames| frames >= 160));
}

#[test]
fn reinforcements_fire_on_the_run_and_join_the_carrier_patrol() {
    use orbital_rebellion_engine::CapturePointId::{B, C};
    let shot = Shot::Reinforce;
    let mut sim = valley_skirmish(shot);
    assert_eq!(sim.squad_report().unwrap().zone, B);
    let (mut trio, mut moving, mut firing, mut arrived) = (0, 0, 0, 0);
    let mut gap = f32::MAX;
    for n in 0..540 {
        sim.step(shot.input(n), FIXED_DT);
        let view = shot.camera(n as f32 / 539., &sim, None, look(Vec3::ZERO, Vec3::NEG_Z));
        let project = clip_projection(&view);
        let sk = sim.skirmish_snapshot().unwrap();
        let c = sk.zones.iter().find(|z| z.id == C).unwrap();
        let mut visible = 0;
        arrived = 0;
        for (idx, s) in sk
            .infantry
            .iter()
            .enumerate()
            .filter(|(_, s)| (37..=39).contains(&s.id))
        {
            assert!(s.alive && s.objective == C);
            for other in &sk.infantry[..idx] {
                if other.alive && other.faction == s.faction {
                    gap = gap.min(s.position.distance(other.position));
                }
            }
            let inside = (s.position - c.position).with_y(0.).length() <= c.radius;
            arrived += usize::from(inside);
            if visible_rifleman_height(&sim, view.eye, project, idx, s.position)
                .is_some_and(|h| h > 60.)
            {
                visible += 1;
                if sim.active_tracers().iter().any(|t| {
                    t.age == FIXED_DT
                        && t.start.distance_squared(s.position + Vec3::Y * 1.25) < 0.0001
                }) {
                    firing += 1;
                    moving += usize::from(!inside);
                }
            }
        }
        trio += usize::from(visible == 3);
    }
    println!(
        "Carrier trio {trio}, firing {firing}, before entry {moving}, separation {gap:.3} m, in C {arrived}"
    );
    assert!(trio >= 380 && moving >= 4 && firing >= 7 && gap >= 0.8 && arrived == 3);
}

#[test]
fn ridge_follows_the_militia_patrol_into_the_carrier() {
    use orbital_rebellion_engine::{
        CapturePointId::{B, C},
        Faction::ContinentalMilitia,
    };
    let shot = Shot::Ridge;
    let mut sim = valley_skirmish(shot);
    assert_eq!(sim.squad_report().unwrap().zone, B);
    let (mut group, mut crest, mut carrier, mut shots, mut inside) = (0, 0, 0, 0, 0);
    let mut gap = f32::MAX;
    for n in 0..540 {
        sim.step(shot.input(n), FIXED_DT);
        let view = shot.camera(n as f32 / 539., &sim, None, look(Vec3::ZERO, Vec3::NEG_Z));
        let project = clip_projection(&view);
        let sk = sim.skirmish_snapshot().unwrap();
        let c = sk.zones.iter().find(|z| z.id == C).unwrap();
        let mut visible = 0;
        inside = 0;
        for (idx, s) in sk.infantry.iter().enumerate() {
            if !s.alive || s.faction != ContinentalMilitia || s.objective != C {
                continue;
            }
            for other in &sk.infantry[..idx] {
                if other.alive && other.faction == s.faction {
                    gap = gap.min(s.position.distance(other.position));
                }
            }
            inside += usize::from((s.position - c.position).with_y(0.).length() <= c.radius);
            if visible_rifleman_height(&sim, view.eye, project, idx, s.position)
                .is_some_and(|h| h > 60.)
            {
                visible += 1;
                shots += usize::from(sim.active_tracers().iter().any(|t| {
                    t.age == FIXED_DT
                        && t.start.distance_squared(s.position + Vec3::Y * 1.25) < 0.0001
                }));
            }
        }
        group += usize::from(visible >= 3);
        crest += usize::from(n < 130 && visible >= 3);
        carrier += usize::from(n >= 420 && visible >= 3);
    }
    println!(
        "Ridge trio {group}, crest {crest}, descent end {carrier}, firing {shots}, separation {gap:.3} m, in C {inside}"
    );
    assert!(
        group >= 400 && crest >= 85 && carrier >= 75 && shots >= 3 && gap >= 0.8 && inside >= 4
    );
}

#[test]
fn north_wall_tracks_the_squad_from_the_creek_to_the_corner() {
    use orbital_rebellion_engine::{CapturePointId::B, Faction::ContinentalMilitia};
    let shot = Shot::NorthWall;
    let mut sim = valley_skirmish(shot);
    assert_eq!(sim.squad_report().unwrap().zone, B);
    let (mut group, mut creek, mut corner, mut shots) = (0, 0, 0, 0);
    let mut gap = f32::MAX;
    for n in 0..540 {
        sim.step(shot.input(n), FIXED_DT);
        let view = shot.camera(n as f32 / 539., &sim, None, look(Vec3::ZERO, Vec3::NEG_Z));
        let project = clip_projection(&view);
        let sk = sim.skirmish_snapshot().unwrap();
        let mut visible = 0;
        let mut across = 0;
        for (idx, s) in sk.infantry.iter().enumerate() {
            if !s.alive
                || s.faction != ContinentalMilitia
                || s.objective != B
                || s.position.z > -12.
            {
                continue;
            }
            for other in &sk.infantry[..idx] {
                if other.alive && other.faction == s.faction {
                    gap = gap.min(s.position.distance(other.position));
                }
            }
            if visible_rifleman_height(&sim, view.eye, project, idx, s.position)
                .is_some_and(|h| h > 60.)
            {
                visible += 1;
                if s.position.x < -31. {
                    across += 1;
                }
                shots += usize::from(sim.active_tracers().iter().any(|t| {
                    t.age == FIXED_DT
                        && t.start.distance_squared(s.position + Vec3::Y * 1.25) < 0.0001
                }));
            }
        }
        group += usize::from(visible >= 3);
        creek += usize::from(across >= 3);
        corner += usize::from(n >= 350 && visible >= 3);
    }
    println!(
        "North wall trio {group}, creek {creek}, corner {corner}, firing {shots}, separation {gap:.3} m"
    );
    assert!(group >= 400 && creek >= 40 && corner >= 120 && shots >= 2 && gap >= 0.8);
}

#[test]
fn reserve_follows_the_carrier_guard_to_the_mill() {
    use orbital_rebellion_engine::{
        CapturePointId::{A, B, C},
        Faction::OrbitalCrown,
    };
    let shot = Shot::Reserve;
    let mut sim = valley_skirmish(shot);
    assert_eq!(sim.squad_report().unwrap().zone, B);
    assert!(sim.nearest_assault_frame(B).is_none());
    let guard = sim.nearest_assault_frame(C).unwrap();
    assert_eq!(guard.kind, FrameModelKind::Arbalest);
    let (mut visible, mut joined, mut firing, mut arrival) = (0, 0, 0, None);
    for n in 0..540 {
        sim.step(shot.input(n), FIXED_DT);
        let f = sim.nearest_assault_frame(B).unwrap();
        assert_eq!(f.id, guard.id);
        assert_eq!(
            sim.nearest_assault_frame(A).unwrap().kind,
            FrameModelKind::Aegis
        );
        let sk = sim.skirmish_snapshot().unwrap();
        let base = sk.zones.iter().find(|z| z.id == C).unwrap();
        assert_eq!(base.owner, Some(OrbitalCrown));
        assert!(
            sk.infantry
                .iter()
                .filter(|b| b.alive
                    && b.faction == OrbitalCrown
                    && b.objective == C
                    && (b.position - base.position).with_y(0.).length() <= base.radius)
                .count()
                >= 3
        );
        let mill = sk.zones.iter().find(|z| z.id == B).unwrap();
        if (f.position - mill.position).with_y(0.).length() <= mill.radius {
            arrival.get_or_insert(n);
        }
        let view = shot.camera(n as f32 / 539., &sim, None, look(Vec3::ZERO, Vec3::NEG_Z));
        let project = clip_projection(&view);
        let aim = f.position + Vec3::Y * 3.65;
        let delta = aim - view.eye;
        let (clear, _) =
            sim.raycast_combat_targets_pub(view.eye, delta.normalize(), delta.length(), Some(f.id));
        if (clear - delta.length()).abs() < 0.05 && in_frame(project.project_point3(aim)) {
            visible += 1;
            joined += usize::from(sk.infantry.iter().enumerate().any(|(i, b)| {
                b.alive
                    && b.faction == OrbitalCrown
                    && b.position.distance_squared(f.position) < 144.
                    && visible_rifleman_height(&sim, view.eye, project, i, b.position)
                        .is_some_and(|h| h > 35.)
            }));
            let (_, muzzle, _) = sim.frame_primary_weapon_info(f.id).unwrap();
            firing += usize::from(sim.active_tracers().iter().any(|t| {
                t.age == FIXED_DT
                    && t.start.distance_squared(muzzle) < 0.0001
                    && in_frame(project.project_point3(t.start))
            }));
        }
    }
    println!(
        "Arbalest visible {visible}, with riflemen {joined}, tracers {firing}, arrival {arrival:?}"
    );
    assert_eq!(visible, 540);
    assert!(joined >= 250 && firing >= 2 && arrival.is_some_and(|n| n < 360));
}

#[test]
fn breakout_follows_a_militia_jump_and_landing() {
    use orbital_rebellion_engine::{CapturePointId, Faction::ContinentalMilitia};
    let shot = Shot::Breakout;
    let mut sim = valley_skirmish(shot);
    assert_eq!(sim.squad_report().unwrap().zone, CapturePointId::C);
    let (id, _, _, start) = sim
        .bot_frames_snapshot()
        .into_iter()
        .find(|b| b.2 == FrameModelKind::Minuteman)
        .unwrap();
    let (mut visible, mut airborne, mut landed, mut guards, mut boosted) = (0, 0, 0, 0, 0);
    for n in 0..540 {
        sim.step(shot.input(n), FIXED_DT);
        let view = shot.camera(n as f32 / 539., &sim, None, look(Vec3::ZERO, Vec3::NEG_Z));
        let project = clip_projection(&view);
        let f = sim.frames().into_iter().find(|f| f.id == id).unwrap();
        let aim = f.position + Vec3::Y * 3.65;
        let delta = aim - view.eye;
        let (clear, _) =
            sim.raycast_combat_targets_pub(view.eye, delta.normalize(), delta.length(), Some(id));
        if (clear - delta.length()).abs() < 0.05 && in_frame(project.project_point3(aim)) {
            visible += 1;
            boosted += usize::from(f.velocity.with_y(0.).length() > 13.);
            if !f.grounded && f.position.y > 1. {
                airborne += 1;
            } else if f.grounded && airborne > 0 {
                landed += 1;
            }
            let sk = sim.skirmish_snapshot().unwrap();
            guards += usize::from(sk.infantry.iter().enumerate().any(|(idx, b)| {
                b.alive
                    && b.faction == ContinentalMilitia
                    && b.position.distance_squared(f.position) < 100.
                    && visible_rifleman_height(&sim, view.eye, project, idx, b.position)
                        .is_some_and(|height| height > 42.)
            }));
        }
        if n == 539 {
            assert!(f.position.x - start.x > 38.);
        }
    }
    println!(
        "Minuteman visible {visible}, airborne {airborne}, grounded after {landed}, guards {guards}, fast {boosted}"
    );
    assert_eq!(visible, 540);
    assert!(airborne >= 30 && landed >= 120 && guards >= 400 && boosted >= 60);
}

#[test]
fn clearance_keeps_the_carrier_defenders_and_riflemen_in_view() {
    use orbital_rebellion_engine::{CapturePointId, Faction::OrbitalCrown};
    let shot = Shot::Clearance;
    let mut sim = valley_skirmish(shot);
    assert_eq!(sim.skirmish_snapshot().unwrap().pilot_faction, OrbitalCrown);
    let report = sim.squad_report().unwrap();
    assert!(report.ordered && report.zone == CapturePointId::C);
    let bots = sim.bot_frames_snapshot();
    let ids = [FrameModelKind::Aegis, FrameModelKind::Arbalest]
        .map(|kind| bots.iter().find(|b| b.2 == kind).unwrap().0);
    let mut clear = [0; 2];
    let mut near = [0; 2];
    let mut moving = 0;
    for n in 0..540 {
        sim.step(shot.input(n), FIXED_DT);
        let view = shot.camera(n as f32 / 539., &sim, None, look(Vec3::ZERO, Vec3::NEG_Z));
        let project = clip_projection(&view);
        let sk = sim.skirmish_snapshot().unwrap();
        let frames = sim.frames();
        for (index, id) in ids.into_iter().enumerate() {
            let f = frames.iter().find(|f| f.id == id).unwrap();
            let side = vec3(f.yaw.cos(), 0., -f.yaw.sin()) * 0.74;
            for foot in [f.position - side, f.position + side] {
                assert!(
                    in_frame(project.project_point3(foot)),
                    "Frame {id} boot cropped at {n}"
                );
            }
            let visible = |point: Vec3| {
                assert!(
                    in_frame(project.project_point3(point)),
                    "Frame {id} cut off at {n}, point {point}"
                );
                let delta = point - view.eye;
                let (distance, _) = sim.raycast_combat_targets_pub(
                    view.eye,
                    delta.normalize(),
                    delta.length(),
                    Some(id),
                );
                distance >= delta.length() - 0.05
            };
            let shin = f.position + Vec3::Y * 0.8;
            let hits = [f.position + 7. * Vec3::Y, shin - side, shin + side].map(visible);
            if !hits.into_iter().all(|hit| hit) {
                continue;
            }
            clear[index] += 1;
            if sk.infantry.iter().enumerate().any(|(i, b)| {
                b.alive
                    && b.faction == OrbitalCrown
                    && b.position.distance(f.position) <= 4.
                    && visible_rifleman_height(&sim, view.eye, project, i, b.position)
                        .is_some_and(|h| h >= 65.)
            }) {
                near[index] += 1;
                moving += usize::from(f.velocity.length() > 1.);
            }
        }
    }
    // Require a moving pass and at least three quarters of the shot
    // with a clear sightline to each Frame's head and both shins.
    assert!(moving >= 10, "passing riflemen visible on {moving} ticks");
    assert!(
        clear.into_iter().all(|n| n >= 405),
        "visible Frame and shins {clear:?}"
    );
    assert!(
        near.into_iter().all(|n| n >= 320),
        "visible close riflemen {near:?}"
    );
}

#[test]
fn relief_tracks_the_aegis_through_the_second_order() {
    use orbital_rebellion_engine::{CapturePointId, Faction::OrbitalCrown};
    let shot = Shot::Relief;
    let mut sim = valley_skirmish(shot);
    let report = sim.squad_report().unwrap();
    assert!(report.ordered && report.zone == CapturePointId::A);
    let (id, _, _, start) = sim
        .bot_frames_snapshot()
        .into_iter()
        .find(|b| b.2 == FrameModelKind::Aegis)
        .unwrap();
    let (mut grouped, mut visible, mut firing) = (0, 0, 0);
    for n in 0..540 {
        sim.step(shot.input(n), FIXED_DT);
        let view = shot.camera(n as f32 / 539., &sim, None, look(Vec3::ZERO, Vec3::NEG_Z));
        let project = clip_projection(&view);
        let pos = sim
            .frames()
            .into_iter()
            .find(|f| f.id == id)
            .unwrap()
            .position;
        let center = pos + Vec3::Y * 3.65;
        let delta = center - view.eye;
        let (clear, _) =
            sim.raycast_combat_targets_pub(view.eye, delta.normalize(), delta.length(), Some(id));
        if in_frame(project.project_point3(center)) && (clear - delta.length()).abs() < 0.05 {
            visible += 1;
            let sk = sim.skirmish_snapshot().unwrap();
            let count = sk
                .infantry
                .iter()
                .enumerate()
                .filter(|(i, b)| {
                    b.alive
                        && b.faction == OrbitalCrown
                        && b.position.distance_squared(pos) <= 100.
                        && visible_rifleman_height(&sim, view.eye, project, *i, b.position)
                            .is_some_and(|height| height > 42.)
                })
                .count();
            if sim.frame_combat_snapshot(id).unwrap().shield_raised && count >= 3 {
                grouped += 1;
            }
        }
        firing += usize::from(sim.active_tracers().iter().any(|t| {
            in_frame(project.project_point3(t.start)) || in_frame(project.project_point3(t.end))
        }));
        if n == 539 {
            assert!(start.x - pos.x > 42., "{start:?} to {pos:?}");
        }
    }
    println!("Aegis visible {visible}, with three riflemen {grouped}, tracers {firing}");
    assert_eq!(visible, 540);
    assert!(grouped >= 450 && firing >= 180);
}

#[test]
fn carrier_wing_shows_the_outer_file_in_action() {
    use orbital_rebellion_engine::{CapturePointId, Faction::OrbitalCrown};
    let shot = Shot::Wing;
    let mut sim = valley_skirmish(shot);
    assert_eq!(sim.squad_report().unwrap().zone, CapturePointId::C);
    let mut ranks = 0;
    let mut firing = 0;
    for n in 0..540 {
        sim.step(shot.input(n), FIXED_DT);
        let view = shot.camera(n as f32 / 539., &sim, None, look(Vec3::ZERO, Vec3::NEG_Z));
        let project = clip_projection(&view);
        let sk = sim.skirmish_snapshot().unwrap();
        let visible = sk
            .infantry
            .iter()
            .enumerate()
            .filter(|(index, b)| {
                b.alive
                    && b.faction == OrbitalCrown
                    && b.position.z > 11.
                    && visible_rifleman_height(&sim, view.eye, project, *index, b.position)
                        .is_some_and(|height| height > 60.)
            })
            .count();
        ranks += usize::from(visible >= 2);
        firing += usize::from(sim.active_tracers().iter().any(|t| {
            in_frame(project.project_point3(t.start)) || in_frame(project.project_point3(t.end))
        }));
    }
    println!("Outer file visible {ranks} ticks, tracers {firing}");
    assert!(ranks >= 360 && firing >= 30);
}

#[test]
fn lanes_tracks_the_crown_infantry_rounding_the_carrier() {
    use orbital_rebellion_engine::{CapturePointId, Faction::OrbitalCrown};
    let shot = Shot::Lanes;
    let mut sim = valley_skirmish(shot);
    assert_eq!(sim.skirmish_snapshot().unwrap().pilot_faction, OrbitalCrown);
    let report = sim.squad_report().unwrap();
    assert!(report.ordered && report.zone == CapturePointId::B);
    let mut wing_ticks = 0;
    for n in 0..540 {
        sim.step(shot.input(n), FIXED_DT);
        let view = shot.camera(n as f32 / 539., &sim, None, look(Vec3::ZERO, Vec3::NEG_Z));
        let project = clip_projection(&view);
        let mut visible = 0;
        let mut at_wing = 0;
        for (i, soldier) in sim.skirmish_snapshot().unwrap().infantry.iter().enumerate() {
            if !soldier.alive || soldier.faction != OrbitalCrown {
                continue;
            }
            let p = soldier.position;
            if visible_rifleman_height(&sim, view.eye, project, i, p).is_some_and(|h| h >= 80.) {
                visible += 1;
                if (40.0..56.0).contains(&p.x) && p.z >= 12. {
                    at_wing += 1;
                }
            }
        }
        assert!(visible >= 2, "only {visible} riflemen visible at tick {n}");
        if (180..380).contains(&n) && at_wing >= 3 {
            wing_ticks += 1;
        }
    }
    assert!(
        wing_ticks >= 150,
        "group visible at wing for {wing_ticks} ticks"
    );
}

#[test]
fn escort_follows_the_vanguard_from_the_carrier() {
    use orbital_rebellion_engine::{CapturePointId, Faction::OrbitalCrown};
    let shot = Shot::Escort;
    let mut sim = valley_skirmish(shot);
    assert_eq!(sim.skirmish_snapshot().unwrap().pilot_faction, OrbitalCrown);
    let report = sim.squad_report().unwrap();
    assert!(report.ordered && report.zone == CapturePointId::B);
    let (id, ..) = sim
        .bot_frames_snapshot()
        .into_iter()
        .find(|b| b.2 == FrameModelKind::Vanguard)
        .unwrap();
    let mut escort = 0;
    let mut released = false;
    for n in 0..540 {
        sim.step(shot.input(n), FIXED_DT);
        let f = sim.frames().into_iter().find(|f| f.id == id).unwrap();
        let view = shot.camera(n as f32 / 539., &sim, None, look(Vec3::ZERO, Vec3::NEG_Z));
        let project = clip_projection(&view);
        for h in [0., 7.] {
            assert!(
                in_frame(project.project_point3(f.position + h * Vec3::Y)),
                "off screen at tick {n}, height {h}"
            );
        }
        let delta = f.position + Vec3::Y * 3.5 - view.eye;
        let (clear, hit) =
            sim.raycast_combat_targets_pub(view.eye, delta.normalize(), delta.length(), Some(id));
        assert!(
            (clear - delta.length()).abs() < 0.05,
            "blocked at frame {n} by {hit:?}, {clear} m. Eye {:?}, Vanguard {:?}",
            view.eye,
            f.position
        );
        if n < 120 && sim.frame_combat_snapshot(id).unwrap().shield_raised {
            let forward = vec3(-f.yaw.sin(), 0., -f.yaw.cos());
            let at = f.position - forward * 3.;
            // Count the tick when a visible rifleman follows behind the raised shield.
            for (i, soldier) in sim.skirmish_snapshot().unwrap().infantry.iter().enumerate() {
                if !soldier.alive
                    || soldier.faction != OrbitalCrown
                    || soldier.position.distance(at) > 1.6
                {
                    continue;
                }
                if visible_rifleman_height(&sim, view.eye, project, i, soldier.position).is_some() {
                    escort += 1;
                    break;
                }
            }
        }
        released |= n >= 120 && f.boosting();
    }
    assert!(
        escort >= 30 && released,
        "visible escort {escort}, boost {released}"
    );
}

#[test]
fn support_shows_the_escort_and_the_pair_at_the_mill() {
    use orbital_rebellion_engine::SquadAction;
    let shot = Shot::Support;
    assert!(shot.with_ui());
    let mut sim = valley_skirmish(shot);
    let (mut escort, mut pair) = (0, 0);
    for n in 0..540 {
        sim.step(shot.input(n), FIXED_DT);
        let report = sim.squad_report().unwrap();
        assert!(report.ordered);
        match report.action {
            Some(SquadAction::Escort(_)) if n < 154 => escort += 1,
            Some(SquadAction::Supporting { .. }) if n > 154 => pair += 1,
            _ => {}
        }
    }
    assert!(
        escort >= 60 && pair >= 60,
        "escort {escort} and pair {pair}"
    );
}

#[test]
fn clash_follows_a_live_melee_exchange() {
    let shot = Shot::Clash;
    let mut sim = valley_skirmish(shot);
    let bots = sim.bot_frames_snapshot();
    let find = |kind| bots.iter().find(|b| b.2 == kind).unwrap().0;
    let militia = find(FrameModelKind::Minuteman);
    let crown = find(FrameModelKind::Vanguard);
    sim.drain_melee_hits();
    let mut hits = Vec::new();
    let mut drew = false;
    let mut lunged = false;
    let mut recovered = false;
    for n in 0..540 {
        sim.step(shot.input(n), FIXED_DT);
        assert!(sim.active_frame().is_none());
        let camera = shot.camera(n as f32 / 539., &sim, None, look(Vec3::ZERO, Vec3::NEG_Z));
        for f in sim
            .frames()
            .iter()
            .filter(|f| f.id == militia || f.id == crown)
        {
            if let Some(pose) = sim.bot_melee_pose(f.id) {
                drew |= sim
                    .bot_belt_lift(f.id, 1.)
                    .is_some_and(|lift| (0.01..0.99).contains(&lift));
                lunged |= pose.boosted && f.velocity.length() > 12.;
                recovered |= pose.phase > 0.75 && !hits.is_empty();
            }
            // The opening follows the Minuteman alone before the two meet.
            if n >= 157 || f.id == militia {
                let delta = f.position + Vec3::Y * 3.65 - camera.eye;
                let (clear, _) = sim.raycast_combat_targets_pub(
                    camera.eye,
                    delta.normalize(),
                    delta.length(),
                    Some(f.id),
                );
                assert!(
                    (clear - delta.length()).abs() < 0.05,
                    "blocked {:?} at frame {n}",
                    f.kind
                );
            }
        }
        for hit in sim.drain_melee_hits() {
            hits.push((hit.frame_id, hit.blocked));
        }
    }
    assert!(drew && lunged && recovered);
    assert!(
        hits.contains(&(militia, false)) && hits.contains(&(crown, false)),
        "{hits:?}"
    );
    assert!(hits.iter().any(|(_, blocked)| *blocked), "{hits:?}");
}

#[test]
fn intercept_follows_the_spectre_in_a_live_skirmish() {
    use orbital_rebellion_engine::FrameCombatEvent;
    let shot = Shot::Intercept;
    let mut sim = valley_skirmish(shot);
    let (id, ..) = sim
        .bot_frames_snapshot()
        .into_iter()
        .find(|(_, _, kind, _)| *kind == FrameModelKind::Spectre)
        .unwrap();
    sim.drain_frame_combat_events();
    let mut took_fire = false;
    let mut dodged = false;
    let mut replied = false;
    let mut landed = false;
    for n in 0..540 {
        sim.step(shot.input(n), FIXED_DT);
        let f = sim.frames().into_iter().find(|f| f.id == id).unwrap();
        assert!(sim.active_frame().is_none());
        took_fire |= sim.drain_frame_combat_events().iter().any(|event| {
            matches!(event, FrameCombatEvent::LimbDamaged { frame_id, .. } if *frame_id == id)
        });
        dodged |= took_fire && f.air_dashing();
        landed |= dodged && f.grounded;
        let (_, muzzle, _) = sim.frame_primary_weapon_info(id).unwrap();
        replied |= f.flying()
            && sim
                .active_tracers()
                .iter()
                .any(|t| t.hit_target && t.age == FIXED_DT && t.start.distance(muzzle) < 0.01);
        // Keep the chimney and north wall out of the sight line during the climb.
        let eye = shot
            .camera(n as f32 / 539., &sim, None, look(Vec3::ZERO, Vec3::NEG_Z))
            .eye;
        let delta = f.position + Vec3::Y * 3.5 - eye;
        let (clear, _) =
            sim.raycast_combat_targets_pub(eye, delta.normalize(), delta.length(), Some(id));
        assert!(
            (clear - delta.length()).abs() < 0.05,
            "blocked at frame {n}"
        );
    }
    assert!(
        dodged && replied && landed,
        "dash {dodged}, fire {replied}, landing {landed}"
    );
}

#[test]
fn the_pilot_marks_a_live_crown_frame_and_calls_knox_back() {
    use orbital_rebellion_engine::{KnoxPosture, PilotTuning, SectorScene, SkirmishConfig};
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let scene = SectorScene::load_glb(assets.join("scenes/concord_valley.glb")).unwrap();
    let tuning = PilotTuning::load_ron(assets.join("tuning/pilot.ron")).unwrap();
    let mut sim = HeadlessSimulation::new(&scene, tuning);
    sim.enable_skirmish(&scene, SkirmishConfig::default());
    Shot::Partner.prepare_scene(&mut sim, &scene);
    let mut marked = false;
    for n in 0..540 {
        let input = partner_input(&mut sim, n);
        sim.step(input, FIXED_DT);
        let status = sim.knox_snapshot();
        marked |= status.priority_target && status.target_name == Some("VANGUARD MK.IV");
    }
    assert!(marked);
    assert_eq!(sim.knox_snapshot().posture, KnoxPosture::Embark);
    assert!(sim.knox_snapshot().embark_ready);
}

#[test]
fn undertow_lands_in_open_water_and_holds_on_the_wake() {
    use orbital_rebellion_engine::{PilotTuning, SectorScene};
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let scene = SectorScene::load_glb(assets.join("scenes/concord_valley.glb")).unwrap();
    let tuning = PilotTuning::load_ron(assets.join("tuning/pilot.ron")).unwrap();
    let mut sim = HeadlessSimulation::new(&scene, tuning);
    let shot = Shot::Undertow;
    shot.prepare_scene(&mut sim, &scene);
    let mut airborne = false;
    let mut landed = None;
    for n in 0..238 {
        let frame = n as f32;
        if shot.tick(frame + 1.).floor() > shot.tick(frame).floor() {
            sim.step(shot.input(n), FIXED_DT);
        }
        let f = sim.active_frame().unwrap();
        assert_eq!(f.kind, FrameModelKind::IronwallSapper);
        assert!((f.position.x + 36.).abs() < 1. && f.position.z < -8.);
        airborne |= !f.grounded && f.position.y > 0.4;
        if airborne && f.grounded && f.position.y < -0.3 {
            landed.get_or_insert(n);
        }
        let eye = shot
            .camera(frame / 237., &sim, Some(f), look(Vec3::ZERO, Vec3::NEG_Z))
            .eye;
        assert!(eye.y > 0.3 && eye.distance(f.position) > 3.);
    }
    assert!(matches!(landed, Some(95..=125)), "touchdown {landed:?}");
    let end = sim.active_frame().unwrap();
    assert!(end.grounded && end.velocity.length() < 0.1);
    assert!(sim.broken_cover().is_empty());
}

#[test]
fn courtyard_cameras_clear_the_street_and_shoot_the_correct_chassis() {
    use orbital_rebellion_engine::{ColliderSpec, PilotTuning, SectorScene};
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let scene = SectorScene::load_glb(assets.join("scenes/colonial_courtyard.glb")).unwrap();
    for (shot, count, kind) in [
        (Shot::SilverStreet, 156, FrameModelKind::Minuteman),
        (Shot::Porcelain, 108, FrameModelKind::Vanguard),
        (Shot::Stormfront, 528, FrameModelKind::Minuteman),
        (Shot::Broadside, 180, FrameModelKind::Minuteman),
        (Shot::Lamplight, 156, FrameModelKind::Vanguard),
        (Shot::BlueHour, 192, FrameModelKind::Vanguard),
        (Shot::Pivot, 218, FrameModelKind::Vanguard),
        (Shot::Brace, 112, FrameModelKind::Vanguard),
    ] {
        let tuning = PilotTuning::load_ron(assets.join("tuning/pilot.ron")).unwrap();
        let mut scene = scene.clone();
        shot.dress_set(&mut scene);
        let mut sim = HeadlessSimulation::new(&scene, tuning);
        shot.prepare_scene(&mut sim, &scene);
        let staged = !matches!(shot, Shot::SilverStreet | Shot::Porcelain);
        assert_eq!(sim.dummies().is_empty(), staged);
        if staged {
            assert!(sim.dropped_weapons().is_empty());
            assert!(sim.dropped_frame_weapons().is_empty());
        }
        let mut live_fire = false;
        for n in 0..count {
            live_fire |= !sim.active_tracers().is_empty();
            let frame = n as f32;
            if shot.tick(frame + 1.).floor() > shot.tick(frame).floor() {
                sim.step(shot.input(n), FIXED_DT);
            }
            let subject = sim.active_frame().unwrap();
            assert_eq!(subject.kind, kind);
            let u = frame / (count - 1) as f32;
            let eye = shot
                .camera(u, &sim, Some(subject), look(Vec3::ZERO, Vec3::NEG_Z))
                .eye;
            assert!(eye.distance(subject.position) > 2.5);
            for wall in &scene.colliders {
                if let ColliderSpec::Cuboid {
                    center,
                    rotation,
                    half_extents,
                } = &wall.spec
                {
                    let local = rotation.inverse() * (eye - *center);
                    assert!(
                        (local.abs() - *half_extents).max_element() > 0.1,
                        "{} at {n}",
                        wall.name
                    );
                }
            }
        }
        match shot {
            Shot::SilverStreet | Shot::Porcelain => {
                assert!((sim.active_frame().unwrap().position.z - 8.).abs() < 1.5)
            }
            Shot::Broadside | Shot::Stormfront | Shot::Brace => assert!(live_fire),
            Shot::Pivot => {
                let frame = sim.active_frame().unwrap();
                assert!((frame.yaw - std::f32::consts::FRAC_PI_2).abs() < 0.01);
                assert!(frame.position.z < 13.5 && frame.position.x < -9.);
            }
            _ => {}
        }
    }
}

#[test]
fn moving_reload_keeps_the_support_hand_free_and_fires_after_seating() {
    use orbital_rebellion_engine::{PilotTuning, SectorScene};
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let mut scene = SectorScene::load_glb(assets.join("scenes/colonial_courtyard.glb")).unwrap();
    let shot = Shot::Reload;
    shot.dress_set(&mut scene);
    let tuning = PilotTuning::load_ron(assets.join("tuning/pilot.ron")).unwrap();
    let mut sim = HeadlessSimulation::new(&scene, tuning);
    shot.prepare_scene(&mut sim, &scene);
    let initial = sim.snapshot().weapon;
    let mut strafed = [false; 2];
    for n in 0..204 {
        if shot.tick(n as f32 + 1.).floor() > shot.tick(n as f32).floor() {
            sim.step(shot.input(n), FIXED_DT);
        }
        assert!(sim.nearby_frame().is_none());
        let pilot = sim.snapshot();
        strafed[0] |= pilot.velocity.x > 3.;
        strafed[1] |= pilot.velocity.x < -3. && pilot.weapon.reload_remaining > 0.;
    }
    assert_eq!(strafed, [true; 2]);
    let end = sim.snapshot().weapon;
    assert_eq!(end.reserve_ammo, initial.reserve_ammo - 3);
    assert_eq!(end.ammo_in_mag, initial.ammo_in_mag - 1);
    assert_eq!(end.reload_remaining, 0.);
}

#[test]
fn traversal_takes_use_both_walls_and_release_the_ledge_and_chimney() {
    use orbital_rebellion_engine::{GrappleAnchorKind, PilotTuning, SectorScene, TraversalState};
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let scene = SectorScene::load_glb(assets.join("scenes/colonial_courtyard.glb")).unwrap();
    for (shot, count) in [
        (Shot::Slide, 116),
        (Shot::WallRun, 140),
        (Shot::Mantle, 138),
        (Shot::Grapple, 134),
    ] {
        let mut sim = HeadlessSimulation::new(
            &scene,
            PilotTuning::load_ron(assets.join("tuning/pilot.ron")).unwrap(),
        );
        shot.prepare(&mut sim);
        let mut contact = false;
        let mut other_wall = false;
        let mut crest = 0_f32;
        for n in 0..count {
            let frame = n as f32;
            // The recorder samples input only when the next integral
            // simulation tick is due, including half-speed close-ups.
            if shot.tick(frame + 1.).floor() == shot.tick(frame).floor() {
                continue;
            }
            sim.step(shot.input(n), FIXED_DT);
            let snap = sim.snapshot();
            crest = crest.max(snap.position.y);
            match (shot, snap.traversal) {
                (Shot::Slide, TraversalState::Sliding) => {
                    contact |= snap.eye_position.y - snap.position.y < 1.2;
                }
                (Shot::WallRun, TraversalState::WallRunning { wall_normal }) => {
                    contact |= wall_normal.x > 0.9 && snap.roll > 0.05;
                    other_wall |= contact && wall_normal.x < -0.9 && snap.roll < -0.05;
                }
                (Shot::Mantle, TraversalState::Mantling)
                | (
                    Shot::Grapple,
                    TraversalState::Grappling {
                        kind: GrappleAnchorKind::Chimney,
                        ..
                    },
                ) => {
                    contact = true;
                }
                _ => {}
            }
        }
        let end = sim.snapshot();
        assert!(contact && end.active_frame_id.is_none());
        match shot {
            Shot::Slide => assert!(end.traversal != TraversalState::Sliding),
            Shot::WallRun => assert!(other_wall),
            Shot::Mantle => assert!(end.grounded && end.position.y >= 3.45),
            Shot::Grapple => assert!(crest >= 8. && end.grapple_target.is_none()),
            _ => unreachable!(),
        }
    }
}

#[cfg(test)]
fn staged_valley(shot: Shot) -> HeadlessSimulation {
    use orbital_rebellion_engine::{PilotTuning, SectorScene};
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let valley = assets.join("scenes/concord_valley.glb");
    let order = shot.maneuver_order().unwrap();
    let mut scene = SectorScene::load_glb(&valley).unwrap();
    order.arrange(&mut scene, &valley).unwrap();
    let mut sim = HeadlessSimulation::new(
        &scene,
        PilotTuning::load_ron(assets.join("tuning/pilot.ron")).unwrap(),
    );
    order.start(&mut sim, &scene).unwrap();
    shot.stage_maneuver(&mut sim);
    sim
}

#[test]
fn vector_dash_changes_direction_without_turning_away_from_the_mill() {
    let shot = Shot::Vector { hud: false };
    let mut sim = staged_valley(shot);
    let mut peak = 0_f32;
    for n in 0..540 {
        sim.step(shot.input(n), FIXED_DT);
        let f = sim.active_frame().unwrap();
        assert_eq!(f.kind, FrameModelKind::Vanguard);
        assert!((f.yaw - std::f32::consts::FRAC_PI_2).abs() < 1e-4);
        peak = peak.max(f.position.y);
        let v = f.velocity;
        match n {
            30 => assert!(f.grounded && f.boosting() && v.z < -20., "{f:?}"),
            128 => assert!(f.grounded && f.boosting() && v.x > 20., "{f:?}"),
            168 => assert!(!f.grounded && v.z < -6., "{f:?}"),
            178 => assert!(f.air_dashing() && v.z > 20., "{f:?}"),
            285 => assert!(f.air_dashing() && v.y > 14. && v.z < -14., "{f:?}"),
            402 => assert!(
                f.air_dashing() && v.y < -11. && v.z > 11. && v.x < -11.,
                "{f:?}"
            ),
            539 => assert!(f.grounded && f.position.y < 0.3, "{f:?}"),
            _ => {}
        }
    }
    assert!(peak > 5.);
}

#[test]
fn skyline_boosts_past_the_carrier_hovers_and_lands_at_the_mill() {
    let shot = Shot::Skyline;
    let mut sim = staged_valley(shot);
    let mut hover = Vec3::ZERO;
    for n in 0..540 {
        sim.step(shot.input(n), FIXED_DT);
        let f = sim.active_frame().unwrap();
        assert_eq!(f.kind, FrameModelKind::Spectre);
        match n {
            60 => assert!(f.grounded && f.boosting() && f.position.x < 56., "{f:?}"),
            150 => assert!(
                f.flying() && f.position.y > 20. && f.velocity.x < -20.,
                "{f:?}"
            ),
            280 => {
                assert!(
                    f.flying() && f.position.y > 32. && f.position.x < -20.,
                    "{f:?}"
                );
                hover = f.position;
            }
            345 => assert!(f.flying() && f.position.distance(hover) < 0.1, "{f:?}"),
            435 => assert!(
                f.flying() && f.velocity.y < -10. && f.velocity.x > 18.,
                "{f:?}"
            ),
            539 => assert!(
                !f.flying() && f.grounded && f.position.length() < 8.,
                "{f:?}"
            ),
            _ => {}
        }
    }
}

#[test]
fn maneuvers_climb_boost_turn_and_land() {
    use orbital_rebellion_engine::{PilotTuning, SectorScene};
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    for (shot, scene_file, hop) in [
        (Shot::Ascent { follow: false }, "colonial_courtyard", 166),
        (Shot::Flank { follow: false }, "coastal_star_fort", 75),
    ] {
        let order = shot.maneuver_order().unwrap();
        let mut scene =
            SectorScene::load_glb(assets.join(format!("scenes/{scene_file}.glb"))).unwrap();
        order
            .arrange(&mut scene, &assets.join("scenes/concord_valley.glb"))
            .unwrap();
        let mut sim = HeadlessSimulation::new(
            &scene,
            PilotTuning::load_ron(assets.join("tuning/pilot.ron")).unwrap(),
        );
        order.start(&mut sim, &scene).unwrap();
        shot.stage_maneuver(&mut sim);
        let mut touchdown = None;
        let mut top_speed = 0_f32;
        for n in 0..264 {
            sim.step(shot.input(n), FIXED_DT);
            let f = sim.active_frame().unwrap();
            top_speed = top_speed.max(f.velocity.with_y(0.).length());
            if n == hop {
                assert!(
                    f.velocity.y > 6. && !f.grounded,
                    "{scene_file} at takeoff: {f:?}"
                );
                if matches!(shot, Shot::Ascent { .. }) {
                    assert!(f.position.y > 3.5, "did not reach the balcony: {f:?}");
                }
            }
            if n > hop && f.grounded {
                touchdown.get_or_insert(n);
            }
        }
        let end = sim.active_frame().unwrap();
        assert!(
            end.grounded && end.position.y < 0.4 && end.yaw > 1.4,
            "{scene_file}: {end:?}"
        );
        assert!(top_speed > 14.);
        let land = touchdown.unwrap();
        assert!(
            (hop + 55..=hop + 63).contains(&land),
            "{scene_file} landed on {land}"
        );
    }
}

#[test]
fn cover_shots_break_both_crates_on_the_score_cue() {
    use orbital_rebellion_engine::{PilotTuning, SectorScene};
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let scene = SectorScene::load_glb(assets.join("scenes/colonial_courtyard.glb")).unwrap();
    for (shot, cue, lane) in [
        (Shot::Crush, 57, "CrateWest"),
        (Shot::Splinter, 55, "CrateEast"),
    ] {
        let tuning = PilotTuning::load_ron(assets.join("tuning/pilot.ron")).unwrap();
        let mut sim = HeadlessSimulation::new(&scene, tuning);
        shot.prepare(&mut sim);
        for frame in 0..=cue + 2 {
            sim.step(shot.input(frame), FIXED_DT);
            if frame + 1 < cue {
                assert!(sim.broken_cover().is_empty());
            }
        }
        assert_eq!(sim.broken_cover().len(), 2);
        assert!(sim.broken_cover().iter().all(|c| c.name.starts_with(lane)));
    }
}

#[cfg(test)]
mod boots;
