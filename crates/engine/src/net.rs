use std::collections::{HashMap, VecDeque};
use std::net::{SocketAddr, UdpSocket};
use std::ops::{Deref, DerefMut};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use glam::Vec3;
use renet::{
    ClientId, ConnectionConfig, DefaultChannel, RenetClient, RenetServer, ServerEvent,
};
use renet_netcode::{
    ClientAuthentication, NetcodeClientTransport, NetcodeServerTransport, ServerAuthentication,
    ServerConfig,
};
use serde::{Deserialize, Serialize};

use crate::combat::{WeaponKind, WeaponState, ray_aabb_toi};
use crate::frame::{ChassisPowerState, Faction, FrameModelKind, LanternCoreId};
use crate::frame_combat::{ArmSide, FrameCombatEvent, LimbSocket};
use crate::hangar::ChassisLoadout;
use crate::knox::KnoxPosture;
use crate::scene::{CapturePointId, SectorScene};
use crate::sim::{CombatHitTarget, HeadlessSimulation, frame_weapon_tracer};
use crate::skirmish::{
    BOT_FRAME_FIRE_INTERVAL_SEC, INFANTRY_FIRE_RANGE, MatchOutcome, PILOT_MAX_HEALTH,
    PILOT_RESPAWN_DURATION_SEC, PILOT_TICKET_COST, SkirmishConfig, SkirmishEvent, TacticalCommand,
};
use crate::traversal::look_direction;

pub const PROTOCOL_ID: u64 = 0x4F52_4252_4542_0001;
pub const MAX_HUMAN_PLAYERS: usize = 4;
pub const MAX_REMOTE_CLIENTS: usize = MAX_HUMAN_PLAYERS - 1;
pub const SNAPSHOT_INTERVAL_TICKS: u64 = 3; // 20 Hz snapshots from 60 Hz simulation
pub const SNAPSHOT_INTERVAL_SEC: f32 = SNAPSHOT_INTERVAL_TICKS as f32 / 60.0;
pub const MILITIA_SPAWN_PAD: Vec3 = Vec3::new(-68.0, 0.2, 0.0);
pub const CROWN_SPAWN_PAD: Vec3 = Vec3::new(62.0, 0.2, 0.0);
pub const FRAME_DROP_COOLDOWN_SEC: f32 = 15.0;
pub const MAX_DISPLAY_NAME_LEN: usize = 32;
pub const MAX_RECONNECT_KEY_LEN: usize = 64;
pub const MAX_REMEMBERED_PLAYERS: usize = 64;
const FRAME_INTERACT_RANGE: f32 = 7.5;
const STARTING_CHASSIS_OFFSET_X: f32 = 4.5;
const INFANTRY_VS_PILOT_INTERVAL_SEC: f32 = 0.90;
const INFANTRY_VS_PILOT_DAMAGE: f32 = 9.0;
const BOT_FRAME_VS_PILOT_DAMAGE: f32 = 18.0;
const BOT_FRAME_ENGAGE_RANGE: f32 = 45.0;
const PILOT_HIT_HALF_WIDTH: f32 = 0.48;
const PILOT_HIT_HEIGHT: f32 = 1.85;
const PILOT_EYE_HEIGHT: f32 = 1.60;

/// Optional Barn Hangar refit loadout transmitted for Continental Militia deployments.
pub type HangarNetLoadout = ChassisLoadout;

/// High-level lifecycle phase of a multiplayer Sector skirmish session.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum MatchPhase {
    #[default]
    StagingLobby,
    ActiveMatch,
    MatchEnded,
}

/// Unique identifier for a connected human Pilot (`1` = Host, `2..=4` = Clients).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PlayerId(pub u64);

/// Returns the default offline display name for a human Pilot slot.
pub fn default_pilot_display_name(player_id: PlayerId) -> String {
    match player_id.0 {
        1 => "Host".to_string(),
        id => format!("Pilot {id}"),
    }
}

/// Strips control characters, trims whitespace, bounds length, and falls back to the slot label.
pub fn sanitize_display_name(raw: &str, fallback_pid: PlayerId) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .chars()
        .take(MAX_DISPLAY_NAME_LEN)
        .collect();
    if cleaned.is_empty() {
        default_pilot_display_name(fallback_pid)
    } else {
        cleaned
    }
}

fn sanitize_reconnect_key(raw: &str) -> Option<String> {
    let cleaned: String = raw
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .chars()
        .take(MAX_RECONNECT_KEY_LEN)
        .collect();
    (!cleaned.is_empty()).then_some(cleaned)
}

/// Clamps Story-exclusive `Prototype` Frame requests to `Minuteman` in Multiplayer Skirmish.
pub fn clamp_multiplayer_frame(kind: FrameModelKind) -> FrameModelKind {
    if kind == FrameModelKind::Prototype {
        FrameModelKind::Minuteman
    } else {
        kind
    }
}

/// Returns the default Assault variant for `faction`.
pub fn default_frame_for_faction(faction: Faction) -> FrameModelKind {
    match faction {
        Faction::ContinentalMilitia => FrameModelKind::Minuteman,
        Faction::OrbitalCrown => FrameModelKind::Vanguard,
    }
}

/// Clamps `Prototype` to `Minuteman` and resets to `faction`'s default Assault variant if misaligned.
pub fn normalize_frame_for_faction(faction: Faction, requested: FrameModelKind) -> FrameModelKind {
    let clamped = clamp_multiplayer_frame(requested);
    if clamped.faction() == faction {
        clamped
    } else {
        default_frame_for_faction(faction)
    }
}

/// Returns the faction staging pad offset along Z so teammates never spawn overlapping.
pub fn faction_spawn_pad(faction: Faction, slot_index: usize) -> Vec3 {
    let base = match faction {
        Faction::ContinentalMilitia => MILITIA_SPAWN_PAD,
        Faction::OrbitalCrown => CROWN_SPAWN_PAD,
    };
    let z_offset = match slot_index {
        0 => 0.0,
        1 => 8.0,
        2 => -8.0,
        _ => (slot_index as f32 - 1.5) * 8.0,
    };
    base + Vec3::new(0.0, 0.0, z_offset)
}

fn faction_facing_yaw(faction: Faction) -> f32 {
    match faction {
        // Yaw = -PI/2 -> forward +X (East toward Concord Valley center).
        Faction::ContinentalMilitia => -std::f32::consts::FRAC_PI_2,
        // Yaw = +PI/2 -> forward -X (West toward Concord Valley center).
        Faction::OrbitalCrown => std::f32::consts::FRAC_PI_2,
    }
}

fn starting_chassis_pos(pad: Vec3, faction: Faction) -> Vec3 {
    let dx = match faction {
        Faction::ContinentalMilitia => STARTING_CHASSIS_OFFSET_X,
        Faction::OrbitalCrown => -STARTING_CHASSIS_OFFSET_X,
    };
    pad + Vec3::new(dx, 0.0, 0.0)
}

fn default_weapon_for_faction(faction: Faction) -> WeaponKind {
    match faction {
        Faction::ContinentalMilitia => WeaponKind::M76MinutemanRifle,
        Faction::OrbitalCrown => WeaponKind::CrownCoilCarbine,
    }
}

/// Serializable player input frame sent at `60 Hz` over unreliable UDP / relay channel.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct NetInputFrame {
    pub move_forward: f32,
    pub move_right: f32,
    pub yaw: f32,
    pub pitch: f32,
    pub sprint: bool,
    pub jump: bool,
    pub wall_run: bool,
    pub grapple: bool,
    pub frame_dash: bool,
    pub interact_frame: bool,
    pub eject: bool,
    pub extract_core: bool,
    pub fire: bool,
    pub reload: bool,
    pub shield_block: bool,
    pub graft: bool,
    pub posture_order: Option<KnoxPosture>,
    pub order_zone: Option<CapturePointId>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ClientInputPacket {
    pub seq: u32,
    pub input: NetInputFrame,
}

/// Independent personal Lantern Core ownership record per human Pilot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum NetCoreOwnership {
    CarriedByPilot,
    PilotedFrame(u32),
    AutonomousFrame(u32),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LobbyPlayerSummary {
    pub player_id: PlayerId,
    pub display_name: String,
    pub faction: Faction,
    pub selected_frame: FrameModelKind,
    pub ready: bool,
    pub hello_received: bool,
}

