//! Fixed-step camera moves for the offline clip recorder. These are enabled
//! only on explicitly named, local smoke runs.
use crate::{
    ActiveSector, CameraView, FrameModelKind, FrameSnapshot, HeadlessSimulation, PilotInput,
};
use glam::{Vec3, vec3};
use orbital_rebellion_engine::{ChassisLoadout, FIXED_DT};

#[derive(Clone, Copy)]
pub enum Shot {
    Hangar(usize),
    Portrait(usize),
    Machinery(FrameModelKind),
    Grip(FrameModelKind),
    Deck,
    Rehearsal,
    Yard,
    Hammer,
    Duel,
    Belt(FrameModelKind),
    Ascent { follow: bool },
    Flank { follow: bool },
    Slide,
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
            ("wall_run", ActiveSector::Courtyard) => Self::WallRun,
            ("mantle", ActiveSector::Courtyard) => Self::Mantle,
            ("grapple", ActiveSector::Courtyard) => Self::Grapple,
            ("dive", ActiveSector::Courtyard) => Self::Dive,
            ("bash", ActiveSector::Courtyard) => Self::GuardStrike,
            ("timber", ActiveSector::Courtyard) => Self::Timber,
            ("brick", ActiveSector::ConcordValley) => Self::Brick,
            ("ironwall", ActiveSector::Courtyard) => Self::Ironwall,
            ("crossing", ActiveSector::ConcordValley) => Self::Crossing,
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
        if self.live_fire() || matches!(self, Self::Lamplight | Self::BlueHour) {
            scene.target_dummies.clear();
            scene.weapon_pickups.clear();
            scene.frame_weapon_pickups.clear();
        }
    }

    fn live_fire(self) -> bool {
        matches!(self, Self::Stormfront | Self::Broadside)
    }

    /// Let the skirmish director run a short encounter down the west lane.
    pub fn prepare_scene(
        self,
        sim: &mut HeadlessSimulation,
        scene: &orbital_rebellion_engine::SectorScene,
    ) {
        if !self.live_fire() {
            if matches!(self, Self::Lamplight | Self::BlueHour) {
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
        if self.pilot_view() {
            let (start, yaw, pitch) = match self {
                // Between the two field pickups, clear of the Frame cannon.
                Self::Slide => (vec3(-0.18, 0.05, 16.2), 0., -0.115),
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
            Self::BlueHour => (vec3(-7.55, 0.06, 15.65), -0.04),
            Self::Timber | Self::Ironwall => (vec3(9., 0.055, 18.), 0.),
            Self::Crossing => (vec3(-36., 0.1, 14.), 0.),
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
            Self::Timber | Self::Brick | Self::Ironwall | Self::Crossing | Self::Smokestack
        );
        let kind = if let Self::Machinery(kind) = self {
            kind
        } else if matches!(self, Self::Porcelain | Self::Lamplight | Self::BlueHour) {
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
        matches!(self, Self::Deck | Self::Yard | Self::Rehearsal)
    }
    pub fn pilot_view(self) -> bool {
        matches!(
            self,
            Self::Slide | Self::WallRun | Self::Mantle | Self::Grapple
        )
    }
    pub fn practice(
        self,
        state: &mut crate::AppState,
        paths: &crate::AssetPaths,
    ) -> Result<(), String> {
        use crate::practice;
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
            _ => return,
        };
        let id = sim.active_frame().unwrap().id;
        sim.set_frame_pose(id, start, 0.);
        sim.sync_pilot_pose_keep_state(start, 0., -0.08);
        for _ in 0..16 {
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

    // Spend two output frames per tick on the belt handoff and short
    // traversal contacts. The simulation itself always runs at 60 Hz.
    pub fn tick(self, frame: f32) -> f32 {
        let extra = |start: f32, end: f32| (frame - start).clamp(0., end - start) * 0.5;
        frame
            - match self {
                Self::Belt(_) => extra(12., 60.) + extra(180., 232.),
                Self::Slide => extra(20., 80.),
                Self::WallRun => extra(2., 98.),
                Self::Mantle => extra(12., 124.),
                Self::Grapple => extra(8., 104.),
                Self::Machinery(_)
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
            Self::Ascent { .. } => PilotInput {
                move_forward: if matches!(frame, 4..=147 | 176..=234) {
                    1.
                } else {
                    0.
                },
                look_delta_x: pan(frame, 142., 173., -686.) + pan(frame, 195., 249., -516.),
                shield_block: (143..181).contains(&frame),
                jump: frame == 166,
                sprint: frame == 179,
                ..Default::default()
            },
            Self::Flank { .. } => PilotInput {
                move_forward: if (5..174).contains(&frame) { 1. } else { 0. },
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
            | Self::Grip(_)
            | Self::Slide
            | Self::WallRun
            | Self::Mantle
            | Self::Grapple => default,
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
fn shots_are_scoped_to_their_sectors() {
    for (name, sector) in [
        ("gaslight", ActiveSector::Courtyard),
        ("millrace", ActiveSector::ConcordValley),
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
            Shot::Broadside | Shot::Stormfront => assert!(live_fire),
            _ => {}
        }
    }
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