/// Reliable ordered client-to-host lobby identity and selection messages.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ClientControlMessage {
    LobbyHello {
        display_name: String,
        reconnect_key: String,
        hangar_loadout: Option<HangarNetLoadout>,
    },
    LobbyUpdateSelection {
        faction: Faction,
        selected_frame: FrameModelKind,
        ready: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlayerNetState {
    pub player_id: PlayerId,
    pub display_name: String,
    pub faction: Faction,
    pub selected_frame: FrameModelKind,
    pub ready: bool,
    pub deployed: bool,
    pub ack_seq: u32,
    pub position: [f32; 3],
    pub velocity: [f32; 3],
    pub yaw: f32,
    pub core_id: LanternCoreId,
    pub core_state: NetCoreOwnership,
    pub posture: KnoxPosture,
    pub active_frame_id: Option<u32>,
    pub health: f32,
    pub downed: bool,
    pub respawn_timer_sec: f32,
    pub frame_drop_cooldown_sec: f32,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct FrameNetState {
    pub id: u32,
    pub kind: FrameModelKind,
    pub position: [f32; 3],
    pub yaw: f32,
    pub power_core: Option<LanternCoreId>,
    pub core_armor: f32,
    pub max_core_armor: f32,
    pub downed: bool,
    pub severed_mask: u8,
    pub grafted_left_origin: Option<FrameModelKind>,
    pub grafted_right_origin: Option<FrameModelKind>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct ZoneNetState {
    pub id: CapturePointId,
    pub control: f32,
    pub owner: Option<Faction>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct InfantryNetState {
    pub id: u32,
    pub faction: Faction,
    pub position: [f32; 3],
    pub yaw: f32,
    pub alive: bool,
}

/// Authoritative `20 Hz` world snapshot broadcast by the Host.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AuthoritativeSnapshotPacket {
    pub tick: u64,
    pub match_round: u32,
    pub phase: MatchPhase,
    pub militia_tickets: f32,
    pub crown_tickets: f32,
    pub outcome: MatchOutcome,
    pub players: Vec<PlayerNetState>,
    pub frames: Vec<FrameNetState>,
    pub zones: Vec<ZoneNetState>,
    pub infantry: Vec<InfantryNetState>,
    pub alive_infantry_count: u16,
    pub active_debris_count: u16,
}

/// Reliable ordered domain events synchronized across all connected peers.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ReliableNetEvent {
    PlayerAssigned {
        player_id: PlayerId,
        core_id: LanternCoreId,
        spawn_pos: [f32; 3],
    },
    LobbyStateSync {
        phase: MatchPhase,
        match_round: u32,
        roster: Vec<LobbyPlayerSummary>,
    },
    LimbSeveredSync {
        frame_id: u32,
        socket: LimbSocket,
        origin_kind: FrameModelKind,
        seed: u32,
        impulse: [f32; 3],
    },
    FieldGraftCompletedSync {
        frame_id: u32,
        side: ArmSide,
        origin_kind: FrameModelKind,
    },
    CoreTransferredSync {
        player_id: PlayerId,
        core_id: LanternCoreId,
        target_frame_id: Option<u32>,
        auto_recalled: bool,
    },
    ZoneCapturedSync {
        zone: CapturePointId,
        owner: Option<Faction>,
    },
    MatchEndedSync {
        winner: Faction,
    },
    HostClosing {
        reason: String,
    },
}

/// Cosmetic detached debris spawned deterministically on clients from `LimbSeveredSync`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CosmeticDebrisRecord {
    pub frame_id: u32,
    pub socket: LimbSocket,
    pub origin_kind: FrameModelKind,
    pub seed: u32,
    pub impulse: Vec3,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SyncedGraftRecord {
    pub frame_id: u32,
    pub side: ArmSide,
    pub origin_kind: FrameModelKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SyncedCoreEvent {
    pub player_id: PlayerId,
    pub core_id: LanternCoreId,
    pub target_frame_id: Option<u32>,
    pub auto_recalled: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SyncedZoneCapture {
    pub zone: CapturePointId,
    pub owner: Option<Faction>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClientConnectionState {
    Connecting,
    Connected {
        player_id: PlayerId,
        core_id: LanternCoreId,
    },
    ReturnedToMenu {
        reason: String,
    },
}

#[derive(Clone, Debug)]
struct RememberedLobbyPref {
    display_name: String,
    faction: Faction,
    selected_frame: FrameModelKind,
    hangar_loadout: Option<HangarNetLoadout>,
}

struct HostedPlayer {
    player_id: PlayerId,
    display_name: String,
    reconnect_key: Option<String>,
    hello_received: bool,
    faction: Faction,
    selected_frame: FrameModelKind,
    ready: bool,
    hangar_loadout: Option<HangarNetLoadout>,
    deployed: bool,
    spawn_slot: usize,
    position: Vec3,
    velocity: Vec3,
    yaw: f32,
    ack_seq: u32,
    latest_input: NetInputFrame,
    core_id: LanternCoreId,
    core_state: NetCoreOwnership,
    posture: KnoxPosture,
    active_frame_id: Option<u32>,
    personal_frame_id: Option<u32>,
    health: f32,
    downed: bool,
    respawn_timer_sec: f32,
    frame_drop_cooldown_sec: f32,
    weapon: WeaponState,
    fire_held_last_tick: bool,
    graft_held_last_tick: bool,
    frame_fire_cooldown: f32,
}

fn integrate_movement(pos: &mut Vec3, vel: &mut Vec3, input: &NetInputFrame, dt: f32) {
    let (sin_y, cos_y) = input.yaw.sin_cos();
    let fwd = Vec3::new(-sin_y, 0.0, -cos_y);
    let right = Vec3::new(cos_y, 0.0, -sin_y);
    let mut wish = fwd * input.move_forward + right * input.move_right;
    if wish.length_squared() > 1e-6 {
        wish = wish.normalize();
    }
    let speed = if input.frame_dash {
        20.0
    } else if input.sprint {
        9.2
    } else {
        6.2
    };
    vel.x = wish.x * speed;
    vel.z = wish.z * speed;
    if input.wall_run || input.grapple {
        vel.y = 3.2;
    } else if input.jump && pos.y <= 0.25 {
        vel.y = 7.8;
    } else if pos.y > 0.2 {
        vel.y -= 20.0 * dt;
    } else {
        vel.y = 0.0;
    }
    *pos += *vel * dt;
    if pos.y < 0.2 {
        pos.y = 0.2;
        vel.y = 0.0;
    }
}

fn apply_movement_input(p: &mut HostedPlayer, input: &NetInputFrame, dt: f32) {
    p.yaw = input.yaw;
    if let Some(posture) = input.posture_order {
        p.posture = posture;
    }
    integrate_movement(&mut p.position, &mut p.velocity, input, dt);
}

fn now_epoch() -> Duration {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
}

/// Transport-independent host protocol core shared by UDP loopback and Steam P2P relay.
pub struct HostSessionCore {
    pub server: RenetServer,
    pub sim: HeadlessSimulation,
    initial_scene: SectorScene,
    initial_config: SkirmishConfig,
    phase: MatchPhase,
    match_round: u32,
    players: Vec<HostedPlayer>,
    client_to_player: HashMap<ClientId, PlayerId>,
    remembered_players: HashMap<String, RememberedLobbyPref>,
    inf_attack_timers: HashMap<u32, f32>,
    bot_attack_timers: HashMap<u32, f32>,
    next_player_id: u64,
    next_fallback_key: u64,
    tick: u64,
    debris_seed_counter: u32,
}

impl HostSessionCore {
    pub fn new(scene: &SectorScene, mut sim: HeadlessSimulation, config: SkirmishConfig) -> Self {
        sim.enable_skirmish(scene, config);
        sim.set_extra_pilots(&[]);
        let host_id = PlayerId(1);
        let host_faction = config.pilot_faction;
        let host_frame = default_frame_for_faction(host_faction);
        let host_weapon =
            WeaponState::from_spec(sim.weapons().spec(default_weapon_for_faction(host_faction)));
        let host_player = HostedPlayer {
            player_id: host_id,
            display_name: default_pilot_display_name(host_id),
            reconnect_key: None,
            hello_received: true,
            faction: host_faction,
            selected_frame: host_frame,
            ready: false,
            hangar_loadout: None,
            deployed: false,
            spawn_slot: 0,
            position: faction_spawn_pad(host_faction, 0),
            velocity: Vec3::ZERO,
            yaw: faction_facing_yaw(host_faction),
            ack_seq: 0,
            latest_input: NetInputFrame::default(),
            core_id: LanternCoreId(1),
            core_state: NetCoreOwnership::CarriedByPilot,
            posture: KnoxPosture::Follow,
            active_frame_id: None,
            personal_frame_id: None,
            health: PILOT_MAX_HEALTH,
            downed: false,
            respawn_timer_sec: 0.0,
            frame_drop_cooldown_sec: 0.0,
            weapon: host_weapon,
            fire_held_last_tick: false,
            graft_held_last_tick: false,
            frame_fire_cooldown: 0.0,
        };
        Self {
            server: RenetServer::new(ConnectionConfig::default()),
            sim,
            initial_scene: scene.clone(),
            initial_config: config,
            phase: MatchPhase::StagingLobby,
            match_round: 0,
            players: vec![host_player],
            client_to_player: HashMap::new(),
            remembered_players: HashMap::new(),
            inf_attack_timers: HashMap::new(),
            bot_attack_timers: HashMap::new(),
            next_player_id: 2,
            next_fallback_key: 1,
            tick: 0,
            debris_seed_counter: 1,
        }
    }

    pub fn match_phase(&self) -> MatchPhase {
        self.phase
    }

    pub fn match_round(&self) -> u32 {
        self.match_round
    }

    pub fn connected_player_count(&self) -> usize {
        self.players.len()
    }

    pub fn player_state(&self, player_id: PlayerId) -> Option<PlayerNetState> {
        self.players
            .iter()
            .find(|p| p.player_id == player_id)
            .map(hosted_to_net)
    }

    pub fn all_players(&self) -> Vec<PlayerNetState> {
        self.players.iter().map(hosted_to_net).collect()
    }

    pub fn lobby_roster(&self) -> Vec<LobbyPlayerSummary> {
        self.players.iter().map(hosted_to_lobby_summary).collect()
    }

    /// Configures identity and optional Continental Militia Barn Hangar refit for the Host or a player.
    pub fn set_player_identity(
        &mut self,
        player_id: PlayerId,
        display_name: &str,
        reconnect_key: Option<&str>,
        hangar_loadout: Option<HangarNetLoadout>,
    ) {
        let Some(p_idx) = self.players.iter().position(|p| p.player_id == player_id) else {
            return;
        };
        let requested_key = reconnect_key.and_then(sanitize_reconnect_key);
        let safe_key = match requested_key {
            Some(k) if self.is_reconnect_key_in_use(&k, player_id) => {
                Some(self.allocate_fallback_reconnect_key(player_id))
            }
            other => other,
        };
        let player = &mut self.players[p_idx];
        player.display_name = sanitize_display_name(display_name, player_id);
        player.reconnect_key = safe_key;
        player.hangar_loadout = hangar_loadout.map(sanitize_hangar_loadout);
        self.remember_player_pref(player_id);
        self.broadcast_lobby_state();
    }

    /// Updates a player's chosen faction, starting Frame (clamped/normalized), and ready flag.
    pub fn update_player_lobby_selection(
        &mut self,
        player_id: PlayerId,
        faction: Faction,
        selected_frame: FrameModelKind,
        ready: bool,
    ) {
        if self.phase != MatchPhase::StagingLobby {
            return;
        }
        let Some(player) = self.players.iter_mut().find(|p| p.player_id == player_id) else {
            return;
        };
        player.faction = faction;
        player.selected_frame = normalize_frame_for_faction(faction, selected_frame);
        player.ready = ready;
        self.remember_player_pref(player_id);
        self.broadcast_lobby_state();
    }

    fn is_reconnect_key_in_use(&self, key: &str, exclude_pid: PlayerId) -> bool {
        self.players
            .iter()
            .any(|p| p.player_id != exclude_pid && p.reconnect_key.as_deref() == Some(key))
    }

    fn allocate_fallback_reconnect_key(&mut self, pid: PlayerId) -> String {
        loop {
            let n = self.next_fallback_key;
            self.next_fallback_key = self.next_fallback_key.wrapping_add(1).max(1);
            let candidate = format!("fallback-{}-{n}", pid.0);
            if !self.remembered_players.contains_key(&candidate)
                && !self
                    .players
                    .iter()
                    .any(|p| p.reconnect_key.as_deref() == Some(candidate.as_str()))
            {
                return candidate;
            }
        }
    }

    fn next_free_spawn_slot(
        &self,
        faction: Faction,
        exclude_pid: Option<PlayerId>,
        deployed_only: bool,
    ) -> usize {
        let mut slot = 0usize;
        while self.players.iter().any(|p| {
            Some(p.player_id) != exclude_pid
                && p.faction == faction
                && (!deployed_only || p.deployed)
                && p.spawn_slot == slot
        }) {
            slot += 1;
        }
        slot
    }

    fn remember_player_pref(&mut self, player_id: PlayerId) {
        let Some(p) = self.players.iter().find(|p| p.player_id == player_id) else {
            return;
        };
        let Some(key) = p.reconnect_key.clone() else {
            return;
        };
        if !self.remembered_players.contains_key(&key)
            && self.remembered_players.len() >= MAX_REMEMBERED_PLAYERS
            && let Some(evict_key) = self
                .remembered_players
                .keys()
                .find(|k| !self.players.iter().any(|pl| pl.reconnect_key.as_ref() == Some(*k)))
                .cloned()
        {
            self.remembered_players.remove(&evict_key);
        }
        let pref = RememberedLobbyPref {
            display_name: p.display_name.clone(),
            faction: p.faction,
            selected_frame: p.selected_frame,
            hangar_loadout: p.hangar_loadout.clone(),
        };
        self.remembered_players.insert(key, pref);
    }

    fn allocate_core_id(&self) -> LanternCoreId {
        let mut candidate = self.next_player_id as u32;
        let frames = self.sim.frames();
        loop {
            let id = LanternCoreId(candidate);
            let used_by_player = self.players.iter().any(|p| p.core_id == id);
            let used_by_frame = frames
                .iter()
                .any(|f| matches!(f.power, ChassisPowerState::Powered { core } if core == id));
            if !used_by_player && !used_by_frame {
                return id;
            }
            candidate = candidate.wrapping_add(1).max(1);
        }
    }

    fn broadcast_lobby_state(&mut self) {
        let ev = ReliableNetEvent::LobbyStateSync {
            phase: self.phase,
            match_round: self.match_round,
            roster: self.lobby_roster(),
        };
        self.broadcast_reliable(&ev);
    }

    fn broadcast_snapshot_now(&mut self) {
        if let Some(snap) = self.build_snapshot()
            && let Ok(bytes) = serde_json::to_vec(&snap)
        {
            self.server
                .broadcast_message(DefaultChannel::Unreliable, bytes);
        }
    }

    fn deploy_single_player(&mut self, player_id: PlayerId, slot_index: usize) {
        let Some(p_idx) = self.players.iter().position(|p| p.player_id == player_id) else {
            return;
        };
        if self.players[p_idx].deployed {
            return;
        }
        let faction = self.players[p_idx].faction;
        let selected_frame = normalize_frame_for_faction(faction, self.players[p_idx].selected_frame);
        let loadout_opt = self.players[p_idx].hangar_loadout.clone();
        let pad = faction_spawn_pad(faction, slot_index);
        let facing_yaw = faction_facing_yaw(faction);
        let chassis_pos = starting_chassis_pos(pad, faction);
        let starting_weapon =
            WeaponState::from_spec(self.sim.weapons().spec(default_weapon_for_faction(faction)));

        self.players[p_idx].selected_frame = selected_frame;
        self.players[p_idx].spawn_slot = slot_index;
        self.players[p_idx].position = pad;
        self.players[p_idx].velocity = Vec3::ZERO;
        self.players[p_idx].yaw = facing_yaw;
        self.players[p_idx].deployed = true;
        self.players[p_idx].health = PILOT_MAX_HEALTH;
        self.players[p_idx].downed = false;
        self.players[p_idx].respawn_timer_sec = 0.0;
        self.players[p_idx].frame_drop_cooldown_sec = 0.0;
        self.players[p_idx].weapon = starting_weapon;
        self.players[p_idx].fire_held_last_tick = false;
        self.players[p_idx].graft_held_last_tick = false;
        self.players[p_idx].frame_fire_cooldown = 0.0;

        let frame_id = self.spawn_chassis_for_player(
            selected_frame,
            faction,
            loadout_opt.as_ref(),
            chassis_pos,
            facing_yaw,
        );
        self.players[p_idx].personal_frame_id = Some(frame_id);

        let core_id = self.players[p_idx].core_id;
        let _ = self.assign_player_frame(player_id, frame_id, false);
        if player_id == PlayerId(1) {
            self.sim.sync_pilot_pose_keep_state(pad, facing_yaw, 0.0);
            self.sim.set_pilot_has_core(None);
        }
        if let Some((&cid, _)) = self
            .client_to_player
            .iter()
            .find(|(_, pid)| **pid == player_id)
        {
            let msg = ReliableNetEvent::PlayerAssigned {
                player_id,
                core_id,
                spawn_pos: pad.to_array(),
            };
            if let Ok(bytes) = serde_json::to_vec(&msg) {
                self.server
                    .send_message(cid, DefaultChannel::ReliableOrdered, bytes);
            }
        }
    }

    /// Transitions from `StagingLobby` into `ActiveMatch`, deploying all connected Pilots beside
    /// their chosen starting Tactical Frames at their faction staging pads.
    pub fn deploy_match(&mut self) {
        if self.phase != MatchPhase::StagingLobby {
            return;
        }
        self.phase = MatchPhase::ActiveMatch;
        let order: Vec<(PlayerId, Faction)> = self
            .players
            .iter()
            .map(|p| (p.player_id, p.faction))
            .collect();
        let mut militia_slot = 0usize;
        let mut crown_slot = 0usize;
        for (pid, faction) in order {
            let slot = match faction {
                Faction::ContinentalMilitia => {
                    let s = militia_slot;
                    militia_slot += 1;
                    s
                }
                Faction::OrbitalCrown => {
                    let s = crown_slot;
                    crown_slot += 1;
                    s
                }
            };
            self.deploy_single_player(pid, slot);
        }
        self.broadcast_lobby_state();
        self.broadcast_snapshot_now();
    }

    fn spawn_chassis_for_player(
        &mut self,
        selected_frame: FrameModelKind,
        faction: Faction,
        loadout_opt: Option<&HangarNetLoadout>,
        chassis_pos: Vec3,
        facing_yaw: f32,
    ) -> u32 {
        let clamped_kind = normalize_frame_for_faction(faction, selected_frame);
        let frame_id = self.sim.spawn_frame(clamped_kind, chassis_pos, facing_yaw);
        if faction == Faction::ContinentalMilitia
            && let Some(loadout) = loadout_opt
            && clamp_multiplayer_frame(loadout.base_kind) == clamped_kind
            && clamped_kind.faction() == Faction::ContinentalMilitia
        {
            let mut sanitized = sanitize_hangar_loadout(loadout.clone());
            sanitized.base_kind = clamped_kind;
            let _ = self.sim.apply_chassis_loadout(frame_id, &sanitized);
        }
        self.sim.set_frame_owner_faction(frame_id, Some(faction));
        frame_id
    }

    /// Resets match tickets, Sector control points, Tactical Frames, and ready flags back to
    /// `StagingLobby` for a rematch while keeping every connected Pilot's identity, faction,
    /// selected Frame, reconnect key, and personal Lantern Core intact.
    pub fn return_to_lobby(&mut self) {
        if self.phase == MatchPhase::StagingLobby {
            return;
        }
        self.phase = MatchPhase::StagingLobby;
        self.match_round = self.match_round.wrapping_add(1);
        self.sim
            .reset_for_rematch(&self.initial_scene, self.initial_config);
        self.inf_attack_timers.clear();
        self.bot_attack_timers.clear();
        let weapons = self.sim.weapons().clone();
        let mut militia_slot = 0usize;
        let mut crown_slot = 0usize;
        for p in &mut self.players {
            let slot = match p.faction {
                Faction::ContinentalMilitia => {
                    let s = militia_slot;
                    militia_slot += 1;
                    s
                }
                Faction::OrbitalCrown => {
                    let s = crown_slot;
                    crown_slot += 1;
                    s
                }
            };
            p.ready = false;
            p.deployed = false;
            p.spawn_slot = slot;
            p.position = faction_spawn_pad(p.faction, slot);
            p.velocity = Vec3::ZERO;
            p.yaw = faction_facing_yaw(p.faction);
            p.latest_input = NetInputFrame::default();
            p.core_state = NetCoreOwnership::CarriedByPilot;
            p.active_frame_id = None;
            p.personal_frame_id = None;
            p.health = PILOT_MAX_HEALTH;
            p.downed = false;
            p.respawn_timer_sec = 0.0;
            p.frame_drop_cooldown_sec = 0.0;
            p.weapon = WeaponState::from_spec(weapons.spec(default_weapon_for_faction(p.faction)));
            p.fire_held_last_tick = false;
            p.graft_held_last_tick = false;
            p.frame_fire_cooldown = 0.0;
        }
        self.broadcast_lobby_state();
        self.broadcast_snapshot_now();
    }

    /// Assigns `frame_id` to `player_id`'s personal Lantern Core (autonomous or piloted).
    pub fn assign_player_frame(
        &mut self,
        player_id: PlayerId,
        frame_id: u32,
        piloted: bool,
    ) -> Result<(), String> {
        let Some(p_idx) = self.players.iter().position(|p| p.player_id == player_id) else {
            return Err(format!("unknown player {player_id:?}"));
        };
        let (core_id, faction, old_core_frame, old_personal_frame) = {
            let player = &self.players[p_idx];
            let old_core_frame = match player.core_state {
                NetCoreOwnership::AutonomousFrame(old_id)
                | NetCoreOwnership::PilotedFrame(old_id)
                    if old_id != frame_id =>
                {
                    Some(old_id)
                }
                _ => None,
            };
            let old_personal_frame = player
                .personal_frame_id
                .filter(|&old_id| old_id != frame_id);
            (player.core_id, player.faction, old_core_frame, old_personal_frame)
        };

        // Release any previous Chassis A != B so one Lantern Core never exists in two Frames.
        let mut released_ids: Vec<u32> = Vec::new();
        if let Some(old_id) = old_core_frame {
            released_ids.push(old_id);
        }
        if let Some(old_id) = old_personal_frame
            && !released_ids.contains(&old_id)
        {
            released_ids.push(old_id);
        }
        let mut emitted_release = false;
        for old_id in released_ids {
            let old_frame = self.sim.frames().into_iter().find(|f| f.id == old_id);
            self.sim.set_frame_occupied(old_id, false);
            if old_frame.is_some_and(|f| {
                matches!(f.power, ChassisPowerState::Powered { core } if core == core_id)
            }) {
                self.sim.set_frame_power(old_id, ChassisPowerState::Inert);
                emitted_release = true;
            }
            self.sim.set_frame_owner_faction(old_id, None);
        }
        if emitted_release {
            self.broadcast_reliable(&ReliableNetEvent::CoreTransferredSync {
                player_id,
                core_id,
                target_frame_id: None,
                auto_recalled: false,
            });
        }

        let player = &mut self.players[p_idx];
        player.personal_frame_id = Some(frame_id);
        player.active_frame_id = piloted.then_some(frame_id);
        player.core_state = if piloted {
            NetCoreOwnership::PilotedFrame(frame_id)
        } else {
            NetCoreOwnership::AutonomousFrame(frame_id)
        };
        self.sim.set_frame_owner_faction(frame_id, Some(faction));
        self.sim
            .set_frame_power(frame_id, ChassisPowerState::Powered { core: core_id });
        self.sim.set_frame_occupied(frame_id, piloted);
        self.broadcast_reliable(&ReliableNetEvent::CoreTransferredSync {
            player_id,
            core_id,
            target_frame_id: Some(frame_id),
            auto_recalled: false,
        });
        Ok(())
    }

    /// Destroys a Frame on the Host, triggering reliable cosmetic debris + personal Core auto-recall.
    pub fn destroy_frame_and_sync(&mut self, frame_id: u32) {
        let Some(frame) = self.sim.frames().into_iter().find(|f| f.id == frame_id) else {
            return;
        };
        let already_downed = self
            .sim
            .frame_combat_snapshots()
            .into_iter()
            .find(|c| c.frame_id == frame_id)
            .is_some_and(|c| c.downed);
        if already_downed {
            return;
        }
        self.sim.damage_frame_limb(frame_id, LimbSocket::Core, 9999.0);
        self.broadcast_limb_severed(frame_id, LimbSocket::Core, frame.kind, [2.5, 5.2, -1.8]);
        self.on_frame_downed(frame_id);
    }

    fn on_frame_downed(&mut self, frame_id: u32) {
        let mut recalled = Vec::new();
        let active_match = self.phase == MatchPhase::ActiveMatch;
        for p in &mut self.players {
            let owned = p.personal_frame_id == Some(frame_id);
            let piloted = p.active_frame_id == Some(frame_id)
                || matches!(p.core_state, NetCoreOwnership::PilotedFrame(fid) if fid == frame_id);
            let auto = matches!(p.core_state, NetCoreOwnership::AutonomousFrame(fid) if fid == frame_id);
            if piloted {
                p.active_frame_id = None;
                p.core_state = NetCoreOwnership::CarriedByPilot;
                p.velocity.y = 11.0;
                recalled.push((p.player_id, p.core_id));
            } else if auto {
                p.active_frame_id = None;
                p.core_state = NetCoreOwnership::CarriedByPilot;
                recalled.push((p.player_id, p.core_id));
            }
            if owned || piloted || auto {
                p.personal_frame_id = None;
                if p.deployed && active_match {
                    p.frame_drop_cooldown_sec = FRAME_DROP_COOLDOWN_SEC;
                }
            }
        }
        self.sim.set_frame_owner_faction(frame_id, None);
        for (player_id, core_id) in recalled {
            self.broadcast_reliable(&ReliableNetEvent::CoreTransferredSync {
                player_id,
                core_id,
                target_frame_id: None,
                auto_recalled: true,
            });
        }
    }

    /// Applies authoritative damage to a human Pilot, enforcing friendly fire off and deducting
    /// `PILOT_TICKET_COST` from the downed Pilot's faction.
    pub fn damage_player(
        &mut self,
        target_id: PlayerId,
        damage: f32,
        attacker_faction: Option<Faction>,
    ) -> bool {
        if self.phase != MatchPhase::ActiveMatch || damage <= 0.0 {
            return false;
        }
        let Some(p_idx) = self.players.iter().position(|p| p.player_id == target_id) else {
            return false;
        };
        if self.players[p_idx].downed {
            return false;
        }
        let target_faction = self.players[p_idx].faction;
        if attacker_faction == Some(target_faction) {
            return false;
        }
        let p = &mut self.players[p_idx];
        p.health = (p.health - damage).max(0.0);
        if p.health <= 0.0 {
            p.downed = true;
            p.respawn_timer_sec = PILOT_RESPAWN_DURATION_SEC;
            p.velocity = Vec3::ZERO;
            p.graft_held_last_tick = false;
            if let Some(fid) = p.active_frame_id.take() {
                p.core_state = NetCoreOwnership::AutonomousFrame(fid);
                self.sim.set_frame_occupied(fid, false);
                self.sim.set_frame_shield_raised(fid, false);
                self.sim.cancel_frame_graft(fid);
            }
            self.sim
                .deduct_faction_tickets(target_faction, PILOT_TICKET_COST);
        }
        true
    }

    fn broadcast_limb_severed(
        &mut self,
        frame_id: u32,
        socket: LimbSocket,
        origin_kind: FrameModelKind,
        impulse: [f32; 3],
    ) {
        self.debris_seed_counter = self.debris_seed_counter.wrapping_add(1);
        self.broadcast_reliable(&ReliableNetEvent::LimbSeveredSync {
            frame_id,
            socket,
            origin_kind,
            seed: self.debris_seed_counter,
            impulse,
        });
    }

    /// Syncs a completed Field Graft across all connected clients.
    pub fn broadcast_graft(&mut self, frame_id: u32, side: ArmSide, origin_kind: FrameModelKind) {
        self.broadcast_reliable(&ReliableNetEvent::FieldGraftCompletedSync {
            frame_id,
            side,
            origin_kind,
        });
    }

    pub fn broadcast_reliable(&mut self, event: &ReliableNetEvent) {
        if let Ok(bytes) = serde_json::to_vec(event) {
            self.server
                .broadcast_message(DefaultChannel::ReliableOrdered, bytes);
        }
    }

    pub fn step_server(&mut self, host_input: NetInputFrame, dt: f32) {
        self.handle_server_events();
        self.process_client_control_messages();
        let pending_actions = self.process_client_inputs();
        if self.phase == MatchPhase::ActiveMatch {
            self.step_player_timers(dt);
            self.step_all_players(host_input, pending_actions, dt);
            self.step_autonomous_frames(dt);
            self.step_ai_targeting(dt);
            self.sync_players_to_sim(host_input, dt);
            self.forward_domain_events();
        }
        self.maybe_broadcast_snapshot();
    }

    fn handle_server_events(&mut self) {
        while let Some(ev) = self.server.get_event() {
            match ev {
                ServerEvent::ClientConnected { client_id } => {
                    if self.players.len() >= MAX_HUMAN_PLAYERS {
                        self.server.disconnect(client_id);
                        continue;
                    }
                    let pid = PlayerId(self.next_player_id);
                    let core_id = self.allocate_core_id();
                    self.next_player_id += 1;
                    let faction = Faction::ContinentalMilitia;
                    let slot = self.next_free_spawn_slot(faction, None, false);
                    let spawn = faction_spawn_pad(faction, slot);
                    let weapon = WeaponState::from_spec(
                        self.sim.weapons().spec(default_weapon_for_faction(faction)),
                    );
                    self.players.push(HostedPlayer {
                        player_id: pid,
                        display_name: default_pilot_display_name(pid),
                        reconnect_key: None,
                        hello_received: false,
                        faction,
                        selected_frame: default_frame_for_faction(faction),
                        ready: false,
                        hangar_loadout: None,
                        deployed: false,
                        spawn_slot: slot,
                        position: spawn,
                        velocity: Vec3::ZERO,
                        yaw: faction_facing_yaw(faction),
                        ack_seq: 0,
                        latest_input: NetInputFrame::default(),
                        core_id,
                        core_state: NetCoreOwnership::CarriedByPilot,
                        posture: KnoxPosture::Follow,
                        active_frame_id: None,
                        personal_frame_id: None,
                        health: PILOT_MAX_HEALTH,
                        downed: false,
                        respawn_timer_sec: 0.0,
                        frame_drop_cooldown_sec: 0.0,
                        weapon,
                        fire_held_last_tick: false,
                        graft_held_last_tick: false,
                        frame_fire_cooldown: 0.0,
                    });
                    self.client_to_player.insert(client_id, pid);
                    let msg = ReliableNetEvent::PlayerAssigned {
                        player_id: pid,
                        core_id,
                        spawn_pos: spawn.to_array(),
                    };
                    if let Ok(bytes) = serde_json::to_vec(&msg) {
                        self.server
                            .send_message(client_id, DefaultChannel::ReliableOrdered, bytes);
                    }
                    self.broadcast_lobby_state();
                }
                ServerEvent::ClientDisconnected { client_id, .. } => {
                    if let Some(pid) = self.client_to_player.remove(&client_id) {
                        self.cleanup_disconnected_player(pid);
                    }
                }
            }
        }
    }

    fn cleanup_disconnected_player(&mut self, pid: PlayerId) {
        self.remember_player_pref(pid);
        let mut recalled: Option<(PlayerId, LanternCoreId, u32)> = None;
        if let Some(idx) = self.players.iter().position(|p| p.player_id == pid) {
            let p = self.players.remove(idx);
            let frame_to_release = p.active_frame_id.or(match p.core_state {
                NetCoreOwnership::PilotedFrame(fid) | NetCoreOwnership::AutonomousFrame(fid) => {
                    Some(fid)
                }
                NetCoreOwnership::CarriedByPilot => None,
            });
            if let Some(fid) = frame_to_release {
                self.sim.set_frame_occupied(fid, false);
                self.sim.set_frame_power(fid, ChassisPowerState::Inert);
                self.sim.set_frame_owner_faction(fid, None);
                recalled = Some((p.player_id, p.core_id, fid));
            }
            if let Some(personal_fid) = p.personal_frame_id
                && Some(personal_fid) != frame_to_release
            {
                self.sim.set_frame_owner_faction(personal_fid, None);
            }
        }
        if let Some((player_id, core_id, _fid)) = recalled {
            self.broadcast_reliable(&ReliableNetEvent::CoreTransferredSync {
                player_id,
                core_id,
                target_frame_id: None,
                auto_recalled: true,
            });
        }
        self.broadcast_lobby_state();
    }

    fn process_client_control_messages(&mut self) {
        let client_ids: Vec<ClientId> = self.server.clients_id();
        for cid in client_ids {
            while let Some(bytes) = self
                .server
                .receive_message(cid, DefaultChannel::ReliableOrdered)
            {
                let Ok(msg) = serde_json::from_slice::<ClientControlMessage>(&bytes) else {
                    continue;
                };
                let Some(&pid) = self.client_to_player.get(&cid) else {
                    continue;
                };
                match msg {
                    ClientControlMessage::LobbyHello {
                        display_name,
                        reconnect_key,
                        hangar_loadout,
                    } => {
                        let Some(p_idx) = self.players.iter().position(|p| p.player_id == pid)
                        else {
                            continue;
                        };
                        if self.players[p_idx].hello_received {
                            continue;
                        }
                        let requested_key = sanitize_reconnect_key(&reconnect_key);
                        let key_in_use = requested_key
                            .as_deref()
                            .is_some_and(|k| self.is_reconnect_key_in_use(k, pid));
                        let key = if key_in_use {
                            Some(self.allocate_fallback_reconnect_key(pid))
                        } else {
                            requested_key
                        };
                        let remembered = if key_in_use {
                            None
                        } else {
                            key.as_ref()
                                .and_then(|k| self.remembered_players.get(k).cloned())
                        };
                        let should_deploy = {
                            let player = &mut self.players[p_idx];
                            player.hello_received = true;
                            player.reconnect_key = key;
                            if let Some(pref) = remembered {
                                player.display_name = pref.display_name;
                                player.faction = pref.faction;
                                player.selected_frame = normalize_frame_for_faction(
                                    pref.faction,
                                    pref.selected_frame,
                                );
                                player.hangar_loadout = hangar_loadout
                                    .map(sanitize_hangar_loadout)
                                    .or(pref.hangar_loadout);
                            } else {
                                player.display_name = sanitize_display_name(&display_name, pid);
                                player.hangar_loadout = hangar_loadout.map(sanitize_hangar_loadout);
                            }
                            self.phase == MatchPhase::ActiveMatch && !player.deployed
                        };
                        self.remember_player_pref(pid);
                        if should_deploy {
                            let faction = self.players[p_idx].faction;
                            let slot = self.next_free_spawn_slot(faction, Some(pid), true);
                            self.deploy_single_player(pid, slot);
                            self.broadcast_lobby_state();
                            self.broadcast_snapshot_now();
                        } else {
                            self.broadcast_lobby_state();
                        }
                    }
                    ClientControlMessage::LobbyUpdateSelection {
                        faction,
                        selected_frame,
                        ready,
                    } => {
                        self.update_player_lobby_selection(pid, faction, selected_frame, ready);
                    }
                }
            }
        }
    }

    fn process_client_inputs(&mut self) -> Vec<(PlayerId, NetInputFrame)> {
        let mut actions = Vec::new();
        let client_ids: Vec<ClientId> = self.server.clients_id();
        if self.phase != MatchPhase::ActiveMatch {
            for cid in client_ids {
                while self
                    .server
                    .receive_message(cid, DefaultChannel::Unreliable)
                    .is_some()
                {}
            }
            return actions;
        }
        for cid in client_ids {
            while let Some(bytes) = self.server.receive_message(cid, DefaultChannel::Unreliable) {
                let Ok(pkt) = serde_json::from_slice::<ClientInputPacket>(&bytes) else {
                    continue;
                };
                if let Some(&pid) = self.client_to_player.get(&cid)
                    && let Some(player) = self.players.iter_mut().find(|p| p.player_id == pid)
                {
                    let mut fire_rising = false;
                    if pkt.seq >= player.ack_seq {
                        fire_rising = pkt.input.fire && !player.latest_input.fire;
                        player.ack_seq = pkt.seq;
                        player.latest_input = pkt.input;
                    }
                    if pkt.input.interact_frame
                        || pkt.input.eject
                        || pkt.input.extract_core
                        || pkt.input.reload
                        || fire_rising
                        || pkt.input.order_zone.is_some()
                    {
                        actions.push((pid, pkt.input));
                    }
                }
            }
        }
        actions
    }

    /// Returns the authoritative on-foot weapon state for a connected Pilot.
    pub fn player_weapon_state(&self, player_id: PlayerId) -> Option<WeaponState> {
        self.players
            .iter()
            .find(|p| p.player_id == player_id)
            .map(|p| p.weapon)
    }

    fn step_player_timers(&mut self, dt: f32) {
        let weapons = self.sim.weapons().clone();
        let mut respawns: Vec<(PlayerId, Faction, FrameModelKind, Option<HangarNetLoadout>, usize, bool)> =
            Vec::new();
        for p in &mut self.players {
            if !p.deployed {
                continue;
            }
            if p.downed {
                p.respawn_timer_sec = (p.respawn_timer_sec - dt).max(0.0);
                if p.respawn_timer_sec == 0.0 {
                    p.downed = false;
                    p.health = PILOT_MAX_HEALTH;
                    p.position = faction_spawn_pad(p.faction, p.spawn_slot);
                    p.velocity = Vec3::ZERO;
                    p.yaw = faction_facing_yaw(p.faction);
                    p.weapon =
                        WeaponState::from_spec(weapons.spec(default_weapon_for_faction(p.faction)));
                    p.fire_held_last_tick = false;
                }
            }
            if p.frame_drop_cooldown_sec > 0.0 {
                p.frame_drop_cooldown_sec = (p.frame_drop_cooldown_sec - dt).max(0.0);
                if p.frame_drop_cooldown_sec == 0.0
                    && p.personal_frame_id.is_none()
                    && p.active_frame_id.is_none()
                    && self.phase == MatchPhase::ActiveMatch
                {
                    let slot_core = matches!(p.core_state, NetCoreOwnership::CarriedByPilot);
                    respawns.push((
                        p.player_id,
                        p.faction,
                        p.selected_frame,
                        p.hangar_loadout.clone(),
                        p.spawn_slot,
                        slot_core,
                    ));
                }
            }
        }
        for (pid, faction, selected_frame, loadout_opt, slot, slot_core) in respawns {
            let pad = faction_spawn_pad(faction, slot);
            let facing_yaw = faction_facing_yaw(faction);
            let chassis_pos = starting_chassis_pos(pad, faction);
            let new_fid = self.spawn_chassis_for_player(
                selected_frame,
                faction,
                loadout_opt.as_ref(),
                chassis_pos,
                facing_yaw,
            );
            if slot_core {
                let _ = self.assign_player_frame(pid, new_fid, false);
            } else if let Some(p) = self.players.iter_mut().find(|p| p.player_id == pid) {
                p.personal_frame_id = Some(new_fid);
            }
        }
    }

    fn step_all_players(
        &mut self,
        host_input: NetInputFrame,
        pending_actions: Vec<(PlayerId, NetInputFrame)>,
        dt: f32,
    ) {
        if let Some(host_p) = self.players.iter_mut().find(|p| p.player_id == PlayerId(1)) {
            host_p.latest_input = host_input;
        }
        for p in &mut self.players {
            if p.downed {
                continue;
            }
            let input = p.latest_input;
            apply_movement_input(p, &input, dt);
        }
        self.apply_player_actions(PlayerId(1), &host_input);
        let mut reload_queued: HashMap<PlayerId, bool> = HashMap::new();
        let mut fire_queued: HashMap<PlayerId, bool> = HashMap::new();
        for (pid, input) in pending_actions {
            if input.reload {
                reload_queued.insert(pid, true);
            }
            if input.fire {
                fire_queued.insert(pid, true);
            }
            self.apply_player_actions(pid, &input);
        }
        // Sync piloted player poses to their active Frame if embarked.
        let frames = self.sim.frames();
        for p in &mut self.players {
            if let Some(fid) = p.active_frame_id
                && let Some(f) = frames.iter().find(|f| f.id == fid)
            {
                p.position = f.position + Vec3::Y * 4.2;
            }
        }
        // Authoritative combat parity dispatch for every connected Pilot (Frame + on-foot).
        let pids: Vec<PlayerId> = self.players.iter().map(|p| p.player_id).collect();
        for pid in pids {
            let extra_reload = reload_queued.get(&pid).copied().unwrap_or(false);
            let extra_fire = fire_queued.get(&pid).copied().unwrap_or(false);
            self.step_player_combat(pid, extra_reload, extra_fire, dt);
        }
    }

    fn step_player_combat(
        &mut self,
        player_id: PlayerId,
        extra_reload: bool,
        extra_fire: bool,
        dt: f32,
    ) {
        let Some(p_idx) = self.players.iter().position(|p| p.player_id == player_id) else {
            return;
        };
        let (downed, active_fid, shooter_faction, pos, input, latest_fire, prev_fire, prev_graft) = {
            let p = &mut self.players[p_idx];
            p.weapon.fire_cooldown = (p.weapon.fire_cooldown - dt).max(0.0);
            p.frame_fire_cooldown = (p.frame_fire_cooldown - dt).max(0.0);
            let latest_fire = p.latest_input.fire;
            let mut inp = p.latest_input;
            if extra_reload {
                inp.reload = true;
            }
            if extra_fire {
                inp.fire = true;
            }
            (
                p.downed,
                p.active_frame_id,
                p.faction,
                p.position,
                inp,
                latest_fire,
                p.fire_held_last_tick,
                p.graft_held_last_tick,
            )
        };
        if downed {
            return;
        }

        if let Some(fid) = active_fid {
            self.sim.set_frame_aim_yaw(fid, input.yaw);
            self.sim.set_frame_shield_raised(fid, input.shield_block);
            self.sim
                .step_frame_graft_for_frame(fid, input.graft, prev_graft, dt);
            self.players[p_idx].graft_held_last_tick = input.graft;

            let Some((primary_wpn, muzzle, right_severed)) = self.sim.frame_primary_weapon_info(fid)
            else {
                self.players[p_idx].fire_held_last_tick = latest_fire;
                return;
            };
            let spec = primary_wpn.map(|w| self.sim.frame_tuning().weapon_spec(w));
            let trigger_ok = match spec.as_ref() {
                Some(s) if s.automatic => input.fire,
                _ => input.fire && !prev_fire,
            };
            if trigger_ok && self.players[p_idx].frame_fire_cooldown <= 0.0 {
                if right_severed || spec.is_none() {
                    self.players[p_idx].frame_fire_cooldown =
                        spec.as_ref().map_or(0.35, |s| s.fire_interval.max(0.35));
                    self.sim.push_primary_weapon_offline(fid);
                } else if let Some(s) = spec {
                    self.players[p_idx].frame_fire_cooldown = s.fire_interval;
                    let dir = look_direction(input.yaw, input.pitch);
                    self.resolve_player_shot(
                        player_id,
                        shooter_faction,
                        Some(fid),
                        muzzle,
                        dir,
                        s.max_range,
                        s.damage,
                        frame_weapon_tracer(s.kind),
                    );
                }
            }
            self.players[p_idx].fire_held_last_tick = latest_fire;
            return;
        }

        // On-foot Pilot weapon handling (reload + fire).
        self.players[p_idx].graft_held_last_tick = false;
        let spec = self
            .sim
            .weapons()
            .spec(self.players[p_idx].weapon.kind)
            .clone();
        if self.players[p_idx].weapon.reload_remaining > 0.0 {
            let w = &mut self.players[p_idx].weapon;
            w.reload_remaining = (w.reload_remaining - dt).max(0.0);
            if w.reload_remaining == 0.0 {
                let needed = spec.magazine_size.saturating_sub(w.ammo_in_mag);
                let transfer = needed.min(w.reserve_ammo);
                w.ammo_in_mag += transfer;
                w.reserve_ammo -= transfer;
            }
            self.players[p_idx].fire_held_last_tick = latest_fire;
            return;
        }
        if input.reload
            && self.players[p_idx].weapon.ammo_in_mag < spec.magazine_size
            && self.players[p_idx].weapon.reserve_ammo > 0
        {
            self.players[p_idx].weapon.reload_remaining = spec.reload_duration;
            self.players[p_idx].fire_held_last_tick = latest_fire;
            return;
        }
        let trigger_ok = if spec.automatic {
            input.fire
        } else {
            input.fire && !prev_fire
        };
        if trigger_ok
            && self.players[p_idx].weapon.ammo_in_mag == 0
            && self.players[p_idx].weapon.reserve_ammo > 0
        {
            self.players[p_idx].weapon.reload_remaining = spec.reload_duration;
        } else if trigger_ok
            && self.players[p_idx].weapon.fire_cooldown <= 0.0
            && self.players[p_idx].weapon.ammo_in_mag > 0
        {
            self.players[p_idx].weapon.ammo_in_mag -= 1;
            self.players[p_idx].weapon.fire_cooldown = spec.fire_interval;
            let eye = pos + Vec3::Y * PILOT_EYE_HEIGHT;
            let dir = look_direction(input.yaw, input.pitch);
            self.resolve_player_shot(
                player_id,
                shooter_faction,
                None,
                eye,
                dir,
                spec.max_range,
                spec.damage,
                spec.kind,
            );
        }
        self.players[p_idx].fire_held_last_tick = latest_fire;
    }

    #[allow(clippy::too_many_arguments)]
    fn resolve_player_shot(
        &mut self,
        shooter_id: PlayerId,
        shooter_faction: Faction,
        exclude_frame_id: Option<u32>,
        origin: Vec3,
        dir: Vec3,
        max_range: f32,
        damage: f32,
        tracer_weapon: WeaponKind,
    ) {
        let (sim_dist, sim_hit) =
            self.sim
                .raycast_combat_targets_pub(origin, dir, max_range, exclude_frame_id);
        let pilot_hit = raycast_opposing_pilot(
            &self.players,
            shooter_id,
            shooter_faction,
            origin,
            dir,
            sim_dist,
        );
        let (hit_dist, hit_target) = if let Some((target_pid, p_dist)) = pilot_hit {
            let hit = self.damage_player(target_pid, damage, Some(shooter_faction));
            (p_dist, hit)
        } else {
            let allowed = match sim_hit {
                Some(CombatHitTarget::FrameLimb { frame_id, .. }) => {
                    self.sim.frame_owner_faction(frame_id) != Some(shooter_faction)
                }
                Some(CombatHitTarget::Infantry(idx)) => {
                    self.sim.infantry_faction(idx) != Some(shooter_faction)
                }
                _ => true,
            };
            let hit = allowed && self.sim.apply_combat_hit_pub(sim_hit, damage);
            (sim_dist, hit)
        };
        let end = origin + dir * hit_dist;
        self.sim.push_tracer(origin, end, hit_target, tracer_weapon);
        self.sim
            .push_weapon_fired(tracer_weapon, origin, end, hit_target);
    }

    fn step_ai_targeting(&mut self, dt: f32) {
        let Some(sk) = self.sim.skirmish_snapshot() else {
            return;
        };
        if sk.outcome != MatchOutcome::InProgress {
            return;
        }
        let pilot_targets: Vec<(PlayerId, Faction, Vec3)> = self
            .players
            .iter()
            .filter(|p| !p.downed && p.active_frame_id.is_none())
            .map(|p| (p.player_id, p.faction, p.position))
            .collect();
        let all_frames = self.sim.frames();
        let combats = self.sim.frame_combat_snapshots();
        let player_frame_targets: Vec<(u32, Faction, Vec3)> = all_frames
            .iter()
            .enumerate()
            .filter_map(|(i, f)| {
                if combats[i].downed {
                    return None;
                }
                let faction = self.sim.frame_owner_faction(f.id)?;
                Some((f.id, faction, f.position))
            })
            .collect();

        // Unified multiplayer Infantry firing (single `inf_attack_timers` cooldown per unit):
        // targets closest opposing unembarked human Pilot, opposing Chassis, or opposing Infantry.
        enum InfTarget {
            Pilot(PlayerId, Vec3),
            Frame(u32, Vec3),
            Infantry(usize, Vec3),
        }
        let inf_range_sq = INFANTRY_FIRE_RANGE * INFANTRY_FIRE_RANGE;
        let mut pilot_hits: Vec<(PlayerId, Faction, f32, Vec3, Vec3)> = Vec::new();
        let mut frame_hits: Vec<(u32, f32, Vec3, Vec3, WeaponKind)> = Vec::new();
        let mut infantry_hits: Vec<(usize, Faction, f32, Vec3, Vec3)> = Vec::new();
        for inf in &sk.infantry {
            if !inf.alive {
                continue;
            }
            let cd = self.inf_attack_timers.entry(inf.id).or_insert(0.35);
            *cd = (*cd - dt).max(0.0);
            if *cd > 0.0 {
                continue;
            }
            let mut best: Option<(f32, InfTarget)> = None;
            let mut consider = |dist_sq: f32, target: InfTarget| {
                if dist_sq <= inf_range_sq && best.as_ref().is_none_or(|(d, _)| dist_sq < *d) {
                    best = Some((dist_sq, target));
                }
            };
            for &(target_pid, f, target_pos) in &pilot_targets {
                if f != inf.faction {
                    consider(
                        target_pos.distance_squared(inf.position),
                        InfTarget::Pilot(target_pid, target_pos),
                    );
                }
            }
            for &(target_fid, f, target_pos) in &player_frame_targets {
                if f != inf.faction {
                    consider(
                        target_pos.distance_squared(inf.position),
                        InfTarget::Frame(target_fid, target_pos),
                    );
                }
            }
            for (t_idx, t_inf) in sk.infantry.iter().enumerate() {
                if t_inf.alive && t_inf.faction != inf.faction {
                    consider(
                        t_inf.position.distance_squared(inf.position),
                        InfTarget::Infantry(t_idx, t_inf.position),
                    );
                }
            }
            if let Some((_, target)) = best {
                *cd = INFANTRY_VS_PILOT_INTERVAL_SEC;
                let start = inf.position + Vec3::Y * 1.25;
                let wpn = match inf.faction {
                    Faction::ContinentalMilitia => WeaponKind::M76MinutemanRifle,
                    Faction::OrbitalCrown => WeaponKind::CrownCoilCarbine,
                };
                match target {
                    InfTarget::Pilot(target_pid, target_pos) => {
                        pilot_hits.push((
                            target_pid,
                            inf.faction,
                            INFANTRY_VS_PILOT_DAMAGE,
                            start,
                            target_pos + Vec3::Y * 1.15,
                        ));
                    }
                    InfTarget::Frame(target_fid, target_pos) => {
                        frame_hits.push((
                            target_fid,
                            INFANTRY_VS_PILOT_DAMAGE,
                            start,
                            target_pos + Vec3::Y * 2.5,
                            wpn,
                        ));
                    }
                    InfTarget::Infantry(target_idx, target_pos) => {
                        infantry_hits.push((
                            target_idx,
                            inf.faction,
                            INFANTRY_VS_PILOT_DAMAGE,
                            start,
                            target_pos + Vec3::Y * 1.15,
                        ));
                    }
                }
            }
        }

        // AI Hero Frames -> closest opposing Frame (AI or player-owned) or unembarked human Pilot.
        let bot_frames = self.sim.bot_frames_snapshot();
        for (bf_id, bf_faction, bf_kind, bf_pos) in bot_frames {
            let cd = self.bot_attack_timers.entry(bf_id).or_insert(0.6);
            *cd = (*cd - dt).max(0.0);
            if *cd > 0.0 {
                continue;
            }
            let wpn = self
                .sim
                .frame_primary_weapon_info(bf_id)
                .and_then(|(w, _, sev)| (!sev).then_some(w).flatten());
            let Some(wpn_kind) = wpn else {
                continue;
            };
            let nearest_frame = player_frame_targets
                .iter()
                .filter(|&&(fid, f, p)| {
                    fid != bf_id && f != bf_faction && p.distance(bf_pos) <= BOT_FRAME_ENGAGE_RANGE
                })
                .min_by(|a, b| {
                    a.2.distance_squared(bf_pos)
                        .total_cmp(&b.2.distance_squared(bf_pos))
                })
                .copied();
            let nearest_pilot = pilot_targets
                .iter()
                .filter(|&&(_, f, p)| f != bf_faction && p.distance(bf_pos) <= BOT_FRAME_ENGAGE_RANGE)
                .min_by(|a, b| {
                    a.2.distance_squared(bf_pos)
                        .total_cmp(&b.2.distance_squared(bf_pos))
                })
                .copied();
            let _ = bf_kind;
            match (nearest_frame, nearest_pilot) {
                (Some((_, _, fpos)), Some((pid, _, ppos)))
                    if ppos.distance_squared(bf_pos) < fpos.distance_squared(bf_pos) =>
                {
                    *cd = BOT_FRAME_FIRE_INTERVAL_SEC;
                    pilot_hits.push((
                        pid,
                        bf_faction,
                        BOT_FRAME_VS_PILOT_DAMAGE,
                        bf_pos + Vec3::Y * 4.6,
                        ppos + Vec3::Y * 1.15,
                    ));
                }
                (Some((fid, _, fpos)), _) => {
                    *cd = BOT_FRAME_FIRE_INTERVAL_SEC;
                    let dmg = self.sim.frame_tuning().weapon_spec(wpn_kind).damage * 0.25;
                    frame_hits.push((
                        fid,
                        dmg,
                        bf_pos + Vec3::Y * 4.6,
                        fpos + Vec3::Y * 4.2,
                        frame_weapon_tracer(wpn_kind),
                    ));
                }
                (None, Some((pid, _, ppos))) => {
                    *cd = BOT_FRAME_FIRE_INTERVAL_SEC;
                    pilot_hits.push((
                        pid,
                        bf_faction,
                        BOT_FRAME_VS_PILOT_DAMAGE,
                        bf_pos + Vec3::Y * 4.6,
                        ppos + Vec3::Y * 1.15,
                    ));
                }
                (None, None) => {}
            }
        }

        for (target_pid, att_faction, dmg, start, end) in pilot_hits {
            let hit = self.damage_player(target_pid, dmg, Some(att_faction));
            let wpn = match att_faction {
                Faction::ContinentalMilitia => WeaponKind::M76MinutemanRifle,
                Faction::OrbitalCrown => WeaponKind::CrownCoilCarbine,
            };
            self.sim.push_tracer(start, end, hit, wpn);
        }
        for (target_fid, dmg, start, end, wpn) in frame_hits {
            self.sim
                .damage_frame_limb(target_fid, LimbSocket::Core, dmg);
            self.sim.push_tracer(start, end, true, wpn);
        }
        for (target_idx, att_faction, dmg, start, end) in infantry_hits {
            let hit = self
                .sim
                .apply_combat_hit_pub(Some(CombatHitTarget::Infantry(target_idx)), dmg);
            let wpn = match att_faction {
                Faction::ContinentalMilitia => WeaponKind::M76MinutemanRifle,
                Faction::OrbitalCrown => WeaponKind::CrownCoilCarbine,
            };
            self.sim.push_tracer(start, end, hit, wpn);
        }
    }

    fn step_autonomous_frames(&mut self, dt: f32) {
        let mut moves: Vec<(u32, Vec3)> = Vec::new();
        let zone_b = self
            .sim
            .skirmish_snapshot()
            .and_then(|s| s.zones.into_iter().find(|z| z.id == CapturePointId::B))
            .map(|z| z.position);
        for p in &self.players {
            if let NetCoreOwnership::AutonomousFrame(fid) = p.core_state {
                let goal = match p.posture {
                    KnoxPosture::Follow | KnoxPosture::Guard | KnoxPosture::Embark => p.position,
                    KnoxPosture::Suppress => zone_b.unwrap_or(p.position),
                    KnoxPosture::Hold => continue,
                };
                moves.push((fid, goal));
            }
        }
        for (fid, goal) in moves {
            self.sim.move_autonomous_frame(fid, goal, dt);
        }
    }

    fn sync_players_to_sim(&mut self, host_input: NetInputFrame, dt: f32) {
        let host_pos = self
            .players
            .iter()
            .find(|p| p.player_id == PlayerId(1))
            .map(|p| p.position)
            .unwrap_or_else(|| self.sim.spawn_point());
        let all_alive_pilots: Vec<(Vec3, Faction)> = self
            .players
            .iter()
            .filter(|p| !p.downed)
            .map(|p| (p.position, p.faction))
            .collect();
        self.sim.set_extra_pilots(&all_alive_pilots);
        self.sim
            .sync_pilot_pose_keep_state(host_pos, host_input.yaw, host_input.pitch);
        self.sim.step(crate::sim::PilotInput::default(), dt);
    }

    fn forward_domain_events(&mut self) {
        for ev in self.sim.drain_skirmish_events() {
            match ev {
                SkirmishEvent::ZoneCaptured { zone, owner } => {
                    self.broadcast_reliable(&ReliableNetEvent::ZoneCapturedSync { zone, owner });
                }
                SkirmishEvent::MatchEnded { winner } => {
                    self.phase = MatchPhase::MatchEnded;
                    self.broadcast_reliable(&ReliableNetEvent::MatchEndedSync { winner });
                    self.broadcast_lobby_state();
                    self.broadcast_snapshot_now();
                }
                _ => {}
            }
        }
        for ev in self.sim.drain_frame_combat_events() {
            match ev {
                FrameCombatEvent::LimbSevered {
                    frame_id,
                    socket,
                    origin_kind,
                } => self.broadcast_limb_severed(frame_id, socket, origin_kind, [1.8, 4.4, -1.2]),
                FrameCombatEvent::FieldGraftCompleted {
                    frame_id,
                    side,
                    origin_kind,
                    ..
                } => self.broadcast_graft(frame_id, side, origin_kind),
                FrameCombatEvent::FrameDowned { frame_id } => {
                    self.on_frame_downed(frame_id);
                }
                _ => {}
            }
        }
    }

    fn apply_player_actions(&mut self, player_id: PlayerId, input: &NetInputFrame) {
        let Some(p_idx) = self.players.iter().position(|p| p.player_id == player_id) else {
            return;
        };
        if self.players[p_idx].downed {
            return;
        }
        if let Some(zone) = input.order_zone {
            self.sim
                .issue_tactical_command(TacticalCommand::OrderSquadObjective(zone));
        }
        let p_pos = self.players[p_idx].position;
        let p_core = self.players[p_idx].core_id;
        let p_state = self.players[p_idx].core_state;

        if input.eject
            && let NetCoreOwnership::PilotedFrame(fid) = p_state
        {
            self.players[p_idx].core_state = NetCoreOwnership::AutonomousFrame(fid);
            self.players[p_idx].active_frame_id = None;
            self.players[p_idx].velocity.y = 11.0;
            self.sim.set_frame_occupied(fid, false);
            self.broadcast_reliable(&ReliableNetEvent::CoreTransferredSync {
                player_id,
                core_id: p_core,
                target_frame_id: Some(fid),
                auto_recalled: false,
            });
        } else if input.extract_core
            && let NetCoreOwnership::AutonomousFrame(fid) = p_state
            && let Some(frame) = self.sim.frames().into_iter().find(|f| f.id == fid)
            && frame.position.distance(p_pos) <= FRAME_INTERACT_RANGE
        {
            self.players[p_idx].core_state = NetCoreOwnership::CarriedByPilot;
            self.players[p_idx].active_frame_id = None;
            if self.players[p_idx].personal_frame_id == Some(fid) {
                self.players[p_idx].personal_frame_id = None;
            }
            self.sim.set_frame_power(fid, ChassisPowerState::Inert);
            self.sim.set_frame_owner_faction(fid, None);
            self.broadcast_reliable(&ReliableNetEvent::CoreTransferredSync {
                player_id,
                core_id: p_core,
                target_frame_id: None,
                auto_recalled: false,
            });
        } else if input.interact_frame
            && let Some(frame) = {
                let combats = self.sim.frame_combat_snapshots();
                self.sim
                    .frames()
                    .into_iter()
                    .filter(|f| {
                        let downed = combats
                            .iter()
                            .find(|c| c.frame_id == f.id)
                            .is_some_and(|c| c.downed);
                        !f.occupied_by_pilot
                            && !downed
                            && f.position.distance(p_pos) <= FRAME_INTERACT_RANGE
                            && match f.power {
                                ChassisPowerState::Inert => true,
                                ChassisPowerState::Powered { core } => core == p_core,
                            }
                    })
                    .min_by(|a, b| {
                        a.position
                            .distance_squared(p_pos)
                            .total_cmp(&b.position.distance_squared(p_pos))
                    })
            }
        {
            let _ = self.assign_player_frame(player_id, frame.id, true);
        }
    }

    fn maybe_broadcast_snapshot(&mut self) {
        self.tick += 1;
        if self.tick.is_multiple_of(SNAPSHOT_INTERVAL_TICKS)
            && let Some(snap) = self.build_snapshot()
            && let Ok(bytes) = serde_json::to_vec(&snap)
        {
            self.server
                .broadcast_message(DefaultChannel::Unreliable, bytes);
        }
    }

    pub fn build_snapshot(&self) -> Option<AuthoritativeSnapshotPacket> {
        let sk = self.sim.skirmish_snapshot()?;
        let combats = self.sim.frame_combat_snapshots();
        let frames = self
            .sim
            .frames()
            .into_iter()
            .map(|f| {
                let c = combats.iter().find(|c| c.frame_id == f.id);
                let mut severed_mask = 0u8;
                let downed = c.is_some_and(|c| c.downed);
                let mut grafted_left_origin = None;
                let mut grafted_right_origin = None;
                if let Some(c) = c {
                    for s in LimbSocket::ALL {
                        if c.limb(s).severed {
                            severed_mask |= 1 << (s as u8);
                        }
                    }
                    let l_origin = c.limb(LimbSocket::LeftArm).origin_kind;
                    if l_origin != f.kind {
                        grafted_left_origin = Some(l_origin);
                    }
                    let r_origin = c.limb(LimbSocket::RightArm).origin_kind;
                    if r_origin != f.kind {
                        grafted_right_origin = Some(r_origin);
                    }
                }
                let power_core = match f.power {
                    ChassisPowerState::Powered { core } => Some(core),
                    ChassisPowerState::Inert => None,
                };
                FrameNetState {
                    id: f.id,
                    kind: f.kind,
                    position: f.position.to_array(),
                    yaw: f.yaw,
                    power_core,
                    core_armor: f.hull,
                    max_core_armor: f.max_hull,
                    downed,
                    severed_mask,
                    grafted_left_origin,
                    grafted_right_origin,
                }
            })
            .collect();
        let zones = sk
            .zones
            .into_iter()
            .map(|z| ZoneNetState {
                id: z.id,
                control: z.control,
                owner: z.owner,
            })
            .collect();
        let infantry: Vec<InfantryNetState> = sk
            .infantry
            .iter()
            .map(|i| InfantryNetState {
                id: i.id,
                faction: i.faction,
                position: [
                    (i.position.x * 10.0).round() * 0.1,
                    (i.position.y * 10.0).round() * 0.1,
                    (i.position.z * 10.0).round() * 0.1,
                ],
                yaw: i.yaw,
                alive: i.alive,
            })
            .collect();
        let alive_infantry_count = sk.infantry.iter().filter(|i| i.alive).count() as u16;
        let active_debris_count = self.sim.severed_debris().len() as u16;
        Some(AuthoritativeSnapshotPacket {
            tick: self.tick,
            match_round: self.match_round,
            phase: self.phase,
            militia_tickets: sk.militia_tickets,
            crown_tickets: sk.crown_tickets,
            outcome: sk.outcome,
            players: self.players.iter().map(hosted_to_net).collect(),
            frames,
            zones,
            infantry,
            alive_infantry_count,
            active_debris_count,
        })
    }

    pub fn announce_closing(&mut self, reason: impl Into<String>) {
        self.broadcast_reliable(&ReliableNetEvent::HostClosing {
            reason: reason.into(),
        });
    }
}

/// Host-authoritative multiplayer skirmish session supporting 2–4 human Pilots over UDP loopback.
pub struct HostNetSession {
    pub core: HostSessionCore,
    transport: NetcodeServerTransport,
    bind_addr: SocketAddr,
}

impl Deref for HostNetSession {
    type Target = HostSessionCore;
    fn deref(&self) -> &Self::Target {
        &self.core
    }
}

impl DerefMut for HostNetSession {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.core
    }
}

impl HostNetSession {
    pub fn bind_loopback(
        port: u16,
        scene: &SectorScene,
        sim: HeadlessSimulation,
        config: SkirmishConfig,
    ) -> Result<Self, String> {
        let socket = UdpSocket::bind(("127.0.0.1", port))
            .map_err(|e| format!("failed to bind UDP host socket: {e}"))?;
        let bind_addr = socket
            .local_addr()
            .map_err(|e| format!("failed to read host socket addr: {e}"))?;
        let core = HostSessionCore::new(scene, sim, config);
        let server_config = ServerConfig {
            current_time: now_epoch(),
            max_clients: MAX_REMOTE_CLIENTS,
            protocol_id: PROTOCOL_ID,
            public_addresses: vec![bind_addr],
            authentication: ServerAuthentication::Unsecure,
        };
        let transport = NetcodeServerTransport::new(server_config, socket)
            .map_err(|e| format!("NetcodeServerTransport init failed: {e}"))?;

        Ok(Self {
            core,
            transport,
            bind_addr,
        })
    }

    pub fn local_addr(&self) -> SocketAddr {
        self.bind_addr
    }

    pub fn step(&mut self, host_input: NetInputFrame, dt: f32) {
        let delta = Duration::from_secs_f32(dt.max(1e-4));
        self.core.server.update(delta);
        if let Err(err) = self.transport.update(delta, &mut self.core.server) {
            eprintln!("[net host] transport update error: {err}");
        }
        self.core.step_server(host_input, dt);
        self.transport.send_packets(&mut self.core.server);
    }

    pub fn shutdown_gracefully(&mut self, reason: impl Into<String>) {
        self.core.announce_closing(reason);
        self.transport.send_packets(&mut self.core.server);
        self.core.server.disconnect_all();
    }
}

fn raycast_opposing_pilot(
    players: &[HostedPlayer],
    shooter_id: PlayerId,
    shooter_faction: Faction,
    origin: Vec3,
    dir: Vec3,
    max_dist: f32,
) -> Option<(PlayerId, f32)> {
    let mut best: Option<(PlayerId, f32)> = None;
    let mut best_dist = max_dist;
    for p in players {
        if p.player_id == shooter_id
            || p.downed
            || p.active_frame_id.is_some()
            || p.faction == shooter_faction
        {
            continue;
        }
        let min = Vec3::new(
            p.position.x - PILOT_HIT_HALF_WIDTH,
            p.position.y,
            p.position.z - PILOT_HIT_HALF_WIDTH,
        );
        let max = Vec3::new(
            p.position.x + PILOT_HIT_HALF_WIDTH,
            p.position.y + PILOT_HIT_HEIGHT,
            p.position.z + PILOT_HIT_HALF_WIDTH,
        );
        if let Some(toi) = ray_aabb_toi(origin, dir, min, max, best_dist) {
            best_dist = toi;
            best = Some((p.player_id, toi));
        }
    }
    best
}

fn sanitize_hangar_loadout(mut loadout: HangarNetLoadout) -> HangarNetLoadout {
    loadout.base_kind = clamp_multiplayer_frame(loadout.base_kind);
    loadout
}

fn hosted_to_lobby_summary(p: &HostedPlayer) -> LobbyPlayerSummary {
    LobbyPlayerSummary {
        player_id: p.player_id,
        display_name: p.display_name.clone(),
        faction: p.faction,
        selected_frame: p.selected_frame,
        ready: p.ready,
        hello_received: p.hello_received,
    }
}

fn hosted_to_net(p: &HostedPlayer) -> PlayerNetState {
    PlayerNetState {
        player_id: p.player_id,
        display_name: p.display_name.clone(),
        faction: p.faction,
        selected_frame: p.selected_frame,
        ready: p.ready,
        deployed: p.deployed,
        ack_seq: p.ack_seq,
        position: p.position.to_array(),
        velocity: p.velocity.to_array(),
        yaw: p.yaw,
        core_id: p.core_id,
        core_state: p.core_state,
        posture: p.posture,
        active_frame_id: p.active_frame_id,
        health: p.health,
        downed: p.downed,
        respawn_timer_sec: p.respawn_timer_sec,
        frame_drop_cooldown_sec: p.frame_drop_cooldown_sec,
    }
}

/// Transport-independent client protocol core with 60 Hz prediction, light reconciliation,
/// 20 Hz interpolation, cosmetic debris sync, zone/match event tracking, and clean host exit.
pub struct ClientSessionCore {
    pub client: RenetClient,
    pub state: ClientConnectionState,
    pub match_phase: MatchPhase,
    pub match_round: u32,
    pub lobby_roster: Vec<LobbyPlayerSummary>,
    local_display_name: String,
    local_reconnect_key: String,
    local_hangar_loadout: Option<HangarNetLoadout>,
    hello_sent: bool,
    next_seq: u32,
    pending_inputs: VecDeque<(u32, NetInputFrame)>,
    pub predicted_pos: Vec3,
    pub predicted_vel: Vec3,
    pub latest_snapshot: Option<AuthoritativeSnapshotPacket>,
    prev_snapshot: Option<AuthoritativeSnapshotPacket>,
    pub snapshot_elapsed_sec: f32,
    pub cosmetic_debris: Vec<CosmeticDebrisRecord>,
    pub synced_grafts: Vec<SyncedGraftRecord>,
    pub synced_core_events: Vec<SyncedCoreEvent>,
    pub synced_zone_captures: Vec<SyncedZoneCapture>,
    pub synced_match_winner: Option<Faction>,
    delayed_in: VecDeque<(f32, AuthoritativeSnapshotPacket)>,
    pub simulated_latency_sec: f32,
    elapsed_sec: f32,
}

impl Default for ClientSessionCore {
    fn default() -> Self {
        Self::new()
    }
}

impl ClientSessionCore {
    pub fn new() -> Self {
        Self {
            client: RenetClient::new(ConnectionConfig::default()),
            state: ClientConnectionState::Connecting,
            match_phase: MatchPhase::StagingLobby,
            match_round: 0,
            lobby_roster: Vec::new(),
            local_display_name: String::new(),
            local_reconnect_key: String::new(),
            local_hangar_loadout: None,
            hello_sent: false,
            next_seq: 1,
            pending_inputs: VecDeque::new(),
            predicted_pos: Vec3::ZERO,
            predicted_vel: Vec3::ZERO,
            latest_snapshot: None,
            prev_snapshot: None,
            snapshot_elapsed_sec: 0.0,
            cosmetic_debris: Vec::new(),
            synced_grafts: Vec::new(),
            synced_core_events: Vec::new(),
            synced_zone_captures: Vec::new(),
            synced_match_winner: None,
            delayed_in: VecDeque::new(),
            simulated_latency_sec: 0.0,
            elapsed_sec: 0.0,
        }
    }

    /// Configures identity metadata sent automatically to the Host upon connection assignment.
    pub fn configure_identity(
        &mut self,
        display_name: impl Into<String>,
        reconnect_key: impl Into<String>,
        hangar_loadout: Option<HangarNetLoadout>,
    ) {
        self.local_display_name = display_name.into();
        self.local_reconnect_key = reconnect_key.into();
        self.local_hangar_loadout = hangar_loadout.map(sanitize_hangar_loadout);
        if self.is_connected() && !self.hello_sent {
            self.send_lobby_hello();
        }
    }

    /// Sends the client's `LobbyHello` identity packet over the reliable ordered channel.
    pub fn send_lobby_hello(&mut self) {
        let msg = ClientControlMessage::LobbyHello {
            display_name: self.local_display_name.clone(),
            reconnect_key: self.local_reconnect_key.clone(),
            hangar_loadout: self.local_hangar_loadout.clone(),
        };
        if let Ok(bytes) = serde_json::to_vec(&msg) {
            self.client
                .send_message(DefaultChannel::ReliableOrdered, bytes);
            self.hello_sent = true;
        }
    }

    /// Sends a faction, starting Frame, and ready toggle update to the Host.
    pub fn send_lobby_selection(
        &mut self,
        faction: Faction,
        selected_frame: FrameModelKind,
        ready: bool,
    ) {
        if !self.is_connected() {
            return;
        }
        let msg = ClientControlMessage::LobbyUpdateSelection {
            faction,
            selected_frame,
            ready,
        };
        if let Ok(bytes) = serde_json::to_vec(&msg) {
            self.client
                .send_message(DefaultChannel::ReliableOrdered, bytes);
        }
    }

    pub fn is_connected(&self) -> bool {
        matches!(self.state, ClientConnectionState::Connected { .. })
    }

    pub fn interpolation_alpha(&self) -> f32 {
        (self.snapshot_elapsed_sec / SNAPSHOT_INTERVAL_SEC).clamp(0.0, 1.0)
    }

    /// Interpolates a remote player's position smoothly between the two latest 20 Hz snapshots.
    pub fn interpolated_remote_player(&self, target: PlayerId, alpha: f32) -> Option<Vec3> {
        let t = alpha.clamp(0.0, 1.0);
        let curr = self
            .latest_snapshot
            .as_ref()?
            .players
            .iter()
            .find(|p| p.player_id == target)?;
        let curr_pos = Vec3::from_array(curr.position);
        let prev_pos = self
            .prev_snapshot
            .as_ref()
            .and_then(|s| s.players.iter().find(|p| p.player_id == target))
            .map(|p| Vec3::from_array(p.position))
            .unwrap_or(curr_pos);
        Some(prev_pos.lerp(curr_pos, t))
    }

    pub fn step_client(&mut self, input: NetInputFrame, dt: f32) {
        if matches!(self.state, ClientConnectionState::ReturnedToMenu { .. }) {
            return;
        }
        self.elapsed_sec += dt;
        self.snapshot_elapsed_sec += dt;

        if let Some(reason) = self.client.disconnect_reason() {
            self.state = ClientConnectionState::ReturnedToMenu {
                reason: format!("host disconnected: {reason}"),
            };
            return;
        }
        if self.drain_reliable_events() {
            return;
        }
        self.send_predicted_input(input, dt);
        self.drain_snapshots(dt);
    }

    fn drain_reliable_events(&mut self) -> bool {
        while let Some(bytes) = self.client.receive_message(DefaultChannel::ReliableOrdered) {
            let Ok(ev) = serde_json::from_slice::<ReliableNetEvent>(&bytes) else {
                continue;
            };
            match ev {
                ReliableNetEvent::PlayerAssigned {
                    player_id,
                    core_id,
                    spawn_pos,
                } => {
                    self.state = ClientConnectionState::Connected { player_id, core_id };
                    self.predicted_pos = Vec3::from_array(spawn_pos);
                    self.predicted_vel = Vec3::ZERO;
                    self.pending_inputs.clear();
                    if !self.hello_sent {
                        self.send_lobby_hello();
                    }
                }
                ReliableNetEvent::LobbyStateSync {
                    phase,
                    match_round,
                    roster,
                } => {
                    if match_round < self.match_round {
                        continue;
                    }
                    let round_advanced = match_round > self.match_round;
                    if round_advanced {
                        self.match_round = match_round;
                    }
                    if phase == MatchPhase::StagingLobby
                        && (round_advanced || self.match_phase != MatchPhase::StagingLobby)
                    {
                        self.clear_round_state(true);
                    }
                    self.match_phase = phase;
                    self.lobby_roster = roster;
                }
                ReliableNetEvent::LimbSeveredSync {
                    frame_id,
                    socket,
                    origin_kind,
                    seed,
                    impulse,
                } => {
                    self.cosmetic_debris.push(CosmeticDebrisRecord {
                        frame_id,
                        socket,
                        origin_kind,
                        seed,
                        impulse: Vec3::from_array(impulse),
                    });
                }
                ReliableNetEvent::FieldGraftCompletedSync {
                    frame_id,
                    side,
                    origin_kind,
                } => {
                    self.synced_grafts.push(SyncedGraftRecord {
                        frame_id,
                        side,
                        origin_kind,
                    });
                }
                ReliableNetEvent::CoreTransferredSync {
                    player_id,
                    core_id,
                    target_frame_id,
                    auto_recalled,
                } => {
                    self.synced_core_events.push(SyncedCoreEvent {
                        player_id,
                        core_id,
                        target_frame_id,
                        auto_recalled,
                    });
                }
                ReliableNetEvent::ZoneCapturedSync { zone, owner } => {
                    self.synced_zone_captures
                        .push(SyncedZoneCapture { zone, owner });
                    if let Some(snap) = &mut self.latest_snapshot
                        && let Some(z) = snap.zones.iter_mut().find(|z| z.id == zone)
                    {
                        z.owner = owner;
                    }
                }
                ReliableNetEvent::MatchEndedSync { winner } => {
                    self.synced_match_winner = Some(winner);
                    if let Some(snap) = &mut self.latest_snapshot {
                        snap.outcome = MatchOutcome::Victory { winner };
                    }
                }
                ReliableNetEvent::HostClosing { reason } => {
                    self.state = ClientConnectionState::ReturnedToMenu { reason };
                    return true;
                }
            }
        }
        false
    }

    fn send_predicted_input(&mut self, input: NetInputFrame, dt: f32) {
        if !self.is_connected() || self.match_phase != MatchPhase::ActiveMatch {
            return;
        }
        let seq = self.next_seq;
        self.next_seq = self.next_seq.wrapping_add(1);
        integrate_movement(&mut self.predicted_pos, &mut self.predicted_vel, &input, dt);
        self.pending_inputs.push_back((seq, input));
        if self.pending_inputs.len() > 180 {
            self.pending_inputs.pop_front();
        }
        if let Ok(bytes) = serde_json::to_vec(&ClientInputPacket { seq, input }) {
            self.client
                .send_message(DefaultChannel::Unreliable, bytes);
        }
    }

    fn drain_snapshots(&mut self, dt: f32) {
        while let Some(bytes) = self.client.receive_message(DefaultChannel::Unreliable) {
            if let Ok(pkt) = serde_json::from_slice::<AuthoritativeSnapshotPacket>(&bytes) {
                if self.simulated_latency_sec > 0.0 {
                    self.delayed_in
                        .push_back((self.elapsed_sec + self.simulated_latency_sec, pkt));
                } else {
                    self.apply_authoritative_snapshot(pkt, dt);
                }
            }
        }
        while let Some((ready_at, _)) = self.delayed_in.front() {
            if *ready_at <= self.elapsed_sec {
                if let Some((_, pkt)) = self.delayed_in.pop_front() {
                    self.apply_authoritative_snapshot(pkt, dt);
                }
            } else {
                break;
            }
        }
    }

    fn clear_round_state(&mut self, clear_delayed: bool) {
        if clear_delayed {
            self.delayed_in.clear();
        } else {
            let round = self.match_round;
            self.delayed_in.retain(|(_, p)| p.match_round >= round);
        }
        self.latest_snapshot = None;
        self.prev_snapshot = None;
        self.cosmetic_debris.clear();
        self.synced_grafts.clear();
        self.synced_core_events.clear();
        self.synced_zone_captures.clear();
        self.pending_inputs.clear();
        self.synced_match_winner = None;
    }

    fn apply_authoritative_snapshot(&mut self, mut pkt: AuthoritativeSnapshotPacket, dt: f32) {
        if pkt.match_round < self.match_round {
            return;
        }
        if pkt.match_round > self.match_round {
            self.match_round = pkt.match_round;
            if pkt.phase == MatchPhase::StagingLobby {
                self.clear_round_state(false);
            }
        }
        self.match_phase = pkt.phase;
        if pkt.phase == MatchPhase::StagingLobby {
            self.synced_match_winner = None;
            pkt.outcome = MatchOutcome::InProgress;
        } else if let Some(winner) = self.synced_match_winner {
            pkt.outcome = MatchOutcome::Victory { winner };
        }
        if pkt.phase != MatchPhase::ActiveMatch {
            self.pending_inputs.clear();
        }
        if let ClientConnectionState::Connected { player_id, .. } = self.state
            && let Some(auth_me) = pkt.players.iter().find(|p| p.player_id == player_id)
        {
            while self
                .pending_inputs
                .front()
                .is_some_and(|(seq, _)| *seq <= auth_me.ack_seq)
            {
                self.pending_inputs.pop_front();
            }
            let mut replay_pos = Vec3::from_array(auth_me.position);
            let mut replay_vel = Vec3::from_array(auth_me.velocity);
            if pkt.phase == MatchPhase::ActiveMatch {
                for &(_, pending) in &self.pending_inputs {
                    integrate_movement(&mut replay_pos, &mut replay_vel, &pending, dt);
                }
            }
            let drift = (replay_pos - self.predicted_pos).length();
            if drift > 2.5 || pkt.phase != MatchPhase::ActiveMatch {
                self.predicted_pos = replay_pos;
                self.predicted_vel = replay_vel;
            } else {
                self.predicted_pos = self.predicted_pos.lerp(replay_pos, 0.35);
                self.predicted_vel = self.predicted_vel.lerp(replay_vel, 0.35);
            }
        }
        self.snapshot_elapsed_sec = 0.0;
        self.prev_snapshot = self.latest_snapshot.replace(pkt);
    }
}

/// Client-side networking session over UDP loopback.
pub struct ClientNetSession {
    pub core: ClientSessionCore,
    transport: NetcodeClientTransport,
}

impl Deref for ClientNetSession {
    type Target = ClientSessionCore;
    fn deref(&self) -> &Self::Target {
        &self.core
    }
}

impl DerefMut for ClientNetSession {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.core
    }
}

impl ClientNetSession {
    pub fn connect_loopback(server_addr: SocketAddr, client_id: u64) -> Result<Self, String> {
        let socket = UdpSocket::bind("127.0.0.1:0")
            .map_err(|e| format!("failed to bind client UDP socket: {e}"))?;
        let current_time = now_epoch();
        let auth = ClientAuthentication::Unsecure {
            server_addr,
            client_id,
            user_data: None,
            protocol_id: PROTOCOL_ID,
        };
        let transport = NetcodeClientTransport::new(current_time, auth, socket)
            .map_err(|e| format!("NetcodeClientTransport init failed: {e}"))?;
        Ok(Self {
            core: ClientSessionCore::new(),
            transport,
        })
    }

    pub fn step(&mut self, input: NetInputFrame, dt: f32) {
        if matches!(self.core.state, ClientConnectionState::ReturnedToMenu { .. }) {
            return;
        }
        let delta = Duration::from_secs_f32(dt.max(1e-4));
        self.core.client.update(delta);
        if let Err(err) = self.transport.update(delta, &mut self.core.client) {
            self.core.state = ClientConnectionState::ReturnedToMenu {
                reason: format!("transport error: {err}"),
            };
            return;
        }
        self.core.step_client(input, dt);
        if let Err(err) = self.transport.send_packets(&mut self.core.client) {
            self.core.state = ClientConnectionState::ReturnedToMenu {
                reason: format!("send failed: {err}"),
            };
        }
    }

    /// Gracefully notifies the Host immediately so occupancy and Lantern Cores release without timeout delay.
    pub fn disconnect(&mut self) {
        self.transport.disconnect();
        self.core.client.disconnect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_pilot_display_name_maps_slots() {
        assert_eq!(default_pilot_display_name(PlayerId(1)), "Host");
        assert_eq!(default_pilot_display_name(PlayerId(2)), "Pilot 2");
        assert_eq!(default_pilot_display_name(PlayerId(3)), "Pilot 3");
        assert_eq!(default_pilot_display_name(PlayerId(4)), "Pilot 4");
        assert_eq!(default_pilot_display_name(PlayerId(9)), "Pilot 9");
    }

    #[test]
    fn remembered_players_is_capped_and_preserves_active_keys() {
        let base = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..");
        let scene = SectorScene::load_glb(base.join("assets/scenes/concord_valley.glb")).unwrap();
        let pilot_tuning = crate::PilotTuning::load_ron(base.join("assets/tuning/pilot.ron")).unwrap();
        let sim = HeadlessSimulation::new(&scene, pilot_tuning);
        let mut host = HostSessionCore::new(&scene, sim, SkirmishConfig::default());
        host.set_player_identity(PlayerId(1), "HostActive", Some("active-host-key"), None);
        for i in 0..(MAX_REMEMBERED_PLAYERS - 1) {
            host.remembered_players.insert(
                format!("stale-{i}"),
                RememberedLobbyPref {
                    display_name: format!("Old {i}"),
                    faction: Faction::ContinentalMilitia,
                    selected_frame: FrameModelKind::Minuteman,
                    hangar_loadout: None,
                },
            );
        }
        assert_eq!(host.remembered_players.len(), MAX_REMEMBERED_PLAYERS);
        host.set_player_identity(PlayerId(1), "HostActive", Some("active-host-key-2"), None);
        assert_eq!(host.remembered_players.len(), MAX_REMEMBERED_PLAYERS);
        assert!(host.remembered_players.contains_key("active-host-key-2"));
    }
}
