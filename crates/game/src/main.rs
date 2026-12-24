mod atmosphere;
mod audio;
mod chassis;
mod combat_visuals;
mod dash_input;
mod deployment;
mod impact;
mod fonts;
mod fracture;
mod frame_trace;
mod frame_visuals;
mod graphics;
mod hangar_ui;
mod mantle;
mod menu_ui;
mod millrace;
mod motion;
mod net_steam;
mod pilot_hud;
mod practice;
mod renderer;
mod rig;
mod showcase;
mod story_ui;
mod tactical_map;
mod tools_of_war;
mod watcher;
mod workers;
mod water_impacts;

use std::collections::HashSet;
use std::env;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use audio::KnoxRadioAudio;
use combat_visuals::{
    DynamicMeshes, RemotePilotPose, ViewmodelState, append_infantry_bots, append_remote_pilots,
    append_skyward_rail_beam, build_combat_visuals,
};
use frame_visuals::{Equipment, EquipmentInput};
use glam::Vec3;
use menu_ui::{
    AppScreen, MatchEndedAction, MatchEndedState, MultiplayerModalAction, MultiplayerModalState,
    PauseAction, StagingLobbyAction, StagingLobbyState, StorySaveSummary, TitleAction,
    barn_hangar_orbit_camera, concord_valley_lobby_camera,
};
use net_steam::{SharedSteamSession, SteamRelayClient, SteamRelayHost};
use orbital_rebellion_engine::{
    ArmPoseSnapshot, ArmSide, BarnHangarProfile, CameraMode, ChassisPowerState,
    ClientConnectionState, ClientNetSession, ClientSessionCore, CombatEvent, DeploymentSector,
    DualScaleNavMaps, FIXED_DT, Faction, FinaleConfig, FinaleEvent, FrameCombatEvent,
    FrameCombatSnapshot, FrameEvent, FrameModelKind, FramePrototype, FrameSnapshot, FrameTuning,
    FrameVariantCatalog, GameMode, HeadlessSimulation, HostNetSession, HostSessionCore,
    KnoxBarkCatalog, KnoxBarkEvent, KnoxCoreState, KnoxEvent, KnoxPosture, LimbSocket,
    LobbyPlayerSummary, MAX_HUMAN_PLAYERS, MatchPhase, NetInputFrame, PilotInput, PilotSnapshot,
    PilotTuning, PlayerId, PlayerNetState, RoomCode, SectorScene, SkirmishConfig, SkirmishEvent,
    StoryCampaignState, StoryEvent, TacticalCommand, TraversalState, WeaponCatalog,
    clamp_multiplayer_frame, normalize_frame_for_faction,
};
use pilot_hud::{HudParams, draw_pilot_hud};
use renderer::{
    CameraView, CockpitOverlayState, FrameDrawCall, FrameStatus, GpuRenderer, RenderFrameParams,
};
use watcher::{AssetWatcher, ChangedAssets, WatchedPaths};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{DeviceEvent, DeviceId, ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{CursorGrabMode, Window, WindowId};

const MAX_FRAME_DT: f32 = 0.1;
const CAMERA_BLEND_SEC: f32 = 0.35;

struct AssetPaths {
    sky_shader: PathBuf,
    surface_shader: PathBuf,
    cockpit_shader: PathBuf,
    pilot_tuning: PathBuf,
    frame_tuning: PathBuf,
    frame_variants: PathBuf,
    weapons_tuning: PathBuf,
    knox_barks: PathBuf,
    pilot_nav: PathBuf,
    frame_nav: PathBuf,
    courtyard_scene: PathBuf,
    concord_scene: PathBuf,
    concord_pilot_nav: PathBuf,
    concord_frame_nav: PathBuf,
    barn_hangar_scene: PathBuf,
    star_fort_scene: PathBuf,
    star_fort_pilot_nav: PathBuf,
    star_fort_frame_nav: PathBuf,
    hangar_save_file: PathBuf,
    graphics_file: PathBuf,
    story_save_file: PathBuf,
    minuteman_model: PathBuf,
    royal_dragoon_model: PathBuf,
}

const ASSET_SENTINEL: &str = "assets/scenes/colonial_courtyard.glb";

fn resolve_asset_root(exe_dir: Option<&Path>, cwd: Option<&Path>, manifest_fallback: &Path) -> PathBuf {
    if let Some(dir) = exe_dir
        && dir.join(ASSET_SENTINEL).exists()
    {
        return dir.to_path_buf();
    }
    if let Some(dir) = cwd
        && dir.join(ASSET_SENTINEL).exists()
    {
        return dir.to_path_buf();
    }
    manifest_fallback.to_path_buf()
}

impl AssetPaths {
    fn resolve() -> Self {
        let exe_dir = env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf));
        let manifest_fallback = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
        let root = resolve_asset_root(exe_dir.as_deref(), Some(Path::new(".")), &manifest_fallback);
        Self {
            sky_shader: root.join("assets/shaders/sky_crown.wgsl"),
            surface_shader: root.join("assets/shaders/surface.wgsl"),
            cockpit_shader: root.join("assets/shaders/cockpit_crack.wgsl"),
            pilot_tuning: root.join("assets/tuning/pilot.ron"),
            frame_tuning: root.join("assets/tuning/frame.ron"),
            frame_variants: root.join("assets/tuning/frame_variants.ron"),
            weapons_tuning: root.join("assets/tuning/weapons.ron"),
            knox_barks: root.join("assets/tuning/knox_barks.ron"),
            pilot_nav: root.join("assets/nav/colonial_courtyard_pilot.nav"),
            frame_nav: root.join("assets/nav/colonial_courtyard_frame.nav"),
            courtyard_scene: root.join("assets/scenes/colonial_courtyard.glb"),
            concord_scene: root.join("assets/scenes/concord_valley.glb"),
            concord_pilot_nav: root.join("assets/nav/concord_valley_pilot.nav"),
            concord_frame_nav: root.join("assets/nav/concord_valley_frame.nav"),
            barn_hangar_scene: root.join("assets/scenes/barn_hangar.glb"),
            star_fort_scene: root.join("assets/scenes/coastal_star_fort.glb"),
            star_fort_pilot_nav: root.join("assets/nav/coastal_star_fort_pilot.nav"),
            star_fort_frame_nav: root.join("assets/nav/coastal_star_fort_frame.nav"),
            hangar_save_file: root.join("saves/barn_hangar_profile.ron"),
            graphics_file: root.join("saves/graphics.ron"),
            story_save_file: root.join("saves/story_campaign.ron"),
            minuteman_model: root.join(FrameModelKind::Minuteman.default_glb_path()),
            royal_dragoon_model: root.join(FrameModelKind::RoyalDragoon.default_glb_path()),
        }
    }
    fn sector_paths(&self, sector: ActiveSector) -> (&std::path::Path, Option<(&std::path::Path, &std::path::Path)>) {
        match sector {
            ActiveSector::Courtyard => (
                &self.courtyard_scene,
                Some((&self.pilot_nav, &self.frame_nav)),
            ),
            ActiveSector::ConcordValley => (
                &self.concord_scene,
                Some((&self.concord_pilot_nav, &self.concord_frame_nav)),
            ),
            ActiveSector::BarnHangar => (&self.barn_hangar_scene, None),
            ActiveSector::CoastalStarFort => (
                &self.star_fort_scene,
                Some((&self.star_fort_pilot_nav, &self.star_fort_frame_nav)),
            ),
        }
    }
}

fn apply_active_loadout(sim: &mut HeadlessSimulation, profile: &BarnHangarProfile) {
    if let Some(first_id) = sim.frames().first().map(|f| f.id) {
        let _ = sim.apply_chassis_loadout(first_id, &profile.active_loadout);
    }
}

fn load_story_save_summary(path: &Path) -> Option<StorySaveSummary> {
    if !path.exists() {
        return None;
    }
    let camp = StoryCampaignState::load_ron(path).ok()?;
    Some(StorySaveSummary {
        stage: camp.stage,
        bond_level: camp.knox_bond_level,
    })
}

fn sanitize_multiplayer_hangar_profile(
    profile: &mut BarnHangarProfile,
    variants: &FrameVariantCatalog,
) {
    if profile.active_loadout.base_kind == FrameModelKind::Prototype {
        eprintln!(
            "[hangar] clamping Story-exclusive Prototype Frame to Minuteman in Multiplayer profile"
        );
        profile.active_loadout =
            orbital_rebellion_engine::ChassisLoadout::standard(FrameModelKind::Minuteman, variants);
    }
}

fn initial_room_code(
    net_runtime: Option<&GameNetRuntime>,
    net_mode: Option<&NetLaunchMode>,
) -> Option<String> {
    let rt = net_runtime?;
    match rt {
        GameNetRuntime::UdpHost(h) => Some(RoomCode::udp(h.local_addr()).encode()),
        GameNetRuntime::SteamHost(h) => Some(RoomCode::SteamP2P(h.host_steam_id()).encode()),
        GameNetRuntime::UdpClient(_) | GameNetRuntime::SteamClient(_) => match net_mode? {
            NetLaunchMode::UdpJoin(addr) => Some(
                RoomCode::parse(addr).map_or_else(|_| format!("LOC-{addr}"), |c| c.encode()),
            ),
            NetLaunchMode::SteamJoin(id) => Some(RoomCode::SteamP2P(*id).encode()),
            NetLaunchMode::UdpHost(_) | NetLaunchMode::SteamHost => None,
        },
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ActiveSector {
    Courtyard,
    ConcordValley,
    BarnHangar,
    CoastalStarFort,
}

enum GameNetRuntime {
    UdpHost(Box<HostNetSession>),
    UdpClient(Box<ClientNetSession>),
    SteamHost(Box<SteamRelayHost>),
    SteamClient(Box<SteamRelayClient>),
}

impl GameNetRuntime {
    fn step(&mut self, input: NetInputFrame, dt: f32) {
        match self {
            Self::UdpHost(h) => h.step(input, dt),
            Self::UdpClient(c) => c.step(input, dt),
            Self::SteamHost(h) => h.step(input, dt),
            Self::SteamClient(c) => c.step(input, dt),
        }
    }

    fn shutdown_host(&mut self, reason: &str) {
        match self {
            Self::UdpHost(h) => h.shutdown_gracefully(reason),
            Self::SteamHost(h) => h.shutdown_gracefully(reason),
            Self::UdpClient(c) => c.disconnect(),
            Self::SteamClient(c) => c.disconnect(),
        }
    }

    fn is_client(&self) -> bool {
        matches!(self, Self::UdpClient(_) | Self::SteamClient(_))
    }

    fn host_core(&self) -> Option<&HostSessionCore> {
        match self {
            Self::UdpHost(h) => Some(&h.core),
            Self::SteamHost(h) => Some(&h.core),
            _ => None,
        }
    }

    fn host_core_mut(&mut self) -> Option<&mut HostSessionCore> {
        match self {
            Self::UdpHost(h) => Some(&mut h.core),
            Self::SteamHost(h) => Some(&mut h.core),
            _ => None,
        }
    }

    fn client_core(&self) -> Option<&ClientSessionCore> {
        match self {
            Self::UdpClient(c) => Some(&c.core),
            Self::SteamClient(c) => Some(&c.core),
            _ => None,
        }
    }

    fn client_core_mut(&mut self) -> Option<&mut ClientSessionCore> {
        match self {
            Self::UdpClient(c) => Some(&mut c.core),
            Self::SteamClient(c) => Some(&mut c.core),
            _ => None,
        }
    }

    fn is_host(&self) -> bool {
        matches!(self, Self::UdpHost(_) | Self::SteamHost(_))
    }

    fn hud_state(&self) -> (Vec<RemotePilotPose>, Option<String>, Option<String>) {
        match self {
            Self::UdpHost(h) => host_hud_state(&h.core, "UDP HOST"),
            Self::SteamHost(h) => {
                host_hud_state(&h.core, &format!("STEAM HOST {}", h.host_steam_id()))
            }
            Self::UdpClient(c) => client_hud_state(&c.core, "UDP"),
            Self::SteamClient(c) => client_hud_state(&c.core, "STEAM"),
        }
    }
}

fn host_hud_state(
    core: &HostSessionCore,
    label: &str,
) -> (Vec<RemotePilotPose>, Option<String>, Option<String>) {
    let remote = core
        .all_players()
        .into_iter()
        .filter(|p| p.player_id != PlayerId(1))
        .filter_map(|p| RemotePilotPose::on_foot(&p, Vec3::from_array(p.position)))
        .collect();
    let badge = format!(
        "ONLINE {label} — {}/{MAX_HUMAN_PLAYERS} PILOTS · CORE #1",
        core.connected_player_count()
    );
    (remote, Some(badge), None)
}

fn client_hud_state(
    core: &ClientSessionCore,
    label: &str,
) -> (Vec<RemotePilotPose>, Option<String>, Option<String>) {
    match &core.state {
        ClientConnectionState::Connecting => {
            (Vec::new(), Some(format!("ONLINE {label} — CONNECTING...")), None)
        }
        ClientConnectionState::Connected { player_id, core_id } => {
            let alpha = core.interpolation_alpha();
            let mut remote = Vec::new();
            let mut count = 1;
            if let Some(snap) = &core.latest_snapshot {
                count = snap.players.len();
                for p in &snap.players {
                    if p.player_id != *player_id {
                        let pos = core
                            .interpolated_remote_player(p.player_id, alpha)
                            .unwrap_or_else(|| Vec3::from_array(p.position));
                        remote.extend(RemotePilotPose::on_foot(p, pos));
                    }
                }
            }
            let badge = format!(
                "ONLINE {label} CLIENT — {count}/{MAX_HUMAN_PLAYERS} PILOTS · CORE #{}",
                core_id.0
            );
            (remote, Some(badge), None)
        }
        ClientConnectionState::ReturnedToMenu { reason } => (Vec::new(), None, Some(reason.clone())),
    }
}

fn steam_app_id() -> u32 {
    env::var("ORBITAL_STEAM_APP_ID")
        .ok()
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(480)
}

fn init_net_runtime(
    mode: &NetLaunchMode,
    steam_session: &mut SharedSteamSession,
    scene: &SectorScene,
    sim: &HeadlessSimulation,
    nav_maps: Option<DualScaleNavMaps>,
    knox_barks: KnoxBarkCatalog,
) -> (Option<GameNetRuntime>, Option<String>) {
    let make_host_sim = || {
        let mut s = HeadlessSimulation::with_all_catalogs(
            scene,
            sim.tuning().clone(),
            sim.weapons().clone(),
            sim.frame_tuning().clone(),
            sim.frame_variants().clone(),
        );
        s.update_knox_barks(knox_barks.clone());
        if let Some(nav) = nav_maps.clone() {
            s.set_nav_maps(nav);
        }
        s
    };
    match mode {
        NetLaunchMode::UdpHost(port) => {
            match HostNetSession::bind_loopback(*port, scene, make_host_sim(), SkirmishConfig::default()) {
                Ok(host) => {
                    let code = RoomCode::udp(host.local_addr()).encode();
                    let msg = format!("ONLINE HOST READY — {code}");
                    (Some(GameNetRuntime::UdpHost(Box::new(host))), Some(msg))
                }
                Err(err) => (None, Some(format!("NET HOST FAILED: {err}"))),
            }
        }
        NetLaunchMode::UdpJoin(addr_str) => match addr_str.parse::<std::net::SocketAddr>() {
            Ok(addr) => {
                let cid = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_millis() as u64;
                match ClientNetSession::connect_loopback(addr, cid) {
                    Ok(client) => (
                        Some(GameNetRuntime::UdpClient(Box::new(client))),
                        Some(format!("CONNECTING TO {}...", RoomCode::udp(addr).encode())),
                    ),
                    Err(err) => (None, Some(format!("NET JOIN FAILED: {err}"))),
                }
            }
            Err(err) => (None, Some(format!("INVALID HOST ADDRESS '{addr_str}': {err}"))),
        },
        NetLaunchMode::SteamHost => match steam_session.ensure_initialized() {
            Ok(steam) => match SteamRelayHost::start(
                steam,
                MAX_HUMAN_PLAYERS - 1,
                scene,
                make_host_sim(),
                SkirmishConfig::default(),
            ) {
                Ok(host) => {
                    let code = RoomCode::SteamP2P(host.host_steam_id()).encode();
                    steam_session.set_host_rich_presence(&code);
                    let msg = format!("STEAM P2P HOST — {code}");
                    (Some(GameNetRuntime::SteamHost(Box::new(host))), Some(msg))
                }
                Err(err) => (None, Some(err)),
            },
            Err(err) => (None, Some(err)),
        },
        NetLaunchMode::SteamJoin(steam_id) => match steam_session.ensure_initialized() {
            Ok(steam) => match SteamRelayClient::join(steam, *steam_id) {
                Ok(client) => {
                    let code = RoomCode::SteamP2P(*steam_id).encode();
                    (
                        Some(GameNetRuntime::SteamClient(Box::new(client))),
                        Some(format!("JOINING STEAM ROOM {code}...")),
                    )
                }
                Err(err) => (None, Some(err)),
            },
            Err(err) => (None, Some(err)),
        },
    }
}

fn parse_connect_target(raw: &str) -> Result<NetLaunchMode, String> {
    let trimmed = raw.trim();
    match RoomCode::parse(trimmed) {
        Ok(RoomCode::SteamP2P(id)) => Ok(NetLaunchMode::SteamJoin(id)),
        Ok(RoomCode::Udp(addr)) => Ok(NetLaunchMode::UdpJoin(addr)),
        Err(err) => {
            if let Ok(steam_id) = trimmed.parse::<u64>()
                && steam_id > 0
            {
                Ok(NetLaunchMode::SteamJoin(steam_id))
            } else {
                Err(err.to_string())
            }
        }
    }
}

fn refresh_mp_modal_steam_state(state: &mut AppState) {
    state.mp_modal.steam_online = state.steam_session.is_online();
    state.mp_modal.steam_name = state.steam_session.local_display_name();
    state.mp_modal.steam_offline_reason = state
        .steam_session
        .offline_reason()
        .map(str::to_string);
    state.mp_modal.friends = state.steam_session.friends_snapshot();
    state.mp_modal.active_room_code = state.room_code.clone();
    state.mp_modal.is_hosting = matches!(
        state.net_runtime.as_ref(),
        Some(GameNetRuntime::SteamHost(_))
    );
    state.mp_modal.last_friends_refresh_sec = state.start_time.elapsed().as_secs_f32();
}

fn make_process_reconnect_key() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    format!("local-{}-{nanos}", std::process::id())
}

fn resolve_reconnect_key(steam_session: &SharedSteamSession, fallback: &str) -> String {
    steam_session
        .local_steam_id()
        .map(|id| format!("steam:{id}"))
        .unwrap_or_else(|| fallback.to_string())
}

fn apply_local_lobby_identity(
    rt: &mut GameNetRuntime,
    steam_session: &SharedSteamSession,
    fallback_reconnect_key: &str,
    hangar_profile: &BarnHangarProfile,
    local_faction: Faction,
    local_frame: FrameModelKind,
    local_ready: bool,
) {
    let key = resolve_reconnect_key(steam_session, fallback_reconnect_key);
    let mut loadout = hangar_profile.active_loadout.clone();
    loadout.base_kind = clamp_multiplayer_frame(loadout.base_kind);
    let display_name = if steam_session.is_online() {
        steam_session.local_display_name()
    } else if rt.is_host() {
        "Host".to_string()
    } else {
        "Pilot".to_string()
    };
    if let Some(host) = rt.host_core_mut() {
        host.set_player_identity(PlayerId(1), &display_name, Some(&key), Some(loadout));
        host.update_player_lobby_selection(PlayerId(1), local_faction, local_frame, local_ready);
    } else if let Some(client) = rt.client_core_mut() {
        client.configure_identity(display_name, key, Some(loadout));
    }
}

fn leave_multiplayer_to_title(
    state: &mut AppState,
    paths: &AssetPaths,
    reason_toast: Option<String>,
) {
    if let Some(mut rt) = state.net_runtime.take() {
        rt.shutdown_host("host returned to title");
    }
    state.steam_session.clear_rich_presence();
    state.room_code = None;
    state.story_campaign = None;
    state.game_mode = GameMode::MultiplayerSkirmish;
    state.tactical_map_open = false;
    state.hangar_ui_open = false;
    state.foundry_return_to_title = false;
    state.mp_return_to_pause = false;
    state.mp_return_to_lobby = false;
    state.net_order_zone_queued = None;
    state.local_mp_ready = false;
    state.last_synced_lobby_pid = None;
    state.story_save_summary = load_story_save_summary(&paths.story_save_file);
    set_cursor_capture(&state.window, &mut state.cursor_captured, false);
    state.keys.clear();
    state.fire_held = false;
    state.rmb_held = false;
    if let Err(err) = load_sector_into_state(state, paths, ActiveSector::BarnHangar) {
        state.toast = Some((format!("TITLE LOAD FAILED: {err}"), Instant::now()));
    }
    if let Some(msg) = reason_toast {
        state.toast = Some((msg, Instant::now()));
    }
    state.screen = AppScreen::TitleMenu;
}

fn launch_multiplayer_session(
    state: &mut AppState,
    paths: &AssetPaths,
    mode: &NetLaunchMode,
) -> Result<String, String> {
    // Pre-check Steam availability before unloading the current scene so offline hosts stay put.
    if matches!(mode, NetLaunchMode::SteamHost | NetLaunchMode::SteamJoin(_)) {
        state.steam_session.ensure_initialized()?;
    }

    let (scene_path, nav_paths) = paths.sector_paths(ActiveSector::ConcordValley);
    let scene = SectorScene::load_glb(scene_path).map_err(|e| e.to_string())?;
    let nav_maps = nav_paths.and_then(|(p_nav, f_nav)| DualScaleNavMaps::load_files(p_nav, f_nav).ok());
    let knox_barks = KnoxBarkCatalog::load_ron(&paths.knox_barks)
        .unwrap_or_else(|_| KnoxBarkCatalog::embedded_default());

    // Shut down and drop the previous runtime before creating a new one so re-hosting UDP on
    // the same port or re-hosting Steam never collides on AddrInUse or dual SteamServerTransport.
    if let Some(mut old_rt) = state.net_runtime.take() {
        old_rt.shutdown_host("Host started a new session");
        state.room_code = None;
        drop(old_rt);
        state.steam_session.clear_rich_presence();
    }

    let (new_rt, msg) = init_net_runtime(
        mode,
        &mut state.steam_session,
        &scene,
        &state.sim,
        nav_maps.clone(),
        knox_barks.clone(),
    );
    let Some(mut rt) = new_rt else {
        state.net_runtime = None;
        state.room_code = None;
        state.mp_return_to_pause = false;
        state.mp_return_to_lobby = false;
        state.keys.clear();
        state.fire_held = false;
        state.rmb_held = false;
        set_cursor_capture(&state.window, &mut state.cursor_captured, false);
        state.screen = AppScreen::TitleMenu;
        refresh_mp_modal_steam_state(state);
        return Err(msg.unwrap_or_else(|| "Failed to start multiplayer session".to_string()));
    };

    state.local_mp_ready = false;
    state.last_synced_lobby_pid = None;
    state.local_mp_frame =
        normalize_frame_for_faction(state.local_mp_faction, state.local_mp_frame);
    apply_local_lobby_identity(
        &mut rt,
        &state.steam_session,
        &state.local_reconnect_key,
        &state.hangar_profile,
        state.local_mp_faction,
        state.local_mp_frame,
        state.local_mp_ready,
    );

    let mut sim = HeadlessSimulation::with_all_catalogs(
        &scene,
        state.sim.tuning().clone(),
        state.sim.weapons().clone(),
        state.sim.frame_tuning().clone(),
        state.sim.frame_variants().clone(),
    );
    sim.update_knox_barks(knox_barks);
    if let Some(nav) = nav_maps {
        sim.set_nav_maps(nav);
    }
    apply_active_loadout(&mut sim, &state.hangar_profile);
    configure_sector_mode(&mut sim, ActiveSector::ConcordValley, &scene);
    state.renderer.upload_scene(&scene);
    state.dynamic_meshes.set_surfaces(&scene);

    let code = initial_room_code(Some(&rt), Some(mode));
    state.room_code = code;
    state.net_runtime = Some(rt);
    state.prev_snap = sim.snapshot();
    state.prev_frames = sim.frames();
    state.prev_frame_combats = sim.frame_combat_snapshots();
    state.last_cam_key = (state.prev_snap.active_frame_id, state.prev_snap.camera_mode);
    state.cam_blend = None;
    state.active_bark = None;
    state.finale_subtitle = None;
    state.sim = sim;
    state.current_sector = ActiveSector::ConcordValley;
    state.mission = None;
    state.story_campaign = None;
    state.game_mode = GameMode::MultiplayerSkirmish;
    state.tactical_map_open = false;
    state.hangar_ui_open = false;
    state.foundry_return_to_title = false;
    state.mp_return_to_pause = false;
    state.mp_return_to_lobby = false;
    state.keys.clear();
    state.fire_held = false;
    state.rmb_held = false;
    set_cursor_capture(&state.window, &mut state.cursor_captured, false);
    state.screen = AppScreen::StagingLobby;
    refresh_mp_modal_steam_state(state);
    Ok(msg.unwrap_or_else(|| "MULTIPLAYER SESSION STARTED".to_string()))
}

struct AppState {
    window: Arc<Window>,
    renderer: GpuRenderer,
    egui_ctx: egui::Context,
    graphics: graphics::GraphicsSettings,
    egui_state: egui_winit::State,
    sim: HeadlessSimulation,
    watcher: AssetWatcher,
    knox_audio: KnoxRadioAudio,
    active_bark: Option<(KnoxBarkEvent, Instant)>,

    keys: HashSet<KeyCode>,
    cursor_captured: bool,
    fire_held: bool,
    rmb_held: bool,
    pending_look: (f32, f32),
    jump_queued: bool,
    dash: dash_input::Queue,
    grapple_queued: bool,
    reload_queued: bool,
    interact_queued: bool,
    eject_queued: bool,
    toggle_camera_queued: bool,
    extract_core_queued: bool,
    jettison_queued: bool,
    knox_posture_queued: Option<KnoxPosture>,
    cycle_knox_posture_queued: bool,

    dynamic_meshes: DynamicMeshes,
    frame_draws: Vec<FrameDrawCall>,
    equipment: Equipment,
    workers: Option<rayon::ThreadPool>,
    deployment: deployment::Deck,
    sortie: Option<practice::Sortie>,
    mission: Option<millrace::Mission>,
    yard_layout: Option<SectorScene>,
    melee_queue: bool,
    melee_mouse: bool,
    contact: impact::Feedback,
    motion: motion::Motion,
    check_stride: bool,
    hit_marker_timer: f32,
    kill_marker_timer: f32,

    last_cam_key: (Option<u32>, CameraMode),
    last_rendered_cam: CameraView,
    cam_blend: Option<(CameraView, f32)>,

    prev_snap: PilotSnapshot,
    prev_frames: Vec<FrameSnapshot>,
    prev_frame_combats: Vec<FrameCombatSnapshot>,
    prev_belt: Option<(u32, f32)>,
    accumulator: f32,
    last_frame: Instant,
    start_time: Instant,
    fps_smooth: f32,
    frames_rendered: u64,
    toast: Option<(String, Instant)>,
    tactical_map_open: bool,
    pip_focus: Vec3,
    last_pip_render: Instant,
    net_runtime: Option<GameNetRuntime>,
    net_order_zone_queued: Option<orbital_rebellion_engine::CapturePointId>,
    steam_session: SharedSteamSession,
    mp_modal: MultiplayerModalState,
    mp_return_to_pause: bool,
    mp_return_to_lobby: bool,
    local_mp_faction: Faction,
    local_mp_frame: FrameModelKind,
    local_mp_ready: bool,
    local_reconnect_key: String,
    last_synced_lobby_pid: Option<PlayerId>,
    hangar_profile: BarnHangarProfile,
    hangar_ui_open: bool,
    foundry_return_to_title: bool,
    current_sector: ActiveSector,
    game_mode: GameMode,
    story_campaign: Option<StoryCampaignState>,
    story_save_summary: Option<StorySaveSummary>,
    screen: AppScreen,
    room_code: Option<String>,
    overdrive_queued: bool,
    finale_subtitle: Option<String>,
}

/// Wall time between successful presents includes simulation, submission,
/// driver back-pressure and scheduling. The scripted simulation clock stays
/// independent of these measurements.
#[derive(Default)]
struct FrameTiming {
    trace: Option<frame_trace::Trace>,
    previous: Option<Instant>,
    intervals: Vec<Duration>,
    cpu: [Duration; 5],
    uploads: Vec<Duration>,
    outlined_bytes: u64,
    max_outlined_bytes: usize,
    worker_mask: u64,
}

struct TimingStats {
    median: f64,
    p95: f64,
    p99: f64,
    max: f64,
    peak_frame: u64,
    over_33_33_ms: usize,
}

impl FrameTiming {
    const WARMUP: u64 = 32;

    fn outlined_size(meshes: &DynamicMeshes, equipment: &Equipment) -> usize {
        let (vertices, indices) = equipment.batches.iter().fold(
            (meshes.outlined_verts.len(), meshes.outlined_indices.len()),
            |(v, i), batch| (v + batch.vertices.len(), i + batch.indices.len()),
        );
        if vertices == 0 || indices == 0 {
            return 0;
        }
        vertices * size_of::<orbital_rebellion_engine::SceneVertex>() + indices * size_of::<u32>()
    }

    fn record_cpu(&mut self, spans: [Duration; 5], bytes: usize, workers: u64) {
        self.uploads.push(spans[4]);
        self.outlined_bytes += bytes as u64;
        self.max_outlined_bytes = self.max_outlined_bytes.max(bytes);
        self.worker_mask |= workers;
        for (counter, elapsed) in self.cpu.iter_mut().zip(spans) {
            *counter += elapsed;
        }
    }

    fn presented(&mut self, frame: u64, now: Instant) {
        if frame >= Self::WARMUP
            && let Some(last) = self.previous.replace(now)
        {
            self.intervals.push(now.duration_since(last));
        }
    }

    fn metrics(&mut self) -> Option<(f64, TimingStats)> {
        let n = self.intervals.len();
        let elapsed = self.intervals.iter().sum::<Duration>().as_secs_f64();
        if n == 0 || elapsed == 0.0 {
            return None;
        }
        Some((n as f64 / elapsed, Self::summarize(&mut self.intervals)))
    }

    fn summarize(samples: &mut [Duration]) -> TimingStats {
        let n = samples.len();
        // The first measured interval ends on zero-based frame WARMUP.
        let peak = samples.iter().enumerate().max_by_key(|(_, t)| **t).unwrap().0;
        samples.sort_unstable();
        let ms = |index: usize| samples[index].as_secs_f64() * 1000.;
        TimingStats {
            median: (ms((n - 1) / 2) + ms(n / 2)) * 0.5,
            p95: ms((n * 95).div_ceil(100) - 1),
            p99: ms((n * 99).div_ceil(100) - 1),
            max: ms(n - 1),
            peak_frame: Self::WARMUP + peak as u64,
            over_33_33_ms: n - samples.partition_point(|t| *t <= Duration::from_micros(33_330)),
        }
    }
}

struct App {
    shot: Option<showcase::Shot>,
    movie: Option<std::fs::File>,
    capture_graphics: Option<graphics::GraphicsSettings>,
    benchmark: Option<FrameTiming>,
    paths: AssetPaths,
    sector: ActiveSector,
    smoke_test_frames: Option<u64>,
    net_mode: Option<NetLaunchMode>,
    game_mode: GameMode,
    initial_screen: AppScreen,
    startup_toast: Option<String>,
    state: Option<AppState>,
    init_error: Option<String>,
}

impl App {
    fn new(
        paths: AssetPaths,
        sector: ActiveSector,
        smoke_test_frames: Option<u64>,
        net_mode: Option<NetLaunchMode>,
        game_mode: GameMode,
        initial_screen: AppScreen,
        startup_toast: Option<String>,
    ) -> Self {
        Self {
            shot: None,
            movie: None,
            capture_graphics: None,
            benchmark: None,
            paths,
            sector,
            smoke_test_frames,
            net_mode,
            game_mode,
            initial_screen,
            startup_toast,
            state: None,
            init_error: None,
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.state.is_some() || self.init_error.is_some() {
            return;
        }
        let title = if self.initial_screen == AppScreen::TitleMenu {
            "Orbital Rebellion"
        } else {
            match self.sector {
                ActiveSector::Courtyard => "Orbital Rebellion — Colonial Courtyard Slice",
                ActiveSector::ConcordValley => "Orbital Rebellion — Concord Valley Skirmish (24v24)",
                ActiveSector::BarnHangar => "Orbital Rebellion — Barn Hangar Foundry Refit",
                ActiveSector::CoastalStarFort => "Orbital Rebellion — Coastal Star-Fort Climax",
            }
        };
        let attrs = Window::default_attributes()
            .with_title(format!("{title}  ·  v{}", env!("CARGO_PKG_VERSION")))
            .with_inner_size(LogicalSize::new(1280.0, 720.0));
        let attrs = if self.shot.is_some() {
            attrs
                .with_inner_size(winit::dpi::PhysicalSize::new(1600, 900))
                .with_resizable(false)
        } else {
            attrs
        };
        let window = match event_loop.create_window(attrs) {
            Ok(w) => Arc::new(w),
            Err(e) => {
                self.init_error = Some(format!("create_window failed: {e}"));
                event_loop.exit();
                return;
            }
        };

        let (scene_path, nav_paths) = self.paths.sector_paths(self.sector);
        let mut scene = match SectorScene::load_glb(scene_path) {
            Ok(s) => s,
            Err(e) => {
                self.init_error = Some(e.to_string());
                event_loop.exit();
                return;
            }
        };
        if let Some(shot) = self.shot {
            shot.dress_set(&mut scene);
        }
        let tuning = match PilotTuning::load_ron(&self.paths.pilot_tuning) {
            Ok(t) => t,
            Err(e) => {
                self.init_error = Some(e.to_string());
                event_loop.exit();
                return;
            }
        };
        let weapons = match WeaponCatalog::load_ron(&self.paths.weapons_tuning) {
            Ok(w) => w,
            Err(e) => {
                self.init_error = Some(e.to_string());
                event_loop.exit();
                return;
            }
        };
        let frame_tuning = match FrameTuning::load_ron(&self.paths.frame_tuning) {
            Ok(f) => f,
            Err(e) => {
                self.init_error = Some(e.to_string());
                event_loop.exit();
                return;
            }
        };
        let frame_variants = match FrameVariantCatalog::load_ron(&self.paths.frame_variants) {
            Ok(v) => v,
            Err(e) => {
                eprintln!("[variants] falling back to embedded frame_variants.ron: {e}");
                FrameVariantCatalog::embedded_default()
            }
        };
        let knox_barks = match KnoxBarkCatalog::load_ron(&self.paths.knox_barks) {
            Ok(b) => b,
            Err(e) => {
                eprintln!("[knox] falling back to embedded knox_barks.ron: {e}");
                KnoxBarkCatalog::embedded_default()
            }
        };
        let nav_maps = nav_paths.and_then(|(pilot_nav_path, frame_nav_path)| {
            DualScaleNavMaps::load_files(pilot_nav_path, frame_nav_path)
                .inspect_err(|e| {
                    eprintln!("[nav] failed to load baked .nav maps ({e}); Knox using direct steering");
                })
                .ok()
        });
        let minuteman =
            match FramePrototype::load_glb(FrameModelKind::Minuteman, &self.paths.minuteman_model) {
                Ok(p) => p,
                Err(e) => {
                    self.init_error = Some(e.to_string());
                    event_loop.exit();
                    return;
                }
            };
        let dragoon = match FramePrototype::load_glb(
            FrameModelKind::RoyalDragoon,
            &self.paths.royal_dragoon_model,
        ) {
            Ok(p) => p,
            Err(e) => {
                self.init_error = Some(e.to_string());
                event_loop.exit();
                return;
            }
        };
        let renderer = match GpuRenderer::new(
            Arc::clone(&window),
            &scene,
            &minuteman,
            &dragoon,
            [
                &self.paths.sky_shader,
                &self.paths.surface_shader,
                &self.paths.cockpit_shader,
            ],
            self.benchmark.is_some(),
        ) {
            Ok(r) => r,
            Err(e) => {
                self.init_error = Some(e);
                event_loop.exit();
                return;
            }
        };

        let egui_ctx = egui::Context::default();
        egui_ctx.set_fonts(fonts::game_fonts());
        let egui_state = egui_winit::State::new(
            egui_ctx.clone(),
            egui::ViewportId::ROOT,
            window.as_ref(),
            Some(window.scale_factor() as f32),
            None,
            None,
        );

        let mut sim = HeadlessSimulation::with_all_catalogs(
            &scene,
            tuning,
            weapons,
            frame_tuning,
            frame_variants,
        );
        let story_campaign = if self.game_mode == GameMode::SoloStory {
            let camp = StoryCampaignState::load_ron(&self.paths.story_save_file)
                .unwrap_or_else(|_| StoryCampaignState::new(sim.frame_variants()));
            if let Some(first_id) = sim.frames().first().map(|f| f.id) {
                let _ = sim.apply_chassis_loadout(first_id, &camp.hangar_profile.active_loadout);
                sim.set_story_irreplaceable_frame(Some(first_id));
            }
            Some(camp)
        } else {
            None
        };
        let mut hangar_profile = BarnHangarProfile::load_ron(&self.paths.hangar_save_file)
            .unwrap_or_else(|_| {
                BarnHangarProfile::starter(FrameModelKind::Minuteman, sim.frame_variants())
            });
        sanitize_multiplayer_hangar_profile(&mut hangar_profile, sim.frame_variants());
        let story_save_summary = load_story_save_summary(&self.paths.story_save_file);
        if story_campaign.is_none() {
            apply_active_loadout(&mut sim, &hangar_profile);
        }
        let knox_barks_for_net = knox_barks.clone();
        let nav_maps_for_net = nav_maps.clone();
        sim.update_knox_barks(knox_barks);
        if let Some(nav) = nav_maps {
            sim.set_nav_maps(nav);
        }
        if let (ActiveSector::ConcordValley, Some(shot)) = (self.sector, self.shot) {
            sim.enable_skirmish(&scene, shot.valley_config());
        } else {
            configure_sector_mode(&mut sim, self.sector, &scene);
        }
        // Reproducible camera checks go through the actual boarding and camera controls.
        let test_view = match self.shot {
            Some(showcase::Shot::Action) => Some("chase".to_owned()),
            Some(_) => None,
            None => env::var("ORBITAL_VIEW").ok(),
        };
        if self.smoke_test_frames.is_some()
            && self.sector == ActiveSector::Courtyard
            && let Some(view) = test_view
            && matches!(view.as_str(), "chase" | "cockpit" | "stride")
            && let Some(frame) = sim.frames().first()
        {
            sim.set_pilot_pose(frame.position + Vec3::new(0.0, 0.05, 2.2), frame.yaw, -0.12);
            sim.step(
                PilotInput {
                    interact: true,
                    ..Default::default()
                },
                FIXED_DT,
            );
            sim.step(
                PilotInput {
                    toggle_camera: view == "cockpit",
                    ..Default::default()
                },
                FIXED_DT,
            );
            assert!(
                sim.active_frame().is_some(),
                "smoke test failed to board a Frame"
            );
        }
        if let Some(shot) = self.shot {
            shot.prepare_scene(&mut sim, &scene);
        }
        let knox_audio = KnoxRadioAudio::new();
        let prev_snap = sim.snapshot();
        let prev_frames = sim.frames();
        let prev_frame_combats = sim.frame_combat_snapshots();
        let initial_cam = CameraView {
            eye: prev_snap.eye_position,
            yaw: prev_snap.yaw,
            pitch: prev_snap.pitch,
            roll: prev_snap.roll,
        };
        let watcher = AssetWatcher::new(WatchedPaths {
            sky_shader: self.paths.sky_shader.clone(),
            surface_shader: self.paths.surface_shader.clone(),
            cockpit_shader: self.paths.cockpit_shader.clone(),
            pilot_tuning: self.paths.pilot_tuning.clone(),
            frame_tuning: self.paths.frame_tuning.clone(),
            frame_variants: self.paths.frame_variants.clone(),
            weapons_tuning: self.paths.weapons_tuning.clone(),
            knox_barks: self.paths.knox_barks.clone(),
            courtyard_scene: self.paths.courtyard_scene.clone(),
        });

        let mut steam_session = SharedSteamSession::new(steam_app_id());
        let local_reconnect_key = make_process_reconnect_key();
        let local_mp_faction = Faction::ContinentalMilitia;
        let local_mp_frame = FrameModelKind::Minuteman;
        let (mut net_runtime, net_toast_msg) = match &self.net_mode {
            Some(mode) => init_net_runtime(
                mode,
                &mut steam_session,
                &scene,
                &sim,
                nav_maps_for_net,
                knox_barks_for_net,
            ),
            None => (None, None),
        };
        if let Some(rt) = net_runtime.as_mut() {
            apply_local_lobby_identity(
                rt,
                &steam_session,
                &local_reconnect_key,
                &hangar_profile,
                local_mp_faction,
                local_mp_frame,
                false,
            );
        }
        let room_code = initial_room_code(net_runtime.as_ref(), self.net_mode.as_ref());
        let initial_screen = if self.net_mode.is_some() && net_runtime.is_none() {
            AppScreen::TitleMenu
        } else {
            self.initial_screen
        };
        let startup_toast = net_toast_msg
            .or_else(|| self.startup_toast.take())
            .map(|m| (m, Instant::now()));

        self.state = Some(AppState {
            window,
            renderer,
            egui_ctx,
            graphics: self
                .capture_graphics
                .unwrap_or_else(|| graphics::GraphicsSettings::load(&self.paths.graphics_file)),
            egui_state,
            sim,
            watcher,
            knox_audio,
            active_bark: None,
            keys: HashSet::new(),
            cursor_captured: false,
            fire_held: false,
            rmb_held: false,
            pending_look: (0.0, 0.0),
            jump_queued: false,
            dash: dash_input::Queue::default(),
            grapple_queued: false,
            reload_queued: false,
            interact_queued: false,
            eject_queued: false,
            toggle_camera_queued: false,
            extract_core_queued: false,
            jettison_queued: false,
            knox_posture_queued: None,
            cycle_knox_posture_queued: false,
            dynamic_meshes: DynamicMeshes::for_scene(&scene),
            frame_draws: Vec::new(),
            equipment: Equipment::default(),
            workers: workers::create(),
            deployment: deployment::Deck::default(),
            sortie: None,
            mission: None,
            yard_layout: None,
            melee_queue: false,
            melee_mouse: false,
            contact: impact::Feedback::default(),
            motion: motion::Motion::default(),
            check_stride: self.smoke_test_frames.is_some()
                && self.sector == ActiveSector::Courtyard
                && env::var("ORBITAL_VIEW").as_deref() == Ok("stride"),
            hit_marker_timer: 0.0,
            kill_marker_timer: 0.0,
            last_cam_key: (prev_snap.active_frame_id, prev_snap.camera_mode),
            last_rendered_cam: initial_cam,
            cam_blend: None,
            prev_snap,
            prev_frames,
            prev_frame_combats,
            prev_belt: None,
            accumulator: 0.0,
            last_frame: Instant::now(),
            start_time: Instant::now(),
            fps_smooth: 60.0,
            frames_rendered: 0,
            toast: startup_toast,
            tactical_map_open: false,
            pip_focus: Vec3::ZERO,
            last_pip_render: Instant::now() - Duration::from_secs(1),
            net_runtime,
            net_order_zone_queued: None,
            steam_session,
            mp_modal: MultiplayerModalState::default(),
            mp_return_to_pause: false,
            mp_return_to_lobby: false,
            local_mp_faction,
            local_mp_frame,
            local_mp_ready: false,
            local_reconnect_key,
            last_synced_lobby_pid: None,
            hangar_profile,
            hangar_ui_open: initial_screen == AppScreen::Playing
                && self.sector == ActiveSector::BarnHangar,
            foundry_return_to_title: false,
            current_sector: self.sector,
            game_mode: self.game_mode,
            story_campaign,
            story_save_summary,
            screen: initial_screen,
            room_code,
            overdrive_queued: false,
            finale_subtitle: None,
        });
        if let Some(shot) = self.shot
            && let Some(state) = self.state.as_mut()
            && let Err(err) = shot.practice(state, &self.paths)
        {
            self.init_error = Some(err);
            event_loop.exit();
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let Some(state) = self.state.as_mut() else {
            return;
        };

        // Ignore gameplay and menu hotkeys during a timed shot. Closing the
        // window or pressing Escape aborts the comparison before the next run.
        if self.benchmark.is_some() {
            match &event {
                WindowEvent::CloseRequested
                | WindowEvent::RedrawRequested
                | WindowEvent::Resized(_) => {}
                WindowEvent::KeyboardInput { event, .. }
                    if event.physical_key == PhysicalKey::Code(KeyCode::Escape) =>
                {
                    event_loop.exit();
                    return;
                }
                _ => return,
            }
        }
        let _ = state.egui_state.on_window_event(&state.window, &event);
        let had_controls = state.screen == AppScreen::Playing
            && !state.tactical_map_open && !state.hangar_ui_open;

        match event {
            WindowEvent::CloseRequested => {
                if let Some(rt) = &mut state.net_runtime {
                    rt.shutdown_host("host closed window");
                }
                state.steam_session.clear_rich_presence();
                event_loop.exit();
            }
            WindowEvent::Resized(size) => state.renderer.resize(size.width, size.height),
            WindowEvent::Focused(false) => {
                state.dash.clear();
                state.jump_queued = false;
                state.melee_queue = false;
                state.melee_mouse = false;
                set_cursor_capture(&state.window, &mut state.cursor_captured, false);
                state.keys.clear();
                state.fire_held = false;
                state.rmb_held = false;
            }
            WindowEvent::MouseInput {
                state: btn_state,
                button: MouseButton::Left,
                ..
            } => {
                if btn_state == ElementState::Pressed {
                    let story_failed = state.story_campaign.as_ref().is_some_and(|c| {
                        matches!(
                            c.status,
                            orbital_rebellion_engine::StoryMissionStatus::MissionFailed { .. }
                        )
                    });
                    if self.smoke_test_frames.is_none()
                        && state.screen == AppScreen::Playing
                        && !state.cursor_captured
                        && !state.tactical_map_open
                        && !state.hangar_ui_open
                        && !story_failed
                        && !state.egui_ctx.is_pointer_over_egui()
                    {
                        set_cursor_capture(&state.window, &mut state.cursor_captured, true);
                    } else if state.cursor_captured && state.screen == AppScreen::Playing {
                        state.fire_held = true;
                    }
                } else {
                    state.fire_held = false;
                }
            }
            WindowEvent::MouseInput {
                state: btn_state,
                button: MouseButton::Right,
                ..
            } => {
                if btn_state == ElementState::Pressed {
                    if state.cursor_captured {
                        state.rmb_held = true;
                        if state.sim.active_frame().is_none() {
                            state.grapple_queued = true;
                        }
                    }
                } else {
                    state.rmb_held = false;
                }
            }
            WindowEvent::MouseInput { state: button, button: MouseButton::Middle, .. } => {
                state.melee_mouse = button == ElementState::Pressed && state.cursor_captured
                    && state.screen == AppScreen::Playing && state.sim.active_frame().is_some();
                state.melee_queue |= state.melee_mouse;
            }
            WindowEvent::KeyboardInput { event, is_synthetic, .. } => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    match event.state {
                        ElementState::Pressed => {
                            if state.net_runtime.is_none() && dash_input::is_drive_key(code)
                                && let Some(frame) = state.sim.active_frame()
                            {
                                if event.repeat || is_synthetic || !had_controls {
                                    return;
                                }
                                state.dash.press(frame.id, code, &state.keys);
                            }
                            if code == KeyCode::Escape && !event.repeat {
                                if menu_ui::dismiss_graphics(&state.egui_ctx) {
                                    return;
                                }
                                state.melee_queue = false;
                                state.melee_mouse = false;
                                match state.screen {
                                    AppScreen::Operation => leave_multiplayer_to_title(state, &self.paths, None),
                                    AppScreen::Deployment => state.screen = AppScreen::TitleMenu,
                                    AppScreen::Playing => {
                                        if state.tactical_map_open {
                                            state.tactical_map_open = false;
                                        } else if state.hangar_ui_open {
                                            state.hangar_ui_open = false;
                                            if state.foundry_return_to_title {
                                                state.foundry_return_to_title = false;
                                                state.screen = AppScreen::TitleMenu;
                                            }
                                        } else {
                                            state.screen = AppScreen::Paused;
                                            set_cursor_capture(
                                                &state.window,
                                                &mut state.cursor_captured,
                                                false,
                                            );
                                            state.keys.clear();
                                            state.fire_held = false;
                                            state.rmb_held = false;
                                        }
                                    }
                                    AppScreen::Paused => {
                                        state.screen = AppScreen::Playing;
                                        if state.mission.is_some() {
                                            set_cursor_capture(&state.window, &mut state.cursor_captured, true);
                                        }
                                    }
                                    AppScreen::MultiplayerModal => {
                                        if state.mp_return_to_lobby {
                                            state.mp_return_to_lobby = false;
                                            state.screen = AppScreen::StagingLobby;
                                        } else if state.mp_return_to_pause {
                                            state.mp_return_to_pause = false;
                                            state.screen = AppScreen::Paused;
                                        } else {
                                            state.screen = AppScreen::TitleMenu;
                                        }
                                    }
                                    AppScreen::StagingLobby
                                    | AppScreen::TitleMenu
                                    | AppScreen::MatchEnded => {}
                                }
                            } else if state.screen == AppScreen::Operation && code == KeyCode::Enter && !event.repeat {
                                if let Err(err) = millrace::deploy(state, &self.paths, true) {
                                    state.toast = Some((err, Instant::now()));
                                }
                                return;
                            } else if code == KeyCode::F5 && !event.repeat {
                                let all = ChangedAssets {
                                    sky_shader: true,
                                    surface_shader: true,
                                    cockpit_shader: true,
                                    pilot_tuning: true,
                                    frame_tuning: true,
                                    frame_variants: true,
                                    weapons_tuning: true,
                                    knox_barks: true,
                                    courtyard_scene: true,
                                };
                                apply_reloads(state, &self.paths, all);
                            } else if state.screen != AppScreen::Playing {
                                // Ignore gameplay hotkeys outside active play.
                            } else if (code == KeyCode::Tab || code == KeyCode::KeyM)
                                && !event.repeat
                                && state.sim.skirmish_snapshot().is_some()
                            {
                                state.tactical_map_open = !state.tactical_map_open;
                                if state.tactical_map_open {
                                    set_cursor_capture(
                                        &state.window,
                                        &mut state.cursor_captured,
                                        false,
                                    );
                                    state.fire_held = false;
                                }
                            } else if state.mission.is_some()
                                && matches!(code, KeyCode::F2 | KeyCode::F3 | KeyCode::Backspace)
                            {
                                // Keep practice shortcuts and persistent salvage out of this sortie.
                                return;
                            } else if code == KeyCode::F3 && !event.repeat
                                && state.net_runtime.is_none() && state.story_campaign.is_none()
                                && !state.hangar_ui_open
                            {
                                if let Err(err) = practice::open(state, &self.paths) {
                                    state.toast = Some((err, Instant::now()));
                                }
                            } else if code == KeyCode::KeyT && !event.repeat
                                && !state.hangar_ui_open && state.net_runtime.is_none()
                                && let Some(order) = state.sortie.filter(|s| s.yard)
                            {
                                if let Err(err) = practice::deploy(state, &self.paths, order, true) {
                                    state.toast = Some((err, Instant::now()));
                                }
                            } else if code == KeyCode::Space && !event.repeat {
                                state.jump_queued = true;
                            } else if code == KeyCode::KeyF && !event.repeat {
                                if state.sim.active_frame().is_some() && state.net_runtime.is_none() {
                                    state.melee_queue = true;
                                } else {
                                    state.grapple_queued = true;
                                }
                            } else if code == KeyCode::KeyR && !event.repeat {
                                state.reload_queued = true;
                            } else if code == KeyCode::KeyE && !event.repeat {
                                state.interact_queued = true;
                            } else if code == KeyCode::KeyX && !event.repeat {
                                state.eject_queued = true;
                            } else if code == KeyCode::KeyV && !event.repeat {
                                if state.net_runtime.is_none() && !state.tactical_map_open
                                    && state.sim.active_frame().is_none()
                                    && matches!(state.sim.knox_snapshot().state, KnoxCoreState::AutonomousFrame { .. })
                                    && state.sim.skirmish_snapshot().is_some()
                                {
                                    if !state.sim.mark_knox_target() {
                                        state.toast = Some(("AIM AT AN ENEMY WITHIN 70 M".into(), Instant::now()));
                                    }
                                } else {
                                    state.toggle_camera_queued = true;
                                }
                            } else if code == KeyCode::KeyG && !event.repeat {
                                state.extract_core_queued = true;
                            } else if code == KeyCode::KeyJ && !event.repeat {
                                state.jettison_queued = true;
                            } else if code == KeyCode::KeyZ && !event.repeat {
                                state.overdrive_queued = true;
                            } else if code == KeyCode::KeyQ && !event.repeat {
                                state.cycle_knox_posture_queued = true;
                            } else if code == KeyCode::Digit1 && !event.repeat {
                                state.knox_posture_queued = Some(KnoxPosture::Follow);
                            } else if code == KeyCode::Digit2 && !event.repeat {
                                state.knox_posture_queued = Some(KnoxPosture::Guard);
                            } else if code == KeyCode::Digit3 && !event.repeat {
                                state.knox_posture_queued = Some(KnoxPosture::Suppress);
                            } else if code == KeyCode::Digit4 && !event.repeat {
                                state.knox_posture_queued = Some(KnoxPosture::Hold);
                            } else if code == KeyCode::Digit5 && !event.repeat {
                                state.knox_posture_queued = Some(KnoxPosture::Embark);
                            } else if !event.repeat && state.net_runtime.is_none() && !state.tactical_map_open
                                && let Some(zone) = squad_key(code)
                                && state.sim.squad_report().is_some()
                            {
                                state.sim.issue_tactical_command(TacticalCommand::OrderSquadObjective(zone));
                            } else if cfg!(debug_assertions) && code == KeyCode::KeyB && !event.repeat {
                                if let KnoxCoreState::AutonomousFrame { frame_id, .. } =
                                    state.sim.knox_snapshot().state
                                {
                                    state.sim.damage_frame_limb(frame_id, LimbSocket::Core, 500.0);
                                }
                            } else if cfg!(debug_assertions) && code == KeyCode::KeyK && !event.repeat {
                                if let Some(active) = state.sim.active_frame() {
                                    state.sim.damage_frame(active.id, 80.0);
                                }
                            } else if cfg!(debug_assertions) && code == KeyCode::KeyL && !event.repeat {
                                if let Some(active) = state.sim.active_frame() {
                                    state.sim.damage_frame_limb(active.id, LimbSocket::Head, 40.0);
                                }
                            } else if cfg!(debug_assertions) && code == KeyCode::KeyO && !event.repeat {
                                if let Some(active) = state.sim.active_frame() {
                                    state.sim.damage_frame_limb(active.id, LimbSocket::RightArm, 45.0);
                                }
                            } else if code == KeyCode::Backspace && !event.repeat {
                                state.sim.respawn_pilot();
                                state.prev_snap = state.sim.snapshot();
                                state.prev_frames = state.sim.frames();
                                state.prev_frame_combats = state.sim.frame_combat_snapshots();
                            } else if code == KeyCode::F2 && !event.repeat {
                                state.hangar_ui_open = !state.hangar_ui_open;
                                if state.hangar_ui_open {
                                    if let Some(ref mut camp) = state.story_campaign {
                                        camp.hangar_profile.harvest_combat_salvage(&state.sim);
                                        let _ = camp.save_ron(&self.paths.story_save_file);
                                    } else if !state.sortie.is_some_and(|s| s.yard) {
                                        // A resettable sparring partner cannot generate persistent salvage.
                                        state.hangar_profile.harvest_combat_salvage(&state.sim);
                                        let _ = state.hangar_profile.save_ron(&self.paths.hangar_save_file);
                                    }
                                    set_cursor_capture(&state.window, &mut state.cursor_captured, false);
                                    state.fire_held = false;
                                } else if state.foundry_return_to_title {
                                    state.foundry_return_to_title = false;
                                    state.screen = AppScreen::TitleMenu;
                                }
                            }
                            if state.screen == AppScreen::Playing {
                                state.keys.insert(code);
                            }
                        }
                        ElementState::Released => {
                            state.keys.remove(&code);
                        }
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                let now = Instant::now();
                let replay_seconds = self.shot.map(|shot| shot.elapsed(state.frames_rendered));
                let caption_time = replay_seconds
                    .map(|seconds| state.start_time + Duration::from_secs_f32(seconds));
                let dt = if let Some(shot) = self.shot {
                    let frame = state.frames_rendered as f32;
                    (shot.tick(frame + 1.) - shot.tick(frame)) * FIXED_DT
                } else {
                    now.duration_since(state.last_frame)
                        .as_secs_f32()
                        .min(MAX_FRAME_DT)
                };
                state.last_frame = now;
                if dt > 1e-4 {
                    state.fps_smooth = state.fps_smooth * 0.9 + (1.0 / dt) * 0.1;
                }

                if let Some(showcase::Shot::Rehearsal) = self.shot
                    && let Err(err) = showcase::rehearse(state, &self.paths)
                {
                    self.init_error = Some(err);
                    event_loop.exit();
                    return;
                }
                if matches!(self.shot, Some(showcase::Shot::Operation))
                    && state.frames_rendered == 90
                    && let Err(err) = millrace::deploy(state, &self.paths, false)
                {
                    self.init_error = Some(err);
                    event_loop.exit();
                    return;
                }
                let changed = state.watcher.poll();
                if changed.any() {
                    apply_reloads(state, &self.paths, changed);
                }

                state.hit_marker_timer = (state.hit_marker_timer - dt).max(0.0);
                state.kill_marker_timer = (state.kill_marker_timer - dt).max(0.0);

                let mut steam_callbacks_ran = false;
                state.accumulator += dt;
                while state.accumulator >= FIXED_DT {
                    let is_net_client = state
                        .net_runtime
                        .as_ref()
                        .is_some_and(GameNetRuntime::is_client);
                    let is_net_host = state
                        .net_runtime
                        .as_ref()
                        .is_some_and(|r| r.host_core().is_some());
                    {
                        let snap_sim = state
                            .net_runtime
                            .as_ref()
                            .and_then(|rt| rt.host_core().map(|h| &h.sim))
                            .unwrap_or(&state.sim);
                        state.prev_snap = snap_sim.snapshot();
                        state.prev_frames = snap_sim.frames();
                        state.prev_frame_combats = snap_sim.frame_combat_snapshots();
                        state.prev_belt = snap_sim.belt_tool_pose();
                    }
                    let in_active_play = state.screen == AppScreen::Playing;
                    let mut input = if matches!(self.shot, Some(showcase::Shot::Operation))
                        && let Some(mission) = &state.mission
                        && in_active_play
                    {
                        millrace::route(mission, &state.sim)
                    } else if matches!(self.shot, Some(showcase::Shot::Partner)) {
                        showcase::partner_input(&mut state.sim, state.frames_rendered)
                    } else if let Some(shot) = self.shot {
                        shot.input(state.frames_rendered)
                    } else if state.check_stride {
                        PilotInput {
                            move_forward: 1.0,
                            fire: self
                                .smoke_test_frames
                                .is_some_and(|n| n <= state.frames_rendered + 2),
                            ..Default::default()
                        }
                    } else if in_active_play {
                        build_pilot_input(state)
                    } else {
                        PilotInput::default()
                    };
                    if is_net_client && in_active_play {
                        let s = state.sim.snapshot();
                        let sens = state.sim.tuning().mouse_sensitivity;
                        let yaw = s.yaw - input.look_delta_x * sens;
                        let pitch = (s.pitch - input.look_delta_y * sens).clamp(-1.54, 1.54);
                        state.sim.sync_pilot_pose_keep_state(s.position, yaw, pitch);
                    }
                    let net_input = build_net_input(state, &input);
                    if let Some(rt) = &mut state.net_runtime {
                        if matches!(
                            rt,
                            GameNetRuntime::SteamHost(_) | GameNetRuntime::SteamClient(_)
                        ) {
                            steam_callbacks_ran = true;
                        }
                        rt.step(net_input, FIXED_DT);
                        state.net_order_zone_queued = None;
                    }
                    let story_failed = state.story_campaign.as_ref().is_some_and(|c| {
                        matches!(
                            c.status,
                            orbital_rebellion_engine::StoryMissionStatus::MissionFailed { .. }
                        )
                    });
                    if in_active_play && !is_net_client && !is_net_host && !story_failed {
                        let intact = state.sim.broken_cover().len();
                        let (held, pressed) = if let Some(shot) = self.shot {
                            shot.melee(state.frames_rendered)
                        } else {
                            (state.melee_mouse || state.keys.contains(&KeyCode::KeyF), state.melee_queue)
                        };
                        state.sim.set_melee_input(held, pressed);
                        if let Some(mission) = &state.mission {
                            mission.filter_input(&state.sim, &mut input);
                        }
                        state.sim.step(input, FIXED_DT);
                        if let Some(mission) = &mut state.mission {
                            mission.step(&mut state.sim);
                            if mission.finished() {
                                state.screen = AppScreen::Operation;
                                state.tactical_map_open = false;
                                state.toast = None;
                                state.fire_held = false;
                                state.keys.clear();
                                set_cursor_capture(&state.window, &mut state.cursor_captured, false);
                            }
                        }
                        state.contact.tick(&mut state.sim, &mut state.knox_audio, &mut state.hit_marker_timer);
                        if let Some(part) = state
                            .sim
                            .broken_cover()
                            .iter()
                            .skip(intact)
                            .find(|p| fracture::is_root(&p.name))
                        {
                            state.knox_audio.play_collapse(
                                part.name.starts_with("BridgeDeck"),
                                part.name.starts_with("Foundry"),
                                part.impact.distance(state.last_rendered_cam.eye),
                            );
                        }
                    }
                    for ev in state.sim.drain_events() {
                        match ev {
                            CombatEvent::WeaponFired {
                                origin, muzzle, end, contact, ..
                            } => {
                                let frame = state.sim.active_frame();
                                state.knox_audio.play_shot(frame.is_some());
                                if let Some(hit) = contact {
                                    state.dynamic_meshes.impacts.record(
                                        hit, origin, muzzle, end, frame.is_some(),
                                    );
                                }
                                if let Some(frame) = frame {
                                    state.motion.fire(frame.id);
                                    state.dynamic_meshes.frame_shot(frame.id, muzzle, end);
                                }
                            }
                            CombatEvent::DummyDamaged { .. } => {
                                state.hit_marker_timer = 0.14;
                            }
                            CombatEvent::DummyDestroyed { .. } => {
                                state.kill_marker_timer = 0.35;
                                state.toast =
                                    Some(("TARGET DESTROYED".to_string(), Instant::now()));
                            }
                            CombatEvent::WeaponPickedUp { equipped, .. } => {
                                let name = state.sim.weapon_spec(equipped).display_name.clone();
                                state.toast = Some((format!("PICKED UP {name}"), Instant::now()));
                            }
                            _ => {}
                        }
                    }
                    for ev in state.sim.drain_frame_events() {
                        match ev {
                            FrameEvent::CoreSlotted { kind, .. } => {
                                state.toast = Some((
                                    format!("LANTERN CORE SLOTTED — {} ONLINE", kind.display_name()),
                                    Instant::now(),
                                ));
                            }
                            FrameEvent::CoreExtracted { .. } => {
                                state.toast = Some((
                                    "LANTERN CORE EXTRACTED".to_string(),
                                    Instant::now(),
                                ));
                            }
                            FrameEvent::BootRefusedNoCore { kind, .. } => {
                                state.toast = Some((
                                    format!("{} INERT — LANTERN CORE REQUIRED", kind.display_name()),
                                    Instant::now(),
                                ));
                            }
                            FrameEvent::PilotEmbarked { kind, .. } => {
                                state.toast = Some((
                                    format!("EMBARKED {}", kind.display_name()),
                                    Instant::now(),
                                ));
                            }
                            FrameEvent::PilotEjected { .. } => {
                                state.toast =
                                    Some(("EJECT LAUNCH — CORE STANDBY".to_string(), Instant::now()));
                            }
                            FrameEvent::CameraToggled { mode } => {
                                let label = match mode {
                                    CameraMode::ThirdPersonChase => "CAMERA: 3P CHASE",
                                    CameraMode::FirstPersonCockpit => "CAMERA: 1P COCKPIT",
                                };
                                state.toast = Some((label.to_string(), Instant::now()));
                            }
                            FrameEvent::HullDamaged { critical: true, frame_id, .. }
                                if state.sim.active_frame().is_some_and(|f| f.id == frame_id) => {
                                state.toast = Some((
                                    "CRITICAL HULL — [X] EJECT".to_string(),
                                    Instant::now(),
                                ));
                            }
                            FrameEvent::OverdriveActivated { .. } => {
                                let spd_pct = ((orbital_rebellion_engine::ReactorOverdriveState::SPEED_MULT - 1.0) * 100.0).round();
                                let rof_pct = ((orbital_rebellion_engine::ReactorOverdriveState::FIRE_RATE_MULT - 1.0) * 100.0).round();
                                state.toast = Some((
                                    format!("REACTOR OVERDRIVE ENGAGED — +{spd_pct:.0}% SPEED / +{rof_pct:.0}% ROF"),
                                    Instant::now(),
                                ));
                            }
                            FrameEvent::OverdriveCooled { .. } => {
                                state.toast = Some((
                                    "OVERDRIVE VENTED — READY [Z]".to_string(),
                                    Instant::now(),
                                ));
                            }
                            _ => {}
                        }
                    }
                    for ev in state.sim.drain_frame_combat_events() {
                        // Damage to a squad member must never tell the Pilot to eject.
                        if let FrameCombatEvent::OpticsCommsDegraded { frame_id }
                            | FrameCombatEvent::OffhandShieldLost { frame_id }
                            | FrameCombatEvent::PrimaryWeaponDropped { frame_id, .. }
                            | FrameCombatEvent::PrimaryWeaponOffline { frame_id }
                            | FrameCombatEvent::CoreCritical { frame_id } = &ev
                            && state.sim.active_frame().is_none_or(|f| f.id != *frame_id)
                        {
                            continue;
                        }
                        let msg = match ev {
                            FrameCombatEvent::OpticsCommsDegraded { .. } => {
                                Some("HEAD DESTROYED — OPTICS / COMMS DEGRADED".to_string())
                            }
                            FrameCombatEvent::OffhandShieldLost { .. } => {
                                Some("LEFT ARM SEVERED — SHIELD LOST".to_string())
                            }
                            FrameCombatEvent::PrimaryWeaponDropped { weapon, .. } => {
                                let name = state.sim.frame_tuning().weapon_spec(weapon).display_name;
                                Some(format!("RIGHT ARM SEVERED — DROPPED {name}"))
                            }
                            FrameCombatEvent::PrimaryWeaponOffline { .. } => {
                                Some("PRIMARY WEAPON OFFLINE — FIELD GRAFT RIGHT ARM".to_string())
                            }
                            FrameCombatEvent::CoreCritical { .. } => {
                                Some("CORE CRITICAL — PRESS [X] TO EJECT".to_string())
                            }
                            FrameCombatEvent::FrameDowned { .. } => {
                                Some("CHASSIS DOWNED — LIMBS SALVAGEABLE".to_string())
                            }
                            FrameCombatEvent::FrameWeaponPickedUp { picked_up, .. } => {
                                let name =
                                    state.sim.frame_tuning().weapon_spec(picked_up).display_name;
                                Some(format!("PICKED UP {name}"))
                            }
                            FrameCombatEvent::ArmJettisonBlocked { .. } => {
                                Some("JETTISON BLOCKED — ARM INTACT".to_string())
                            }
                            FrameCombatEvent::FieldGraftBlockedIntactArm { .. } => {
                                Some("FIELD GRAFT BLOCKED — SOCKET UNDAMAGED".to_string())
                            }
                            FrameCombatEvent::FieldGraftCompleted { origin_kind, .. } => {
                                Some(format!("FIELD GRAFT COMPLETE — {} ARM", origin_kind.display_name()))
                            }
                            _ => None,
                        };
                        if let Some(m) = msg {
                            state.toast = Some((m, Instant::now()));
                        }
                    }
                    for ev in state.sim.drain_knox_events() {
                        match ev {
                            KnoxEvent::PostureChanged { posture } => {
                                state.toast = Some((
                                    format!("KNOX ORDER: {}", posture.label()),
                                    Instant::now(),
                                ));
                            }
                            KnoxEvent::CoreAutoRecalled { .. } => {
                                state.toast = Some((
                                    "CHASSIS LOST — LANTERN CORE AUTO-RECALLED".to_string(),
                                    Instant::now(),
                                ));
                            }
                        }
                    }
                    for bark in state.sim.drain_knox_barks() {
                        state.knox_audio.play_bark(&bark);
                        state.active_bark = Some((bark, caption_time.unwrap_or_else(Instant::now)));
                    }
                    for sk_ev in state.sim.drain_skirmish_events() {
                        let msg = match sk_ev {
                            SkirmishEvent::ZoneCaptured { zone, owner } => Some(format!(
                                "SECTOR [{}] -> {}",
                                zone.label(),
                                owner.map_or("NEUTRAL", Faction::label)
                            )),
                            SkirmishEvent::PilotDowned { respawn_delay_sec } => {
                                Some(format!("PILOT DOWN — RESPAWN IN {respawn_delay_sec:.0}s"))
                            }
                            SkirmishEvent::MatchEnded { winner } => {
                                Some(format!("MATCH COMPLETE — {} VICTORY", winner.label()))
                            }
                            _ => None,
                        };
                        if let Some(m) = msg {
                            state.toast = Some((m, Instant::now()));
                        }
                    }
                    if let Some(sk) = state.sim.skirmish_snapshot() {
                        state.knox_audio.set_music_intensity(sk.combat_intensity, 0.0);
                    }
                    state.pending_look = (0.0, 0.0);
                    state.melee_queue = false;
                    state.jump_queued = false;
                    state.dash.clear();
                    state.grapple_queued = false;
                    state.reload_queued = false;
                    state.interact_queued = false;
                    state.eject_queued = false;
                    state.toggle_camera_queued = false;
                    state.extract_core_queued = false;
                    state.jettison_queued = false;
                    for s_ev in state.sim.drain_story_events() {
                        if let StoryEvent::MissionFailed { reason, .. } = s_ev
                            && let Some(ref mut camp) = state.story_campaign
                        {
                            camp.mark_mission_failed(reason.clone());
                            set_cursor_capture(&state.window, &mut state.cursor_captured, false);
                            state.toast = Some((reason, Instant::now()));
                        }
                    }
                    for f_ev in state.sim.drain_finale_events() {
                        match f_ev {
                            FinaleEvent::KnoxSubtitle { text } => {
                                let bark = KnoxBarkEvent {
                                    trigger: orbital_rebellion_engine::KnoxBarkTrigger::HeavyDamage,
                                    callsign: "KNOX".to_string(),
                                    subtitle: text.clone(),
                                    pitch_hz: 195.0,
                                    duration_sec: 3.4,
                                };
                                state.knox_audio.play_bark(&bark);
                                state.finale_subtitle = Some(text);
                            }
                            FinaleEvent::FinaleCompleted => {
                                state.finale_subtitle = None;
                                if let Some(ref mut camp) = state.story_campaign {
                                    let _ = camp.advance_stage();
                                    let _ = camp.save_ron(&self.paths.story_save_file);
                                }
                            }
                            _ => {}
                        }
                    }
                    if let Some(fin) = state.sim.finale_snapshot() {
                        let climax = match fin.phase {
                            orbital_rebellion_engine::FinalePhase::BastionHoldout { .. } => {
                                0.35 + 0.65 * fin.holdout_progress
                            }
                            orbital_rebellion_engine::FinalePhase::EndCredits { .. } => 0.25,
                            _ => 1.0,
                        };
                        state.knox_audio.set_music_intensity(1.0, climax);
                    }
                    state.knox_posture_queued = None;
                    state.cycle_knox_posture_queued = false;
                    state.overdrive_queued = false;
                    state.accumulator -= FIXED_DT;
                }

                let pending_join = if steam_callbacks_ran {
                    state.steam_session.take_pending_join()
                } else {
                    state.steam_session.run_callbacks()
                };
                if let Some(join_connect) = pending_join {
                    match parse_connect_target(&join_connect) {
                        Ok(mode) => match launch_multiplayer_session(state, &self.paths, &mode) {
                            Ok(msg) => {
                                state.keys.clear();
                                state.fire_held = false;
                                state.rmb_held = false;
                                set_cursor_capture(
                                    &state.window,
                                    &mut state.cursor_captured,
                                    false,
                                );
                                state.toast = Some((msg, Instant::now()));
                                state.accumulator = 0.0;
                            }
                            Err(err) => {
                                state.toast =
                                    Some((format!("INVITE JOIN FAILED: {err}"), Instant::now()));
                            }
                        },
                        Err(err) => {
                            state.toast =
                                Some((format!("INVALID INVITE CODE: {err}"), Instant::now()));
                        }
                    }
                }

                // Hydrate local lobby selection once on initial connect/rejoin after LobbyHello
                // settles so restored host preferences stick without clobbering optimistic local clicks.
                if let Some(c_core) = state.net_runtime.as_ref().and_then(GameNetRuntime::client_core)
                    && let ClientConnectionState::Connected { player_id, .. } = c_core.state
                    && state.last_synced_lobby_pid != Some(player_id)
                    && let Some(me) = c_core
                        .lobby_roster
                        .iter()
                        .find(|r| r.player_id == player_id && r.hello_received)
                {
                    state.local_mp_faction = me.faction;
                    state.local_mp_frame = me.selected_frame;
                    state.local_mp_ready = me.ready;
                    state.last_synced_lobby_pid = Some(player_id);
                }
                // Match-end transition for Host and connected clients.
                if matches!(state.screen, AppScreen::Playing | AppScreen::Paused) {
                    let net_ended = state.net_runtime.as_ref().is_some_and(|rt| {
                        rt.host_core()
                            .is_some_and(|h| h.match_phase() == MatchPhase::MatchEnded)
                            || rt
                                .client_core()
                                .is_some_and(|c| c.match_phase == MatchPhase::MatchEnded)
                    });
                    if net_ended {
                        state.screen = AppScreen::MatchEnded;
                        state.tactical_map_open = false;
                        set_cursor_capture(&state.window, &mut state.cursor_captured, false);
                    }
                }
                // Rematch transition back to StagingLobby when Host calls return_to_lobby().
                if matches!(
                    state.screen,
                    AppScreen::MatchEnded | AppScreen::Playing | AppScreen::Paused
                ) && let Some(c_core) =
                    state.net_runtime.as_ref().and_then(GameNetRuntime::client_core)
                    && c_core.is_connected()
                    && c_core.match_phase == MatchPhase::StagingLobby
                {
                    state.local_mp_ready = false;
                    state.tactical_map_open = false;
                    state.keys.clear();
                    state.fire_held = false;
                    state.rmb_held = false;
                    state.prev_frames.clear();
                    state.prev_frame_combats.clear();
                    state.motion = motion::Motion::default();
                    state.dynamic_meshes.water = Default::default();
                    state.cam_blend = None;
                    state.hit_marker_timer = 0.0;
                    state.kill_marker_timer = 0.0;
                    set_cursor_capture(&state.window, &mut state.cursor_captured, false);
                    let (scene_path, _) = self.paths.sector_paths(ActiveSector::ConcordValley);
                    if let Ok(scene) = SectorScene::load_glb(scene_path) {
                        state.sim.reset_for_rematch(&scene, SkirmishConfig::default());
                    }
                    state.screen = AppScreen::StagingLobby;
                    state.toast = Some(("RETURNED TO STAGING LOBBY".to_string(), Instant::now()));
                }
                // Mid-match rejoin or host deployment: remote client enters Playing automatically
                // once LobbyHello has been processed and the host has deployed this player.
                if state.screen == AppScreen::StagingLobby
                    && let Some(c_core) = state.net_runtime.as_ref().and_then(GameNetRuntime::client_core)
                    && let ClientConnectionState::Connected { player_id, .. } = c_core.state
                    && c_core
                        .lobby_roster
                        .iter()
                        .any(|r| r.player_id == player_id && r.hello_received)
                    && c_core.latest_snapshot.as_ref().is_some_and(|snap| {
                        snap.phase == MatchPhase::ActiveMatch
                            && snap
                                .players
                                .iter()
                                .any(|p| p.player_id == player_id && p.deployed)
                    })
                {
                    state.screen = AppScreen::Playing;
                    state.toast = Some(("DEPLOYED TO CONCORD VALLEY".to_string(), Instant::now()));
                }

                let profile = self.benchmark.is_some() && state.frames_rendered >= FrameTiming::WARMUP;
                let sim_end = profile.then(Instant::now);
                let time_sec = replay_seconds.unwrap_or_else(|| state.start_time.elapsed().as_secs_f32());
                if state.screen == AppScreen::MultiplayerModal
                    && state.steam_session.is_online()
                    && (time_sec - state.mp_modal.last_friends_refresh_sec) >= 5.0
                {
                    refresh_mp_modal_steam_state(state);
                }

                // Sync remote-authoritative Frame Chassis (including dynamically spawned starting
                // and rejoined Chassis) into local sim so both frames and combat visuals render.
                if let Some(c_core) = state.net_runtime.as_ref().and_then(GameNetRuntime::client_core)
                    && let Some(net_snap) = &c_core.latest_snapshot
                {
                    for nf in &net_snap.frames {
                        state.sim.sync_remote_frame_snapshot(nf);
                    }
                }

                let active_sim = state
                    .net_runtime
                    .as_ref()
                    .and_then(|rt| rt.host_core().map(|h| &h.sim))
                    .unwrap_or(&state.sim);
                let mut curr = active_sim.snapshot();
                if let Some(c_core) = state.net_runtime.as_ref().and_then(GameNetRuntime::client_core)
                    && c_core.is_connected()
                {
                    curr.position = c_core.predicted_pos;
                    curr.eye_position = c_core.predicted_pos + Vec3::Y * 1.6;
                    curr.velocity = c_core.predicted_vel;
                    state.prev_snap.eye_position = curr.eye_position;
                    state.prev_snap.yaw = curr.yaw;
                    state.prev_snap.pitch = curr.pitch;
                }
                let alpha = (state.accumulator / FIXED_DT).clamp(0.0, 1.0);
                let yaw = lerp_angle(state.prev_snap.yaw, curr.yaw, alpha);
                let base_pitch =
                    state.prev_snap.pitch + (curr.pitch - state.prev_snap.pitch) * alpha;
                let recoil_pitch = state.prev_snap.recoil_pitch_offset
                    + (curr.recoil_pitch_offset - state.prev_snap.recoil_pitch_offset) * alpha;
                let pitch = (base_pitch + recoil_pitch).clamp(-1.54, 1.54);
                let roll = state.prev_snap.roll + (curr.roll - state.prev_snap.roll) * alpha;

                let mut frames = active_sim.frames();
                for frame in &mut frames {
                    interpolate_frame(frame, &state.prev_frames, alpha);
                }
                let active_frame = curr
                    .active_frame_id
                    .and_then(|id| frames.iter().find(|f| f.id == id).copied());
                let target_camera = if let Some(frame) = active_frame {
                    let eye = active_sim
                        .compute_frame_camera_at(frame.position, yaw, pitch, curr.camera_mode)
                        .map(|c| c.position)
                        .unwrap_or(frame.position + Vec3::Y * 5.45);
                    CameraView {
                        eye,
                        yaw,
                        pitch,
                        roll: 0.0,
                    }
                } else {
                    let eye = state.prev_snap.eye_position.lerp(curr.eye_position, alpha);
                    CameraView {
                        eye,
                        yaw,
                        pitch,
                        roll,
                    }
                };

                let in_menu_backdrop = matches!(
                    state.screen,
                    AppScreen::TitleMenu | AppScreen::Deployment | AppScreen::StagingLobby | AppScreen::Operation
                ) || (state.screen == AppScreen::MultiplayerModal
                    && !state.mp_return_to_pause
                    && !state.mp_return_to_lobby);
                let in_lobby_backdrop = state.screen == AppScreen::StagingLobby
                    || (state.screen == AppScreen::MultiplayerModal && state.mp_return_to_lobby);
                let (camera, blend_t) = if state.screen == AppScreen::Operation {
                    state.cam_blend = None;
                    let view = if state.mission.as_ref().is_some_and(millrace::Mission::finished) {
                        concord_valley_lobby_camera(time_sec)
                    } else {
                        millrace::backdrop(time_sec)
                    };
                    (view, 1.)
                } else if state.screen == AppScreen::Deployment {
                    state.cam_blend = None;
                    if let Some(showcase::Shot::Deck) = self.shot {
                        showcase::turntable(&mut state.deployment, state.frames_rendered);
                    }
                    (state.deployment.camera(time_sec), 1.0)
                } else if in_lobby_backdrop
                    && state.current_sector == ActiveSector::ConcordValley
                {
                    state.cam_blend = None;
                    (concord_valley_lobby_camera(time_sec), 1.0)
                } else if in_menu_backdrop && state.current_sector == ActiveSector::BarnHangar {
                    state.cam_blend = None;
                    (barn_hangar_orbit_camera(time_sec), 1.0)
                } else if state.hangar_ui_open && state.current_sector == ActiveSector::BarnHangar {
                    state.cam_blend = None;
                    (menu_ui::barn_hangar_refit_camera(), 1.0)
                } else {
                    let cam_key = (curr.active_frame_id, curr.camera_mode);
                    if cam_key != state.last_cam_key {
                        state.last_cam_key = cam_key;
                        state.cam_blend = Some((state.last_rendered_cam, 0.0));
                    }
                    if let Some((from, mut elapsed)) = state.cam_blend {
                        elapsed += dt;
                        let t = (elapsed / CAMERA_BLEND_SEC).clamp(0.0, 1.0);
                        let s = t * t * (3.0 - 2.0 * t);
                        if t >= 1.0 {
                            state.cam_blend = None;
                            (target_camera, 1.0)
                        } else {
                            state.cam_blend = Some((from, elapsed));
                            (
                                CameraView {
                                    eye: from.eye.lerp(target_camera.eye, s),
                                    yaw: lerp_angle(from.yaw, target_camera.yaw, s),
                                    pitch: from.pitch + (target_camera.pitch - from.pitch) * s,
                                    roll: from.roll + (target_camera.roll - from.roll) * s,
                                },
                                t,
                            )
                        }
                    } else {
                        (target_camera, 1.0)
                    }
                };
                let camera = if let Some(shot) = self.shot {
                    let u = shot.camera_progress(state.frames_rendered, self.smoke_test_frames.unwrap_or(1));
                    shot.camera(u, active_sim, active_frame, camera)
                } else {
                    camera
                };
                let camera = fracture::shake(camera, active_sim.broken_cover());
                let camera = state.contact.shake(camera);
                let grapple_hint = if curr.active_frame_id.is_some() || curr.grapple_target.is_some()
                {
                    None
                } else {
                    active_sim.best_grapple_candidate().map(|a| a.position)
                };
                let nearby_pickup = if curr.active_frame_id.is_some() {
                    None
                } else {
                    active_sim.nearby_weapon_pickup()
                };
                let nearby_frame = active_sim.nearby_frame().filter(|f| {
                    state.mission.as_ref().is_none_or(|m| m.can_board(f.id))
                });
                let nearby_frame_weapon = active_sim.nearby_dropped_frame_weapon();
                let nearby_debris = active_sim.nearby_salvageable_debris();
                let raw_combats = active_sim.frame_combat_snapshots();
                if let Some(id) = curr.active_frame_id
                    && let Some(t) = fracture::charge_time(active_sim)
                {
                    state.motion.breach(id, t);
                }
                state.motion.melee(active_sim.melee_pose());
                for frame in &frames {
                    state.motion.melee(active_sim.bot_melee_pose(frame.id));
                }
                let mut strides = state.motion.step(&frames, dt);
                let combats: Vec<FrameCombatSnapshot> = raw_combats
                    .iter()
                    .map(|c| {
                        let mut interp = *c;
                        interpolate_combat(&mut interp, &state.prev_frame_combats, alpha);
                        frame_visuals::seat_arms(&mut interp);
                        if state.current_sector == ActiveSector::BarnHangar
                            || frames.iter().any(|f| {
                                f.id == c.frame_id
                                    && f.power == ChassisPowerState::Inert
                                    && !c.downed
                            })
                        {
                            let preview = match self.shot {
                                Some(showcase::Shot::Grip(kind)) => Some((kind, 0.)),
                                Some(showcase::Shot::Hangar(i) | showcase::Shot::Portrait(i)) => {
                                    Some((FrameModelKind::ROSTER_ALL[i], 0.))
                                }
                                _ if state.screen == AppScreen::Deployment => {
                                    Some((state.deployment.kind, state.deployment.turn()))
                                }
                                _ => None,
                            };
                            if let Some((kind, turn)) = preview {
                                interp = FrameCombatSnapshot::new_from_variant(
                                    interp.frame_id,
                                    active_sim.frame_variants().spec(kind),
                                    interp.position,
                                    interp.yaw + turn,
                                );
                            }
                            frame_visuals::rest_in_foundry(&mut interp, time_sec);
                        } else if frames.iter().any(|f| {
                            f.id == c.frame_id
                                && matches!(f.power, ChassisPowerState::Powered { .. })
                        }) {
                            frame_visuals::brace_weapon(&mut interp, time_sec);
                        }
                        chassis::align(&mut interp);
                        if curr.active_frame_id == Some(c.frame_id) {
                            state.dynamic_meshes.recoil(
                                &mut interp,
                                active_sim.active_tracers(),
                                state.accumulator,
                            );
                        }
                        if let Some(stride) = strides.get_mut(&c.frame_id) {
                            stride.stagger(active_sim.stagger(c.frame_id));
                            if let Some((id, lift)) = active_sim.belt_tool_pose()
                                && id == c.frame_id
                            {
                                let prev = state.prev_belt.filter(|b| b.0 == id).map_or(0., |b| b.1);
                                stride.lift = prev + (lift - prev) * alpha;
                            } else if let Some(lift) = active_sim.bot_belt_lift(c.frame_id, alpha) {
                                stride.lift = lift;
                            }
                            state.motion.ground(stride, &interp, active_sim, camera.eye, dt);
                            stride.brace(&mut interp);
                        }
                        interp
                    })
                    .collect();
                let camera = match (self.shot, combats.first()) {
                    (Some(showcase::Shot::Grip(_)), Some(c)) => {
                        showcase::grip_camera(c.right_arm_pose, state.frames_rendered)
                    }
                    _ => camera,
                };
                state.last_rendered_cam = camera;
                let view_proj = state.renderer.view_proj_matrix(camera);
                let active_combat = curr
                    .active_frame_id
                    .and_then(|id| combats.iter().find(|c| c.frame_id == id).copied());
                let show_cockpit = !state.hangar_ui_open
                    && state.screen != AppScreen::Operation
                    && curr.camera_mode == CameraMode::FirstPersonCockpit
                    && curr.active_frame_id.is_some()
                    && blend_t >= 0.55;
                let skip_frame_id = if show_cockpit {
                    curr.active_frame_id
                } else {
                    None
                };
                let cockpit_overlay = if show_cockpit {
                    active_frame.map(|f| CockpitOverlayState {
                        hull_damage_ratio: f.hull_damage_ratio,
                        critical_eject_warning: f.critical_eject_warning,
                        optics_comms_degraded: active_combat
                            .is_some_and(|c| c.optics_comms_degraded),
                        shield_raised: active_combat.is_some_and(|c| c.shield_raised),
                        graft_progress: active_combat
                            .and_then(|c| c.active_graft.map(|g| g.progress()))
                            .unwrap_or(0.0),
                    })
                } else {
                    None
                };

                let weapon_spec = active_sim.weapon_spec(curr.weapon.kind).clone();
                let dummies = active_sim.dummies();
                let pickups = active_sim.dropped_weapons();
                let tracers = active_sim.active_tracers();
                let debris = active_sim.severed_debris();
                let dropped_frame_weapons = active_sim.dropped_frame_weapons();
                let hazards = active_sim.socket_hazards();
                let vm = ViewmodelState {
                    camera,
                    // A lingering tracer must not follow the now-empty trigger hand.
                    frame: active_combat.as_ref().filter(|c| {
                        !strides.get(&c.frame_id).is_some_and(|s| {
                            s.belt.is_some_and(|draw| draw.supported_rifle.is_some())
                        })
                    }),
                    cockpit: show_cockpit,
                    weapon: curr.weapon,
                    spec: &weapon_spec,
                    velocity: curr.velocity,
                    tick: curr.tick,
                    subtick: state.accumulator,
                    grounded: curr.grounded,
                    traversal: curr.traversal,
                    mantle: active_sim.pilot_mantle(),
                    particles: state.graphics.particles,
                    dt,
                    time_sec,
                    core_in_hand: curr.has_lantern_core
                        && nearby_frame.is_some_and(|f| f.power == ChassisPowerState::Inert)
                        && nearby_pickup.is_none(),
                    hide_viewmodel: self.shot.is_some_and(|shot| !shot.pilot_view())
                        || curr.active_frame_id.is_some()
                        || in_menu_backdrop
                        || state.hangar_ui_open
                        || in_lobby_backdrop,
                };
                let mut skirmish_snap = active_sim.skirmish_snapshot();
                let net_snapshot = state
                    .net_runtime
                    .as_ref()
                    .and_then(GameNetRuntime::client_core)
                    .and_then(|core| core.latest_snapshot.as_ref());
                let infantry = skirmish_snap
                    .as_ref()
                    .filter(|_| net_snapshot.is_none())
                    .map_or(&[][..], |sk| &sk.infantry[..]);
                let storm_detail = state.graphics.particles == 2
                    && state.graphics.global_illumination
                    && state.graphics.enhanced_reflections;
                state.dynamic_meshes.storm_detail = storm_detail;
                let start_meshes = profile.then(Instant::now);
                let finale_snap = active_sim.finale_snapshot();
                let overloaded_frame_id = finale_snap
                    .filter(|f| f.core_overloaded)
                    .map(|f| f.prototype_frame_id);
                let prepare_start = (profile
                    && self.benchmark.as_ref().is_some_and(|t| t.trace.is_some()))
                    .then(Instant::now);
                state.equipment.prepare(
                    state.workers.as_ref(),
                    EquipmentInput {
                        frames: &frames,
                        combats: &combats,
                        strides: &strides,
                        variants: state.sim.frame_variants(),
                        skip_frame_id,
                        overloaded_frame_id,
                        time_sec,
                        eye: camera.eye,
                    },
                    || build_combat_visuals(
                        &mut state.dynamic_meshes, &vm, &dummies, &pickups, tracers, infantry,
                    ),
                );
                let traced_actors = prepare_start.map(|start| {
                    frame_trace::Actors::sample(
                        start.elapsed(),
                        camera.eye,
                        &combats,
                        infantry,
                        &state.dynamic_meshes,
                    )
                });
                if let Some(mission) = &state.mission {
                    combat_visuals::infantry::append_crew(&mut state.dynamic_meshes, mission.crew());
                }
                state.contact.draw(&mut state.dynamic_meshes, camera, state.graphics.particles);
                // The fitted feet are available even when the cockpit hides the Chassis.
                state.dynamic_meshes.water.sample(
                    &combats,
                    &strides,
                    (curr.tick, &debris),
                    state.current_sector,
                    time_sec,
                    dt,
                );
                let broken = active_sim.broken_cover();
                if state.graphics.particles != 0 {
                    combat_visuals::append_marks(&mut state.dynamic_meshes, broken);
                }
                state.renderer.set_broken_cover(
                    broken,
                    &mut state.dynamic_meshes,
                    camera.eye,
                    state.graphics.particles,
                    active_frame.map(|f| f.position),
                );
                fracture::append(&mut state.dynamic_meshes, broken, state.graphics.particles);
                let start_frames = profile.then(Instant::now);
                let insert_at = state.dynamic_meshes.outlined_indices.len();
                state.equipment.collect_draws(&mut state.frame_draws);
                frame_visuals::append_debris(
                    &state.equipment,
                    &mut state.frame_draws,
                    &mut state.dynamic_meshes.outlined_verts,
                    &mut state.dynamic_meshes.outlined_indices,
                    &debris,
                    &dropped_frame_weapons,
                    state.sim.frame_variants(),
                    time_sec,
                );
                for c in &combats {
                    if skip_frame_id == Some(c.frame_id) {
                        continue;
                    }
                    let speed = frames
                        .iter()
                        .find(|f| f.id == c.frame_id)
                        .map_or(0., |f| f.velocity.length());
                    let stride = strides.get(&c.frame_id).copied().unwrap_or_default();
                    let mut cloth = *c;
                    if stride.belt.is_some() {
                        // Both elbows are already solved. Cloth follows the same
                        // pauldron as the mesh, including the handoff at the hip.
                        cloth.primary_weapon = None;
                    }
                    state.motion.mantle(&mut state.dynamic_meshes, &cloth, time_sec, speed, dt);
                    tools_of_war::append(&mut state.dynamic_meshes, c, stride);
                }
                if let Some(ref fin) = finale_snap
                    && let Some(beam) = fin.active_skyward_beam
                {
                    append_skyward_rail_beam(&mut state.dynamic_meshes, beam, time_sec);
                }
                let storm_flagship_factor =
                    finale_snap.map_or(0.0, |f| f.storm_flagship_factor);
                if let Some(net_snap) = net_snapshot {
                    if let Some(ref mut sk) = skirmish_snap {
                        sk.militia_tickets = net_snap.militia_tickets;
                        sk.crown_tickets = net_snap.crown_tickets;
                        sk.outcome = net_snap.outcome;
                        for nz in &net_snap.zones {
                            if let Some(z) = sk.zones.iter_mut().find(|z| z.id == nz.id) {
                                z.control = nz.control;
                                z.owner = nz.owner;
                            }
                        }
                    }
                    let net_inf: Vec<orbital_rebellion_engine::InfantryBotSnapshot> = net_snap
                        .infantry
                        .iter()
                        .map(|i| orbital_rebellion_engine::InfantryBotSnapshot {
                            id: i.id,
                            rifle_sight: None,
                            faction: i.faction,
                            position: Vec3::from_array(i.position),
                            yaw: i.yaw,
                            health: if i.alive { 55.0 } else { 0.0 },
                            max_health: 55.0,
                            alive: i.alive,
                            objective: orbital_rebellion_engine::CapturePointId::B,
                            respawn_timer: 0.0,
                        })
                        .collect();
                    append_infantry_bots(&mut state.dynamic_meshes, &net_inf, &[]);
                }
                let (remote_pilots, net_hud_badge, net_disconnect_reason) = state
                    .net_runtime
                    .as_ref()
                    .map_or((Vec::new(), None, None), GameNetRuntime::hud_state);
                append_remote_pilots(&mut state.dynamic_meshes, &remote_pilots);
                if let Some(reason) = net_disconnect_reason.clone() {
                    leave_multiplayer_to_title(
                        state,
                        &self.paths,
                        Some(format!("DISCONNECTED — {reason}")),
                    );
                    return;
                }
                if state.graphics.particles != 0 {
                    frame_visuals::append_exhaust(
                        &mut state.dynamic_meshes,
                        &frames,
                        &combats,
                        skip_frame_id,
                        &hazards,
                        camera,
                        time_sec,
                    );
                    water_impacts::spray(
                        &mut state.dynamic_meshes,
                        camera.eye,
                        state.graphics.particles,
                    );
                    atmosphere::append_atmosphere(
                        &mut state.dynamic_meshes,
                        state.current_sector,
                        camera,
                        time_sec,
                        state.graphics.particles,
                        storm_detail.then_some(active_sim),
                    );
                }
                let start_upload = profile.then(|| {
                    let bytes = FrameTiming::outlined_size(&state.dynamic_meshes, &state.equipment);
                    (Instant::now(), bytes)
                });
                state.renderer.upload_dynamic_meshes(
                    &state.dynamic_meshes, &state.equipment.batches, insert_at, state.workers.as_ref(),
                );
                // Discard a failed present's CPU sample so both peaks use the same frame numbers.
                let cpu_sample = if let (Some(sim), Some(mesh), Some(gear), Some((upload, bytes))) =
                    (sim_end, start_meshes, start_frames, start_upload)
                {
                    let spans = [sim - now, mesh - sim, gear - mesh, upload - gear, upload.elapsed()];
                    Some((spans, bytes, state.equipment.worker_mask()))
                } else {
                    None
                };

                // Throttled 480x270 10 Hz overhead PiP recon preview strictly while map is open.
                if state.tactical_map_open
                    && skirmish_snap.is_some()
                    && state.last_pip_render.elapsed() >= Duration::from_millis(100)
                {
                    state.last_pip_render = Instant::now();
                    let pip_cam = CameraView {
                        eye: state.pip_focus + Vec3::new(0.0, 52.0, 38.0),
                        yaw: 0.0,
                        pitch: -0.92,
                        roll: 0.0,
                    };
                    state
                        .renderer
                        .render_pip_preview(pip_cam, time_sec, &state.frame_draws);
                }

                let toast_text = state.toast.as_ref().and_then(|(msg, at)| {
                    if at.elapsed() < Duration::from_secs(3) {
                        Some(msg.clone())
                    } else {
                        None
                    }
                });
                if toast_text.is_none() {
                    state.toast = None;
                }

                if let Some((ref bark, at)) = state.active_bark
                    && caption_time.unwrap_or_else(Instant::now).saturating_duration_since(at).as_secs_f32()
                        > bark.duration_sec.max(2.6)
                {
                    state.active_bark = None;
                }
                let knox_snap = state.sim.knox_snapshot();

                let mut pending_tactical_cmds = Vec::new();
                let mut close_map = false;
                let mut new_pip_focus = state.pip_focus;
                let mut hangar_res = hangar_ui::HangarUiResult::default();
                let mut story_res = story_ui::StoryUiResult::default();
                let mut title_action = TitleAction::None;
                let mut deployment_action = deployment::Action::None;
                let mut mp_modal_action = MultiplayerModalAction::None;
                let mut lobby_action = StagingLobbyAction::None;
                let mut pause_action = PauseAction::None;
                let mut match_ended_action = MatchEndedAction::None;
                let mut operation_action = millrace::Action::None;
                let online_hud_players: (Option<PlayerId>, Vec<PlayerNetState>) =
                    match state.net_runtime.as_ref() {
                        Some(rt) if rt.host_core().is_some() => {
                            let h = rt.host_core().unwrap();
                            (Some(PlayerId(1)), h.all_players())
                        }
                        Some(rt) if rt.client_core().is_some() => {
                            let c = rt.client_core().unwrap();
                            let local_pid = match c.state {
                                ClientConnectionState::Connected { player_id, .. } => {
                                    Some(player_id)
                                }
                                _ => None,
                            };
                            let players = c
                                .latest_snapshot
                                .as_ref()
                                .map(|s| s.players.clone())
                                .unwrap_or_default();
                            (local_pid, players)
                        }
                        _ => (None, Vec::new()),
                    };
                let pip_tex = state.renderer.pip_texture_id();
                let raw_input = state.egui_state.take_egui_input(&state.window);
                let previous_graphics = state.graphics;
                let egui_output = state.egui_ctx.run_ui(raw_input, |ui| {
                    if self.shot.is_some_and(|shot| !shot.with_ui()) {
                        return;
                    }
                    match state.screen {
                        AppScreen::Operation => {
                            let result = state.mission.as_ref().filter(|m| m.finished());
                            operation_action = millrace::draw(ui.ctx(), result);
                        }
                        AppScreen::Deployment => {
                            deployment_action = state.deployment.draw(ui.ctx(), state.sim.frame_variants());
                        }
                        AppScreen::TitleMenu => {
                            title_action = menu_ui::draw_title_menu(
                                ui.ctx(),
                                state.story_save_summary,
                            );
                        }
                        AppScreen::MultiplayerModal => {
                            mp_modal_action =
                                menu_ui::draw_multiplayer_modal(ui.ctx(), &mut state.mp_modal);
                        }
                        AppScreen::StagingLobby => {
                            let (is_host, can_invite_friends, connected_count, local_player_id, roster) =
                                match state.net_runtime.as_ref() {
                                    Some(GameNetRuntime::UdpHost(h)) => (
                                        true,
                                        false,
                                        h.core.connected_player_count(),
                                        Some(PlayerId(1)),
                                        h.core.lobby_roster(),
                                    ),
                                    Some(GameNetRuntime::SteamHost(h)) => (
                                        true,
                                        state.room_code.is_some(),
                                        h.core.connected_player_count(),
                                        Some(PlayerId(1)),
                                        h.core.lobby_roster(),
                                    ),
                                    Some(GameNetRuntime::UdpClient(c)) => {
                                        let pid = match c.core.state {
                                            ClientConnectionState::Connected {
                                                player_id, ..
                                            } => Some(player_id),
                                            _ => None,
                                        };
                                        (
                                            false,
                                            false,
                                            c.core.lobby_roster.len().max(1),
                                            pid,
                                            c.core.lobby_roster.clone(),
                                        )
                                    }
                                    Some(GameNetRuntime::SteamClient(c)) => {
                                        let pid = match c.core.state {
                                            ClientConnectionState::Connected {
                                                player_id, ..
                                            } => Some(player_id),
                                            _ => None,
                                        };
                                        (
                                            false,
                                            false,
                                            c.core.lobby_roster.len().max(1),
                                            pid,
                                            c.core.lobby_roster.clone(),
                                        )
                                    }
                                    None => (false, false, 1, None, Vec::<LobbyPlayerSummary>::new()),
                                };
                            let hangar_refit_kind = Some(clamp_multiplayer_frame(
                                state.hangar_profile.active_loadout.base_kind,
                            ))
                            .filter(|k| k.faction() == Faction::ContinentalMilitia);
                            let view = StagingLobbyState {
                                room_code: state.room_code.as_deref(),
                                is_host,
                                can_invite_friends,
                                connected_count,
                                local_player_id,
                                local_faction: state.local_mp_faction,
                                local_frame: state.local_mp_frame,
                                local_ready: state.local_mp_ready,
                                hangar_refit_kind,
                                roster: &roster,
                            };
                            lobby_action = menu_ui::draw_staging_lobby(ui.ctx(), &view);
                        }
                        AppScreen::Playing | AppScreen::Paused | AppScreen::MatchEnded => {
                    let params = HudParams {
                        sector: state.current_sector,
                        melee: active_sim.melee_pose(),
                        belt: active_sim.belt_tool_pose(),
                        solo: state.net_runtime.is_none(),
                        yard: state.sortie.is_some_and(|s| s.yard),
                        broken: broken.len(),
                        skirmish: skirmish_snap.as_ref(),
                        squad: active_sim.squad_report(),
                        squad_camera: matches!(self.shot, Some(showcase::Shot::Support)),
                        orders: state.mission.as_ref().zip(skirmish_snap.as_ref())
                            .map(|(m, sk)| m.orders(active_sim, sk)),
                        local_player: online_hud_players.1.iter().find(|p| Some(p.player_id) == online_hud_players.0),
                        frames: &frames,
                        story: state.game_mode == GameMode::SoloStory,
                        show_help: state.keys.contains(&KeyCode::F1),
                        snap: curr,
                        weapon_spec: &weapon_spec,
                        nearby_pickup: nearby_pickup.as_ref(),
                        active_frame: active_frame.as_ref(),
                        active_combat: active_combat.as_ref(),
                        nearby_frame: nearby_frame.as_ref(),
                        nearby_frame_weapon: nearby_frame_weapon.as_ref(),
                        nearby_debris: nearby_debris.as_ref(),
                        knox: &knox_snap,
                        active_bark: state.active_bark.as_ref().map(|(b, _)| b),
                        hit_marker: state.hit_marker_timer > 0.0,
                        kill_marker: state.kill_marker_timer > 0.0,
                        fps: state.fps_smooth,
                        cursor_captured: state.cursor_captured || matches!(self.shot,
                            Some(showcase::Shot::Operation | showcase::Shot::Partner | showcase::Shot::Vector { hud: true })),
                        view_proj,
                        grapple_hint,
                        time_sec,
                        frame_tuning: state.sim.frame_tuning(),
                    };
                    if !state.hangar_ui_open && !state.tactical_map_open {
                        draw_pilot_hud(ui, &params);
                    }
                    if let Some(ref sk) = skirmish_snap {
                        if let orbital_rebellion_engine::MatchOutcome::Victory { winner } = sk.outcome {
                            let is_win = winner == sk.pilot_faction;
                            let banner = if is_win {
                                format!("VICTORY — {} HOLDS CONCORD VALLEY", winner.label())
                            } else {
                                format!("DEFEAT — {} CAPTURED CONCORD VALLEY", winner.label())
                            };
                            let col = if is_win {
                                egui::Color32::from_rgb(130, 224, 150)
                            } else {
                                egui::Color32::from_rgb(248, 118, 118)
                            };
                            egui::Area::new(egui::Id::unique("skirmish_outcome"))
                                .anchor(egui::Align2::CENTER_TOP, [0.0, ui.ctx().content_rect().height() * 0.19])
                                .show(ui.ctx(), |ui| {
                                    egui::Frame::new()
                                        .fill(egui::Color32::from_rgba_unmultiplied(18, 16, 22, 228))
                                        .stroke(egui::Stroke::new(1.5, col))
                                        .corner_radius(4.0)
                                        .inner_margin(egui::Margin::symmetric(16, 8))
                                        .show(ui, |ui| {
                                            ui.colored_label(col, banner);
                                        });
                                });
                        }
                        if state.tactical_map_open {
                            let res = tactical_map::draw_tactical_map(
                                ui.ctx(),
                                sk,
                                curr.position,
                                &frames,
                                pip_tex,
                                state.pip_focus,
                                params.orders.as_ref(),
                            );
                            pending_tactical_cmds = res.commands;
                            new_pip_focus = res.pip_focus;
                            close_map = res.close_requested;
                        }
                    }
                    if state.game_mode == GameMode::SoloStory && !state.hangar_ui_open
                        && let Some(ref camp) = state.story_campaign
                    {
                        story_res = story_ui::draw_story_hud(ui.ctx(), camp);
                    }
                    if let Some(af) = active_frame
                        && af.kind == FrameModelKind::Prototype
                    {
                        story_ui::draw_overdrive_gauge(ui.ctx(), af.overdrive);
                    }
                    if state.hangar_ui_open {
                        let profile = match state.story_campaign.as_mut() {
                            Some(camp) => &mut camp.hangar_profile,
                            None => &mut state.hangar_profile,
                        };
                        hangar_res = hangar_ui::draw_barn_hangar_ui(
                            ui.ctx(),
                            profile,
                            state.sim.frame_variants(),
                            state.sim.frame_tuning(),
                        );
                    }
                    if let Some(ref fin) = finale_snap {
                        story_ui::draw_finale_overlay(
                            ui.ctx(),
                            fin,
                            state.finale_subtitle.as_deref(),
                        );
                    }
                    if let Some(ref badge) = net_hud_badge {
                        egui::Area::new(egui::Id::unique("net_status_badge"))
                            .anchor(egui::Align2::RIGHT_TOP, [-12.0, 12.0])
                            .show(ui.ctx(), |ui| {
                                egui::Frame::new()
                                    .fill(egui::Color32::from_rgba_unmultiplied(16, 26, 34, 210))
                                    .stroke(egui::Stroke::new(
                                        1.0,
                                        egui::Color32::from_rgb(96, 198, 232),
                                    ))
                                    .corner_radius(4.0)
                                    .inner_margin(egui::Margin::symmetric(10, 4))
                                    .show(ui, |ui| {
                                        ui.colored_label(
                                            egui::Color32::from_rgb(176, 232, 250),
                                            badge,
                                        );
                                    });
                            });
                    }
                    if !online_hud_players.1.is_empty() {
                        let (local_pid, ref players) = online_hud_players;
                        egui::Area::new(egui::Id::unique("net_player_roster"))
                            .anchor(egui::Align2::RIGHT_TOP, [-12.0, 44.0])
                            .show(ui.ctx(), |ui| {
                                egui::Frame::new()
                                    .fill(egui::Color32::from_rgba_unmultiplied(14, 18, 28, 200))
                                    .stroke(egui::Stroke::new(
                                        1.0,
                                        egui::Color32::from_rgb(96, 110, 128),
                                    ))
                                    .corner_radius(4.0)
                                    .inner_margin(egui::Margin::symmetric(10, 6))
                                    .show(ui, |ui| {
                                        for p in players {
                                            let (tag, col) = match p.faction {
                                                Faction::ContinentalMilitia => (
                                                    "[MIL]",
                                                    egui::Color32::from_rgb(132, 212, 244),
                                                ),
                                                Faction::OrbitalCrown => (
                                                    "[CRN]",
                                                    egui::Color32::from_rgb(248, 128, 114),
                                                ),
                                            };
                                            let is_you = local_pid == Some(p.player_id);
                                            let status = if p.downed {
                                                format!("DOWN {:.1}s", p.respawn_timer_sec)
                                            } else {
                                                format!("{:.0} HP", p.health)
                                            };
                                            ui.horizontal(|ui| {
                                                ui.colored_label(col, tag);
                                                let name = if is_you {
                                                    format!("{}*", p.display_name)
                                                } else {
                                                    p.display_name.clone()
                                                };
                                                ui.label(
                                                    egui::RichText::new(name)
                                                        .size(11.5)
                                                        .color(egui::Color32::from_rgb(238, 228, 204)),
                                                );
                                                ui.small(
                                                    egui::RichText::new(status).color(if p.downed {
                                                        egui::Color32::from_rgb(248, 128, 114)
                                                    } else {
                                                        egui::Color32::from_rgb(174, 174, 168)
                                                    }),
                                                );
                                            });
                                        }
                                    });
                            });
                        if let Some(local_p) = local_pid
                            .and_then(|id| players.iter().find(|p| p.player_id == id))
                            && (local_p.downed || local_p.frame_drop_cooldown_sec > 0.0)
                        {
                            egui::Area::new(egui::Id::unique("net_local_timers"))
                                .anchor(egui::Align2::CENTER_BOTTOM, [0.0, -92.0])
                                .show(ui.ctx(), |ui| {
                                    egui::Frame::new()
                                        .fill(egui::Color32::from_rgba_unmultiplied(24, 18, 22, 220))
                                        .stroke(egui::Stroke::new(
                                            1.2,
                                            egui::Color32::from_rgb(236, 194, 102),
                                        ))
                                        .corner_radius(4.0)
                                        .inner_margin(egui::Margin::symmetric(14, 6))
                                        .show(ui, |ui| {
                                            if local_p.downed {
                                                ui.colored_label(
                                                    egui::Color32::from_rgb(248, 128, 114),
                                                    format!(
                                                        "PILOT DOWN — RESPAWNING AT PAD IN {:.1}s",
                                                        local_p.respawn_timer_sec
                                                    ),
                                                );
                                            }
                                            if local_p.frame_drop_cooldown_sec > 0.0 {
                                                ui.colored_label(
                                                    egui::Color32::from_rgb(250, 222, 138),
                                                    format!(
                                                        "CHASSIS RESPAWN IN {:.1}s",
                                                        local_p.frame_drop_cooldown_sec
                                                    ),
                                                );
                                            }
                                        });
                                });
                        }
                    }
                    if state.screen == AppScreen::Paused {
                        let can_invite = state.room_code.is_some()
                            && matches!(state.net_runtime.as_ref(), Some(GameNetRuntime::SteamHost(_)));
                        pause_action = menu_ui::draw_pause_menu(
                            ui.ctx(),
                            state.room_code.as_deref(),
                            can_invite,
                        );
                    }
                    if state.screen == AppScreen::MatchEnded {
                        let winner = state
                            .net_runtime
                            .as_ref()
                            .and_then(|rt| {
                                rt.host_core()
                                    .and_then(|h| h.sim.skirmish_snapshot())
                                    .and_then(|s| match s.outcome {
                                        orbital_rebellion_engine::MatchOutcome::Victory { winner } => {
                                            Some(winner)
                                        }
                                        _ => None,
                                    })
                                    .or_else(|| rt.client_core().and_then(|c| c.synced_match_winner))
                                    .or_else(|| {
                                        rt.client_core()
                                            .and_then(|c| c.latest_snapshot.as_ref())
                                            .and_then(|s| match s.outcome {
                                                orbital_rebellion_engine::MatchOutcome::Victory {
                                                    winner,
                                                } => Some(winner),
                                                _ => None,
                                            })
                                    })
                            })
                            .or_else(|| {
                                skirmish_snap.as_ref().and_then(|s| match s.outcome {
                                    orbital_rebellion_engine::MatchOutcome::Victory { winner } => {
                                        Some(winner)
                                    }
                                    _ => None,
                                })
                            })
                            .unwrap_or(Faction::ContinentalMilitia);
                        let is_online = state.net_runtime.is_some();
                        let is_host = state
                            .net_runtime
                            .as_ref()
                            .is_some_and(GameNetRuntime::is_host);
                        match_ended_action = menu_ui::draw_match_ended(
                            ui.ctx(),
                            &MatchEndedState {
                                winner,
                                is_host,
                                is_online,
                            },
                        );
                    }
                        }
                    }
                    if let Some(msg) = toast_text.as_deref()
                        && (state.mission.is_none() || state.screen == AppScreen::Operation)
                    {
                        menu_ui::draw_toast(ui.ctx(), msg, show_cockpit);
                    }
                    if matches!(state.screen, AppScreen::TitleMenu | AppScreen::Paused) {
                        menu_ui::draw_graphics(ui.ctx(), &mut state.graphics);
                    }
                });
                if self.smoke_test_frames.is_none()
                    && previous_graphics != state.graphics
                    && let Err(error) = state.graphics.save(&self.paths.graphics_file)
                {
                    eprintln!("[graphics] {error}");
                    state.toast = Some((
                        "Graphics applied but could not be saved".into(),
                        Instant::now(),
                    ));
                }
                match deployment_action {
                    deployment::Action::None => {}
                    deployment::Action::Back => state.screen = AppScreen::TitleMenu,
                    deployment::Action::Deploy => {
                        let order = practice::Sortie::from_deck(&state.deployment);
                        if let Err(err) = practice::deploy(state, &self.paths, order, true) {
                            state.toast = Some((err, Instant::now()));
                        }
                    }
                }
                match operation_action {
                    millrace::Action::None => {}
                    millrace::Action::Title => leave_multiplayer_to_title(state, &self.paths, None),
                    millrace::Action::Deploy => {
                        if let Err(err) = millrace::deploy(state, &self.paths, true) {
                            state.toast = Some((err, Instant::now()));
                        }
                    }
                }
                match title_action {
                    TitleAction::None => {}
                    TitleAction::OpenMillrace => {
                        if let Err(err) = millrace::open(state, &self.paths) {
                            state.toast = Some((err, Instant::now()));
                        }
                    }
                    TitleAction::OpenDeployment => {
                        if let Err(err) = practice::open(state, &self.paths) {
                            state.toast = Some((err, Instant::now()));
                        }
                    }
                    TitleAction::ContinueStory => {
                        match StoryCampaignState::load_ron(&self.paths.story_save_file) {
                            Ok(mut camp) => {
                                let target_sector = camp.stage.sector();
                                let is_interlude = camp.stage.is_hangar_interlude();
                                let next_sec = target_sector.map_or(ActiveSector::BarnHangar, |s| {
                                    deployment_to_active_sector(s)
                                });
                                if let Err(err) = load_sector_into_state_with_profile(
                                    state,
                                    &self.paths,
                                    next_sec,
                                    Some(&camp.hangar_profile),
                                ) {
                                    state.toast =
                                        Some((format!("RESUME FAILED: {err}"), Instant::now()));
                                } else {
                                    camp.hangar_profile.clear_sector_harvest_log();
                                    state.story_save_summary = Some(StorySaveSummary {
                                        stage: camp.stage,
                                        bond_level: camp.knox_bond_level,
                                    });
                                    state.game_mode = GameMode::SoloStory;
                                    state.story_campaign = Some(camp);
                                    state.foundry_return_to_title = false;
                                    state.tactical_map_open = false;
                                    state.hangar_ui_open = is_interlude;
                                    state.screen = AppScreen::Playing;
                                }
                            }
                            Err(err) => {
                                state.toast =
                                    Some((format!("LOAD CAMPAIGN FAILED: {err}"), Instant::now()));
                            }
                        }
                    }
                    TitleAction::NewStoryCampaign => {
                        let mut camp = StoryCampaignState::new(state.sim.frame_variants());
                        if let Err(err) = load_sector_into_state_with_profile(
                            state,
                            &self.paths,
                            ActiveSector::Courtyard,
                            Some(&camp.hangar_profile),
                        ) {
                            state.toast = Some((format!("START FAILED: {err}"), Instant::now()));
                        } else {
                            camp.hangar_profile.clear_sector_harvest_log();
                            match camp.save_ron(&self.paths.story_save_file) {
                                Ok(()) => {
                                    state.story_save_summary = Some(StorySaveSummary {
                                        stage: camp.stage,
                                        bond_level: camp.knox_bond_level,
                                    });
                                }
                                Err(err) => {
                                    eprintln!("[story] failed to save new campaign: {err}");
                                    state.story_save_summary =
                                        load_story_save_summary(&self.paths.story_save_file);
                                    state.toast =
                                        Some((format!("SAVE FAILED: {err}"), Instant::now()));
                                }
                            }
                            state.game_mode = GameMode::SoloStory;
                            state.story_campaign = Some(camp);
                            state.foundry_return_to_title = false;
                            state.tactical_map_open = false;
                            state.hangar_ui_open = false;
                            state.screen = AppScreen::Playing;
                        }
                    }
                    TitleAction::OpenMultiplayerModal => {
                        let _ = state.steam_session.ensure_initialized();
                        state.mp_return_to_pause = false;
                        state.mp_return_to_lobby = false;
                        state.mp_modal.room_code_error = None;
                        state.mp_modal.local_port_error = None;
                        refresh_mp_modal_steam_state(state);
                        state.screen = AppScreen::MultiplayerModal;
                    }
                    TitleAction::OpenBarnHangarFoundry => {
                        if state.current_sector != ActiveSector::BarnHangar {
                            if let Err(err) = load_sector_into_state_with_profile(
                                state,
                                &self.paths,
                                ActiveSector::BarnHangar,
                                None,
                            ) {
                                state.toast =
                                    Some((format!("HANGAR LOAD FAILED: {err}"), Instant::now()));
                            } else {
                                state.hangar_profile.clear_sector_harvest_log();
                                state.story_campaign = None;
                                state.game_mode = GameMode::MultiplayerSkirmish;
                                state.tactical_map_open = false;
                                state.hangar_ui_open = true;
                                state.foundry_return_to_title = true;
                                state.screen = AppScreen::Playing;
                            }
                        } else {
                            apply_active_loadout(&mut state.sim, &state.hangar_profile);
                            state.sim.set_story_irreplaceable_frame(None);
                            state.story_campaign = None;
                            state.game_mode = GameMode::MultiplayerSkirmish;
                            state.tactical_map_open = false;
                            state.hangar_ui_open = true;
                            state.foundry_return_to_title = true;
                            state.screen = AppScreen::Playing;
                        }
                    }
                    TitleAction::PracticeSector(sec) => {
                        if let Err(err) = load_sector_into_state_with_profile(
                            state,
                            &self.paths,
                            deployment_to_active_sector(sec),
                            None,
                        ) {
                            state.toast = Some((format!("DEPLOY FAILED: {err}"), Instant::now()));
                        } else {
                            state.hangar_profile.clear_sector_harvest_log();
                            state.story_campaign = None;
                            state.game_mode = GameMode::MultiplayerSkirmish;
                            state.tactical_map_open = false;
                            state.hangar_ui_open = false;
                            state.foundry_return_to_title = false;
                            state.screen = AppScreen::Playing;
                        }
                    }
                    TitleAction::Quit => {
                        if let Some(rt) = &mut state.net_runtime {
                            rt.shutdown_host("host quit game");
                        }
                        state.steam_session.clear_rich_presence();
                        event_loop.exit();
                        return;
                    }
                }
                match mp_modal_action {
                    MultiplayerModalAction::None => {}
                    MultiplayerModalAction::HostSteamRoom => {
                        match launch_multiplayer_session(
                            state,
                            &self.paths,
                            &NetLaunchMode::SteamHost,
                        ) {
                            Ok(msg) => state.toast = Some((msg, Instant::now())),
                            Err(err) => state.toast = Some((err, Instant::now())),
                        }
                    }
                    MultiplayerModalAction::RetrySteam => {
                        let _ = state.steam_session.retry_init();
                        refresh_mp_modal_steam_state(state);
                    }
                    MultiplayerModalAction::RefreshFriends => {
                        refresh_mp_modal_steam_state(state);
                    }
                    MultiplayerModalAction::JoinRoomCode(code) => {
                        let mode = match code {
                            RoomCode::SteamP2P(id) => NetLaunchMode::SteamJoin(id),
                            RoomCode::Udp(addr) => NetLaunchMode::UdpJoin(addr),
                        };
                        match launch_multiplayer_session(state, &self.paths, &mode) {
                            Ok(msg) => state.toast = Some((msg, Instant::now())),
                            Err(err) => {
                                state.mp_modal.room_code_error = Some(err.clone());
                                state.toast = Some((err, Instant::now()));
                            }
                        }
                    }
                    MultiplayerModalAction::InviteFriend(steam_id) => {
                        let is_steam_host = matches!(
                            state.net_runtime.as_ref(),
                            Some(GameNetRuntime::SteamHost(_))
                        );
                        if is_steam_host
                            && let Some(code) = state.room_code.clone()
                            && matches!(RoomCode::parse(&code), Ok(RoomCode::SteamP2P(_)))
                        {
                            match state.steam_session.invite_friend(steam_id, &code) {
                                Ok(()) => {
                                    state.toast =
                                        Some(("STEAM INVITE SENT".to_string(), Instant::now()));
                                }
                                Err(err) => {
                                    state.toast = Some((err, Instant::now()));
                                }
                            }
                        } else {
                            state.toast = Some((
                                "HOST A STEAM ROOM FIRST TO INVITE".to_string(),
                                Instant::now(),
                            ));
                        }
                    }
                    MultiplayerModalAction::HostLocalUdp(port) => {
                        match launch_multiplayer_session(
                            state,
                            &self.paths,
                            &NetLaunchMode::UdpHost(port),
                        ) {
                            Ok(msg) => state.toast = Some((msg, Instant::now())),
                            Err(err) => {
                                state.mp_modal.local_port_error = Some(err.clone());
                                state.toast = Some((err, Instant::now()));
                            }
                        }
                    }
                    MultiplayerModalAction::JoinLocalUdp(port) => {
                        let addr = format!("127.0.0.1:{port}");
                        match launch_multiplayer_session(
                            state,
                            &self.paths,
                            &NetLaunchMode::UdpJoin(addr),
                        ) {
                            Ok(msg) => state.toast = Some((msg, Instant::now())),
                            Err(err) => {
                                state.mp_modal.local_port_error = Some(err.clone());
                                state.toast = Some((err, Instant::now()));
                            }
                        }
                    }
                    MultiplayerModalAction::CopyRoomCode(code) => {
                        state.egui_ctx.copy_text(code);
                        state.toast = Some(("ROOM CODE COPIED".to_string(), Instant::now()));
                    }
                    MultiplayerModalAction::Back => {
                        if state.mp_return_to_lobby {
                            state.mp_return_to_lobby = false;
                            state.screen = AppScreen::StagingLobby;
                        } else if state.mp_return_to_pause {
                            state.mp_return_to_pause = false;
                            state.screen = AppScreen::Paused;
                        } else {
                            state.screen = AppScreen::TitleMenu;
                        }
                    }
                }
                match lobby_action {
                    StagingLobbyAction::None => {}
                    StagingLobbyAction::SelectFaction(faction) => {
                        state.local_mp_faction = faction;
                        state.local_mp_frame =
                            normalize_frame_for_faction(faction, state.local_mp_frame);
                        if let Some(rt) = state.net_runtime.as_mut() {
                            if let Some(host) = rt.host_core_mut() {
                                host.update_player_lobby_selection(
                                    PlayerId(1),
                                    state.local_mp_faction,
                                    state.local_mp_frame,
                                    state.local_mp_ready,
                                );
                            } else if let Some(client) = rt.client_core_mut() {
                                client.send_lobby_selection(
                                    state.local_mp_faction,
                                    state.local_mp_frame,
                                    state.local_mp_ready,
                                );
                            }
                        }
                    }
                    StagingLobbyAction::SelectFrame(kind) => {
                        state.local_mp_frame =
                            normalize_frame_for_faction(state.local_mp_faction, kind);
                        if let Some(rt) = state.net_runtime.as_mut() {
                            if let Some(host) = rt.host_core_mut() {
                                host.update_player_lobby_selection(
                                    PlayerId(1),
                                    state.local_mp_faction,
                                    state.local_mp_frame,
                                    state.local_mp_ready,
                                );
                            } else if let Some(client) = rt.client_core_mut() {
                                client.send_lobby_selection(
                                    state.local_mp_faction,
                                    state.local_mp_frame,
                                    state.local_mp_ready,
                                );
                            }
                        }
                    }
                    StagingLobbyAction::ToggleReady => {
                        state.local_mp_ready = !state.local_mp_ready;
                        if let Some(rt) = state.net_runtime.as_mut() {
                            if let Some(host) = rt.host_core_mut() {
                                host.update_player_lobby_selection(
                                    PlayerId(1),
                                    state.local_mp_faction,
                                    state.local_mp_frame,
                                    state.local_mp_ready,
                                );
                            } else if let Some(client) = rt.client_core_mut() {
                                client.send_lobby_selection(
                                    state.local_mp_faction,
                                    state.local_mp_frame,
                                    state.local_mp_ready,
                                );
                            }
                        }
                    }
                    StagingLobbyAction::CopyRoomCode(code) => {
                        state.egui_ctx.copy_text(code);
                        state.toast = Some(("ROOM CODE COPIED".to_string(), Instant::now()));
                    }
                    StagingLobbyAction::InviteFriends => {
                        let _ = state.steam_session.ensure_initialized();
                        state.mp_return_to_lobby = true;
                        state.mp_return_to_pause = false;
                        state.mp_modal.room_code_error = None;
                        state.mp_modal.local_port_error = None;
                        refresh_mp_modal_steam_state(state);
                        state.screen = AppScreen::MultiplayerModal;
                    }
                    StagingLobbyAction::DeployMatch => {
                        if let Some(host) = state
                            .net_runtime
                            .as_mut()
                            .and_then(GameNetRuntime::host_core_mut)
                        {
                            host.deploy_match();
                            state.screen = AppScreen::Playing;
                            state.toast =
                                Some(("DEPLOYED TO CONCORD VALLEY".to_string(), Instant::now()));
                        }
                    }
                    StagingLobbyAction::LeaveLobby => {
                        leave_multiplayer_to_title(state, &self.paths, None);
                    }
                }
                match pause_action {
                    PauseAction::None => {}
                    PauseAction::Resume => {
                        state.screen = AppScreen::Playing;
                        if state.mission.is_some() {
                            set_cursor_capture(&state.window, &mut state.cursor_captured, true);
                        }
                    }
                    PauseAction::CopyRoomCode(code) => {
                        state.egui_ctx.copy_text(code);
                        state.toast = Some(("ROOM CODE COPIED".to_string(), Instant::now()));
                    }
                    PauseAction::InviteFriends => {
                        let _ = state.steam_session.ensure_initialized();
                        state.mp_return_to_pause = true;
                        state.mp_return_to_lobby = false;
                        state.mp_modal.room_code_error = None;
                        state.mp_modal.local_port_error = None;
                        refresh_mp_modal_steam_state(state);
                        state.screen = AppScreen::MultiplayerModal;
                    }
                    PauseAction::ReturnToTitle => {
                        leave_multiplayer_to_title(state, &self.paths, None);
                    }
                    PauseAction::Quit => {
                        if let Some(rt) = &mut state.net_runtime {
                            rt.shutdown_host("host quit game");
                        }
                        state.steam_session.clear_rich_presence();
                        event_loop.exit();
                        return;
                    }
                }
                match match_ended_action {
                    MatchEndedAction::None => {}
                    MatchEndedAction::ReturnToLobby => {
                        let mut returned_to_lobby = false;
                        if let Some(host) = state
                            .net_runtime
                            .as_mut()
                            .and_then(GameNetRuntime::host_core_mut)
                        {
                            host.return_to_lobby();
                            returned_to_lobby = true;
                        }
                        if returned_to_lobby {
                            state.local_mp_ready = false;
                            state.tactical_map_open = false;
                            state.keys.clear();
                            state.fire_held = false;
                            state.rmb_held = false;
                            state.prev_frames.clear();
                            state.prev_frame_combats.clear();
                            state.motion = motion::Motion::default();
                            state.dynamic_meshes.water = Default::default();
                            state.cam_blend = None;
                            state.hit_marker_timer = 0.0;
                            state.kill_marker_timer = 0.0;
                            set_cursor_capture(&state.window, &mut state.cursor_captured, false);
                            state.screen = AppScreen::StagingLobby;
                            state.toast =
                                Some(("RETURNED TO STAGING LOBBY".to_string(), Instant::now()));
                        }
                    }
                    MatchEndedAction::ReturnToTitle => {
                        leave_multiplayer_to_title(state, &self.paths, None);
                    }
                }
                if story_res.open_hangar {
                    state.hangar_ui_open = true;
                    set_cursor_capture(&state.window, &mut state.cursor_captured, false);
                }
                if story_res.advance_stage
                    && let Some(ref mut camp) = state.story_campaign
                {
                    let _ = camp.advance_stage();
                    let _ = camp.save_ron(&self.paths.story_save_file);
                    if camp.stage.is_hangar_interlude() {
                        state.hangar_ui_open = true;
                        set_cursor_capture(&state.window, &mut state.cursor_captured, false);
                    } else if let Some(sec) = camp.stage.sector()
                        && let Err(err) = deploy_sector_from_hangar(state, &self.paths, sec)
                    {
                        state.toast = Some((format!("DEPLOY FAILED: {err}"), Instant::now()));
                    }
                }
                if story_res.retry_checkpoint
                    && let Some(ref mut camp) = state.story_campaign
                {
                    camp.retry_from_checkpoint();
                    let _ = camp.save_ron(&self.paths.story_save_file);
                    let sec = camp.stage.sector().unwrap_or(DeploymentSector::Courtyard);
                    if let Err(err) = deploy_sector_from_hangar(state, &self.paths, sec) {
                        state.toast = Some((format!("RETRY FAILED: {err}"), Instant::now()));
                    }
                }
                if hangar_res.loadout_changed {
                    let profile = if let Some(ref camp) = state.story_campaign {
                        let _ = camp.save_ron(&self.paths.story_save_file);
                        &camp.hangar_profile
                    } else {
                        let _ = state.hangar_profile.save_ron(&self.paths.hangar_save_file);
                        &state.hangar_profile
                    };
                    apply_active_loadout(&mut state.sim, profile);
                }
                if hangar_res.close_requested {
                    state.hangar_ui_open = false;
                    if state.foundry_return_to_title {
                        state.foundry_return_to_title = false;
                        state.screen = AppScreen::TitleMenu;
                    }
                }
                if let Some(deploy) = hangar_res.deploy_sector {
                    if let Err(err) = deploy_sector_from_hangar(state, &self.paths, deploy) {
                        state.toast = Some((format!("DEPLOY FAILED: {err}"), Instant::now()));
                    } else {
                        if let Some(ref mut camp) = state.story_campaign {
                            camp.hangar_profile.selected_sector = deploy;
                            if camp.stage.is_hangar_interlude()
                                && camp.stage.next().sector() == Some(deploy)
                            {
                                let _ = camp.advance_stage();
                            }
                            if let Err(err) = camp.save_ron(&self.paths.story_save_file) {
                                eprintln!("[story] failed to save campaign: {err}");
                            }
                        } else {
                            state.hangar_profile.selected_sector = deploy;
                            if let Err(err) =
                                state.hangar_profile.save_ron(&self.paths.hangar_save_file)
                            {
                                eprintln!("[hangar] failed to save hangar profile: {err}");
                            }
                        }
                        state.hangar_ui_open = false;
                        state.foundry_return_to_title = false;
                        state.screen = AppScreen::Playing;
                        state.toast = Some((
                            format!("DEPLOYED TO {}", deploy.display_name()),
                            Instant::now(),
                        ));
                    }
                }
                state.pip_focus = new_pip_focus;
                if close_map {
                    state.tactical_map_open = false;
                }
                for cmd in pending_tactical_cmds {
                    if let TacticalCommand::OrderSquadObjective(zone) = cmd {
                        state.net_order_zone_queued = Some(zone);
                    }
                    if let Some(host_core) = state
                        .net_runtime
                        .as_mut()
                        .and_then(GameNetRuntime::host_core_mut)
                    {
                        host_core.sim.issue_tactical_command(cmd);
                    } else {
                        state.sim.issue_tactical_command(cmd);
                    }
                }
                state
                    .egui_state
                    .handle_platform_output(&state.window, egui_output.platform_output.clone());

                let ppp = state.window.scale_factor() as f32;
                match state.renderer.render_frame(RenderFrameParams {
                    movie: self.movie.as_mut(),
                    capture: self.benchmark.is_none()
                        && self.smoke_test_frames == Some(state.frames_rendered + 1),
                    graphics: state.graphics,
                    indoors: state.current_sector == ActiveSector::BarnHangar,
                    camera,
                    time_sec,
                    frame_draws: &state.frame_draws,
                    lights: state.dynamic_meshes.lights,
                    weather_lights: state.dynamic_meshes.weather_lights,
                    impacts: state.dynamic_meshes.water.uniforms(),
                    cockpit_overlay,
                    storm_flagship_factor,
                    egui_output,
                    egui_ctx: &state.egui_ctx,
                    pixels_per_point: ppp,
                }) {
                    FrameStatus::Rendered => {
                        state.frames_rendered += 1;
                        if let Some(timing) = &mut self.benchmark {
                            timing.presented(state.frames_rendered, Instant::now());
                            if let Some((spans, bytes, workers)) = cpu_sample {
                                timing.record_cpu(spans, bytes, workers);
                                if let (Some(trace), Some(actors)) = (&mut timing.trace, traced_actors) {
                                    trace.record(actors, spans, bytes, &state.dynamic_meshes);
                                }
                            }
                        }
                        if let Some(target) = self.smoke_test_frames
                            && state.frames_rendered >= target
                        {
                            if let Some(mission) = &state.mission {
                                println!("OPERATION_MILLRACE {}", mission.summary());
                            }
                            if let Some(mut timing) = self.benchmark.take() {
                                // Preserve presentation order before metrics sorts the samples.
                                if let Some(trace) = timing.trace.take()
                                    && let Err(err) = trace.save(&timing.intervals)
                                {
                                    self.init_error = Some(err);
                                    event_loop.exit();
                                    return;
                                }
                                let Some((fps, frame)) = timing.metrics() else {
                                    self.init_error = Some("No timed frame intervals".into());
                                    event_loop.exit();
                                    return;
                                };
                                let (median, p95) = (frame.median, frame.p95);
                                println!(
                                    "FRAME_TIMING preset={} shot={} warmup={} samples={} present={:?} avg_fps={fps:.2} median_ms={median:.3} p95_ms={p95:.3}",
                                    env::var("ORBITAL_PRESET").unwrap_or_default(),
                                    env::var("ORBITAL_SHOT").unwrap_or_default(),
                                    FrameTiming::WARMUP,
                                    timing.intervals.len(),
                                    state.renderer.present_mode(),
                                );
                                let samples = timing.uploads.len();
                                debug_assert_eq!(samples, timing.intervals.len());
                                let [sim, pose, actors, detail, upload] =
                                    timing.cpu.map(|d| d.as_secs_f64() * 1000. / samples as f64);
                                println!(
                                    "CPU_TIMING samples={} update_ms={sim:.3} pose_ms={pose:.3} actors_ms={actors:.3} detail_ms={detail:.3} upload_ms={upload:.3} threads={} workers_used={}",
                                    samples,
                                    state.workers.as_ref().map_or(1, rayon::ThreadPool::current_num_threads),
                                    timing.worker_mask.count_ones()
                                );
                                let staging = FrameTiming::summarize(&mut timing.uploads);
                                println!(
                                    "STALL_TIMING frame_p99_ms={:.3} frame_max_ms={:.3} frame_peak_index={} frames_over_33_33_ms={} \
                                     upload_p50_ms={:.3} upload_p99_ms={:.3} upload_max_ms={:.3} upload_peak_index={} \
                                     outlined_mean_bytes={:.0} outlined_max_bytes={}",
                                    frame.p99, frame.max, frame.peak_frame, frame.over_33_33_ms,
                                    staging.median, staging.p99, staging.max, staging.peak_frame,
                                    timing.outlined_bytes as f64 / samples as f64,
                                    timing.max_outlined_bytes
                                );
                            }
                            println!(
                                "SMOKE_TEST_OK adapter=\"{}\" frames={} size={}x{} elapsed={:.2}s version={}",
                                state.renderer.adapter_label(),
                                state.frames_rendered,
                                state.window.inner_size().width,
                                state.window.inner_size().height,
                                state.start_time.elapsed().as_secs_f32(),
                                env!("CARGO_PKG_VERSION")
                            );
                            event_loop.exit();
                        }
                    }
                    FrameStatus::Reconfigure => {
                        let size = state.window.inner_size();
                        state.renderer.resize(size.width, size.height);
                    }
                    FrameStatus::Skipped => {}
                }
            }
            _ => {}
        }
        if had_controls && (state.screen != AppScreen::Playing || state.tactical_map_open || state.hangar_ui_open) {
            state.dash.clear();
            if state.net_runtime.is_none() && state.sim.active_frame().is_some() {
                state.keys.retain(|code| !dash_input::is_drive_key(*code));
                state.jump_queued = false;
            }
        }
    }

    fn device_event(
        &mut self,
        _event_loop: &ActiveEventLoop,
        _device_id: DeviceId,
        event: DeviceEvent,
    ) {
        let Some(state) = self.state.as_mut() else {
            return;
        };
        if state.cursor_captured
            && let DeviceEvent::MouseMotion { delta: (dx, dy) } = event
        {
            state.pending_look.0 += dx as f32;
            state.pending_look.1 += dy as f32;
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(state) = &self.state {
            state.window.request_redraw();
        }
    }
}

fn squad_key(code: KeyCode) -> Option<orbital_rebellion_engine::CapturePointId> {
    use orbital_rebellion_engine::CapturePointId::*;
    match code {
        KeyCode::Digit6 => Some(A),
        KeyCode::Digit7 => Some(B),
        KeyCode::Digit8 => Some(C),
        _ => None,
    }
}

fn build_pilot_input(state: &AppState) -> PilotInput {
    let frame = state.sim.active_frame();
    let sprint = state.keys.contains(&KeyCode::ShiftLeft) || state.keys.contains(&KeyCode::ShiftRight);
    let solo_frame = frame.filter(|_| state.net_runtime.is_none()).map(|f| f.id);
    let airborne = state.net_runtime.is_none() && frame.is_some_and(|f| !f.grounded);
    let lift = airborne || (state.net_runtime.is_none()
        && frame.is_some_and(|f| f.kind == FrameModelKind::Spectre));
    let (axes, dash_pressed) = state.dash.sample(&state.keys, solo_frame, airborne);
    let diving = airborne && (sprint || dash_pressed || frame.is_some_and(|f| f.air_dashing()));
    PilotInput {
        move_forward: axes.forward,
        move_right: axes.right,
        sprint,
        dash_pressed,
        jump: if airborne && dash_pressed {
            axes.up
        } else {
            state.jump_queued || (lift && axes.up)
        },
        crouch: axes.down,
        grapple: state.grapple_queued,
        fire: state.fire_held && state.cursor_captured,
        reload: state.reload_queued,
        interact: state.interact_queued,
        eject: state.eject_queued,
        toggle_camera: state.toggle_camera_queued,
        extract_core: state.extract_core_queued,
        shield_block: (frame.is_some()
            || state.net_runtime.as_ref().is_some_and(|rt| {
                rt.host_core()
                    .and_then(|h| h.player_state(PlayerId(1)))
                    .is_some_and(|p| p.active_frame_id.is_some())
                    || rt.client_core().is_some_and(|c| {
                        matches!(c.state, ClientConnectionState::Connected { player_id, .. }
                            if c.latest_snapshot.as_ref().is_some_and(|s| {
                                s.players.iter().any(|p| p.player_id == player_id && p.active_frame_id.is_some())
                            }))
                    })
            }))
            && (state.rmb_held || (axes.down && !diving)),
        graft: state.keys.contains(&KeyCode::KeyH),
        jettison_arm: state.jettison_queued.then_some(ArmSide::Right),
        knox_posture: state.knox_posture_queued,
        cycle_knox_posture: state.cycle_knox_posture_queued,
        activate_overdrive: state.overdrive_queued,
        look_delta_x: state.pending_look.0,
        look_delta_y: state.pending_look.1,
    }
}

fn build_net_input(state: &AppState, input: &PilotInput) -> NetInputFrame {
    let snap = state.sim.snapshot();
    NetInputFrame {
        move_forward: input.move_forward,
        move_right: input.move_right,
        yaw: snap.yaw,
        pitch: snap.pitch,
        sprint: input.sprint,
        jump: input.jump,
        wall_run: matches!(snap.traversal, TraversalState::WallRunning { .. }),
        grapple: input.grapple,
        frame_dash: input.sprint && snap.active_frame_id.is_some(),
        interact_frame: input.interact,
        eject: input.eject,
        extract_core: input.extract_core,
        fire: input.fire,
        reload: input.reload,
        shield_block: input.shield_block,
        graft: input.graft,
        posture_order: input.knox_posture,
        order_zone: state.net_order_zone_queued,
    }
}

// Check the fixed-step displacement before interpolation. At 240 Hz an
// eight-metre relocation could otherwise look like four ordinary steps.
pub(crate) fn continuous_pose(from: Vec3, to: Vec3) -> bool {
    from.distance_squared(to) <= 4. * 4.
}

fn interpolate_frame(frame: &mut FrameSnapshot, previous: &[FrameSnapshot], alpha: f32) {
    if let Some(prev) = previous.iter().find(|p| p.id == frame.id)
        && prev.kind == frame.kind
        && continuous_pose(prev.position, frame.position)
    {
        frame.position = prev.position.lerp(frame.position, alpha);
        frame.yaw = lerp_angle(prev.yaw, frame.yaw, alpha);
    }
}

fn interpolate_combat(c: &mut FrameCombatSnapshot, previous: &[FrameCombatSnapshot], alpha: f32) {
    if let Some(prev) = previous.iter().find(|p| p.frame_id == c.frame_id)
        && prev.kind == c.kind
        && continuous_pose(prev.position, c.position)
    {
        c.position = prev.position.lerp(c.position, alpha);
        c.yaw = lerp_angle(prev.yaw, c.yaw, alpha);
        c.ground_normal = prev
            .ground_normal
            .lerp(c.ground_normal, alpha)
            .normalize_or(Vec3::Y);
        c.left_arm_pose = lerp_arm_pose(prev.left_arm_pose, c.left_arm_pose, alpha);
        c.right_arm_pose = lerp_arm_pose(prev.right_arm_pose, c.right_arm_pose, alpha);
    }
}

fn lerp_arm_pose(a: ArmPoseSnapshot, b: ArmPoseSnapshot, t: f32) -> ArmPoseSnapshot {
    ArmPoseSnapshot {
        shoulder: a.shoulder.lerp(b.shoulder, t),
        elbow: a.elbow.lerp(b.elbow, t),
        wrist: a.wrist.lerp(b.wrist, t),
        aim_dir: a.aim_dir.lerp(b.aim_dir, t).normalize_or(b.aim_dir),
    }
}

fn lerp_angle(a: f32, b: f32, t: f32) -> f32 {
    let diff = (b - a + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
        - std::f32::consts::PI;
    a + diff * t
}

fn set_cursor_capture(window: &Window, captured: &mut bool, want: bool) {
    if want {
        let locked = window
            .set_cursor_grab(CursorGrabMode::Locked)
            .or_else(|_| window.set_cursor_grab(CursorGrabMode::Confined));
        if locked.is_ok() {
            window.set_cursor_visible(false);
            *captured = true;
        }
    } else {
        let _ = window.set_cursor_grab(CursorGrabMode::None);
        window.set_cursor_visible(true);
        *captured = false;
    }
}

fn apply_reloads(state: &mut AppState, paths: &AssetPaths, changed: ChangedAssets) {
    let mut reloaded = Vec::new();
    let mut succeeded = ChangedAssets::default();
    let mut errors = Vec::new();

    if changed.sky_shader {
        match state.renderer.reload_sky_shader(&paths.sky_shader) {
            Ok(()) => {
                succeeded.sky_shader = true;
                reloaded.push("sky_crown.wgsl");
            }
            Err(e) => errors.push(e),
        }
    }
    if changed.surface_shader {
        match state.renderer.reload_surface_shader(&paths.surface_shader) {
            Ok(()) => {
                succeeded.surface_shader = true;
                reloaded.push("surface.wgsl");
            }
            Err(e) => errors.push(e),
        }
    }
    if changed.cockpit_shader {
        match state.renderer.reload_cockpit_shader(&paths.cockpit_shader) {
            Ok(()) => {
                succeeded.cockpit_shader = true;
                reloaded.push("cockpit_crack.wgsl");
            }
            Err(e) => errors.push(e),
        }
    }
    if changed.pilot_tuning {
        match PilotTuning::load_ron(&paths.pilot_tuning) {
            Ok(tuning) => {
                state.sim.update_tuning(tuning);
                succeeded.pilot_tuning = true;
                reloaded.push("pilot.ron");
            }
            Err(e) => errors.push(e.to_string()),
        }
    }
    if changed.frame_tuning {
        match FrameTuning::load_ron(&paths.frame_tuning) {
            Ok(tuning) => {
                state.sim.update_frame_tuning(tuning);
                succeeded.frame_tuning = true;
                reloaded.push("frame.ron");
            }
            Err(e) => errors.push(e.to_string()),
        }
    }
    if changed.frame_variants {
        match FrameVariantCatalog::load_ron(&paths.frame_variants) {
            Ok(variants) => {
                state.sim.update_frame_variants(variants);
                succeeded.frame_variants = true;
                reloaded.push("frame_variants.ron");
            }
            Err(e) => errors.push(e.to_string()),
        }
    }
    if changed.weapons_tuning {
        match WeaponCatalog::load_ron(&paths.weapons_tuning) {
            Ok(weapons) => {
                state.sim.update_weapons(weapons);
                succeeded.weapons_tuning = true;
                reloaded.push("weapons.ron");
            }
            Err(e) => errors.push(e.to_string()),
        }
    }
    if changed.knox_barks {
        match KnoxBarkCatalog::load_ron(&paths.knox_barks) {
            Ok(barks) => {
                state.sim.update_knox_barks(barks);
                succeeded.knox_barks = true;
                reloaded.push("knox_barks.ron");
            }
            Err(e) => errors.push(e.to_string()),
        }
    }
    if changed.courtyard_scene && (state.sortie.is_some() || state.current_sector != ActiveSector::Courtyard) {
        state.yard_layout = None;
        succeeded.courtyard_scene = true;
        reloaded.push("new scene on redeployment");
    } else if changed.courtyard_scene {
        match SectorScene::load_glb(&paths.courtyard_scene) {
            Ok(scene) => {
                state.renderer.upload_scene(&scene);
                state.dynamic_meshes.set_surfaces(&scene);
                state.sim.reload_scene(&scene);
                state.prev_frames = state.sim.frames();
                state.prev_frame_combats = state.sim.frame_combat_snapshots();
                succeeded.courtyard_scene = true;
                reloaded.push("colonial_courtyard.glb");
            }
            Err(e) => errors.push(e.to_string()),
        }
    }
    state.watcher.mark_reloaded(&succeeded);

    for err in &errors {
        eprintln!("[live-reload error] {err}");
    }
    let msg = if !errors.is_empty() {
        format!("Reload warning: {}", errors[0])
    } else if !reloaded.is_empty() {
        format!("Reloaded {}", reloaded.join(", "))
    } else {
        return;
    };
    state.toast = Some((msg, Instant::now()));
}

fn configure_sector_mode(sim: &mut HeadlessSimulation, sector: ActiveSector, scene: &SectorScene) {
    match sector {
        ActiveSector::ConcordValley => {
            sim.enable_skirmish(scene, SkirmishConfig::default());
        }
        ActiveSector::CoastalStarFort => {
            sim.enable_skirmish(scene, SkirmishConfig::default());
            if let Some(proto_id) = sim
                .frames()
                .iter()
                .find(|f| f.kind == FrameModelKind::Prototype)
                .map(|f| f.id)
            {
                sim.enable_star_fort_finale(proto_id, FinaleConfig::default());
            }
        }
        ActiveSector::Courtyard | ActiveSector::BarnHangar => {}
    }
}

fn deployment_to_active_sector(target: DeploymentSector) -> ActiveSector {
    match target {
        DeploymentSector::Courtyard => ActiveSector::Courtyard,
        DeploymentSector::ConcordValley => ActiveSector::ConcordValley,
        DeploymentSector::CoastalStarFort => ActiveSector::CoastalStarFort,
    }
}

fn deploy_sector_from_hangar(
    state: &mut AppState,
    paths: &AssetPaths,
    target: DeploymentSector,
) -> Result<(), String> {
    load_sector_into_state(state, paths, deployment_to_active_sector(target))
}

fn load_sector_into_state(
    state: &mut AppState,
    paths: &AssetPaths,
    next_sector: ActiveSector,
) -> Result<(), String> {
    let owned_profile = state
        .story_campaign
        .as_ref()
        .map(|c| c.hangar_profile.clone());
    load_sector_into_state_with_profile(state, paths, next_sector, owned_profile.as_ref())?;
    if let Some(ref mut camp) = state.story_campaign {
        camp.hangar_profile.clear_sector_harvest_log();
    } else {
        state.hangar_profile.clear_sector_harvest_log();
    }
    Ok(())
}

fn load_sector_into_state_with_profile(
    state: &mut AppState,
    paths: &AssetPaths,
    next_sector: ActiveSector,
    story_profile: Option<&BarnHangarProfile>,
) -> Result<(), String> {
    load_sector(state, paths, next_sector, SectorSetup::Standard(story_profile))
}

#[derive(Clone, Copy)]
enum SectorSetup<'a> {
    Standard(Option<&'a BarnHangarProfile>),
    Practice(practice::Sortie),
    Millrace,
}

fn load_sector(
    state: &mut AppState,
    paths: &AssetPaths,
    next_sector: ActiveSector,
    setup: SectorSetup<'_>,
) -> Result<(), String> {
    let sortie = match setup {
        SectorSetup::Practice(order) => Some(order),
        _ => None,
    };
    let (scene_path, nav_paths) = paths.sector_paths(next_sector);
    // T reuses the uploaded geometry and pre-cut debris. Only collision and
    // spawn data are retained on the CPU, never a second set of mesh buffers.
    let cached = state.yard_layout.as_ref().filter(|_| {
        sortie.is_some_and(|s| s.yard) && state.sortie == sortie
    });
    let reset_yard = cached.is_some();
    let mut scene = if let Some(saved) = cached {
        saved.clone()
    } else {
        let mut loaded = SectorScene::load_glb(scene_path).map_err(|e| e.to_string())?;
        match setup {
            SectorSetup::Practice(order) => order.arrange(&mut loaded, &paths.concord_scene)?,
            SectorSetup::Millrace => millrace::prepare(&mut loaded)?,
            SectorSetup::Standard(_) => {}
        }
        loaded
    };
    let mut sim = HeadlessSimulation::with_all_catalogs(
        &scene,
        state.sim.tuning().clone(),
        state.sim.weapons().clone(),
        state.sim.frame_tuning().clone(),
        state.sim.frame_variants().clone(),
    );
    if let Some((p_nav, f_nav)) = nav_paths
        && let Ok(nav) = DualScaleNavMaps::load_files(p_nav, f_nav)
    {
        sim.set_nav_maps(nav);
    }
    let mut mission = None;
    match setup {
        SectorSetup::Millrace => mission = Some(millrace::start(&mut sim, &scene)?),
        SectorSetup::Practice(order) => order.start(&mut sim, &scene)?,
        SectorSetup::Standard(story_profile) => {
            let active_profile = story_profile.unwrap_or(&state.hangar_profile);
            apply_active_loadout(&mut sim, active_profile);
            if story_profile.is_some() {
                sim.set_story_irreplaceable_frame(sim.frames().first().map(|f| f.id));
            }
            configure_sector_mode(&mut sim, next_sector, &scene);
        }
    }
    state.mission = mission;
    state.sortie = sortie;
    state.motion = motion::Motion::default();
    state.contact = impact::Feedback::default();
    state.knox_audio.belt_tool(None, None);
    state.keys.clear();
    state.pending_look = (0., 0.);
    state.melee_mouse = false;
    state.melee_queue = false;
    state.rmb_held = false;
    state.fire_held = false;
    state.interact_queued = false;
    state.eject_queued = false;
    state.jump_queued = false;
    state.dash.clear();
    state.grapple_queued = false;
    state.hit_marker_timer = 0.;
    state.kill_marker_timer = 0.;
    state.toggle_camera_queued = false;
    state.reload_queued = false;
    state.extract_core_queued = false;
    state.jettison_queued = false;
    state.knox_posture_queued = None;
    state.cycle_knox_posture_queued = false;
    if reset_yard {
        state.dynamic_meshes.clear_contacts();
    } else {
        state.renderer.upload_scene(&scene);
        state.dynamic_meshes.set_surfaces(&scene);
        state.yard_layout = sortie.filter(|s| s.yard).map(|_| {
            scene.meshes = Vec::new();
            scene
        });
    }
    if let Some(mut rt) = state.net_runtime.take() {
        rt.shutdown_host("Host switched Sector");
    }
    state.steam_session.clear_rich_presence();
    state.room_code = None;
    state.prev_snap = sim.snapshot();
    state.prev_frames = sim.frames();
    state.prev_frame_combats = sim.frame_combat_snapshots();
    state.last_cam_key = (state.prev_snap.active_frame_id, state.prev_snap.camera_mode);
    state.cam_blend = None;
    state.active_bark = None;
    state.finale_subtitle = None;
    state.last_frame = Instant::now();
    state.sim = sim;
    state.current_sector = next_sector;
    Ok(())
}

fn parse_cli_args() -> (
    ActiveSector,
    Option<u64>,
    Option<NetLaunchMode>,
    GameMode,
    AppScreen,
    Option<String>,
) {
    parse_cli_args_from(env::args().skip(1))
}

fn parse_cli_args_from<I>(args: I) -> (
    ActiveSector,
    Option<u64>,
    Option<NetLaunchMode>,
    GameMode,
    AppScreen,
    Option<String>,
)
where
    I: IntoIterator<Item = String>,
{
    let mut sector: Option<ActiveSector> = None;
    let mut smoke_test_frames = None;
    let mut net_mode = None;
    let mut game_mode = GameMode::MultiplayerSkirmish;
    let mut has_gameplay_override = false;
    let mut startup_toast = None;
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        if let Some(val) = arg.strip_prefix("+connect=") {
            match parse_connect_target(val) {
                Ok(mode) => {
                    has_gameplay_override = true;
                    net_mode = Some(mode);
                }
                Err(err) => {
                    startup_toast = Some(format!("INVALID +connect: {err}"));
                }
            }
            continue;
        }
        match arg.as_str() {
            "--mode" => {
                has_gameplay_override = true;
                if let Some(val) = args.next()
                    && val == "story"
                {
                    game_mode = GameMode::SoloStory;
                }
            }
            "--smoke-test-frames" => {
                if let Some(val) = args.next() {
                    smoke_test_frames = val.parse::<u64>().ok();
                }
            }
            "--sector" => {
                has_gameplay_override = true;
                if let Some(val) = args.next() {
                    sector = Some(match val.as_str() {
                        "concord_valley" | "concord" => ActiveSector::ConcordValley,
                        "barn_hangar" | "hangar" => ActiveSector::BarnHangar,
                        "star_fort" | "coastal_star_fort" => ActiveSector::CoastalStarFort,
                        _ => ActiveSector::Courtyard,
                    });
                }
            }
            "--net-host" => {
                if let Some(val) = args.next()
                    && let Ok(port) = val.parse::<u16>()
                {
                    has_gameplay_override = true;
                    net_mode = Some(NetLaunchMode::UdpHost(port));
                }
            }
            "--net-join" => {
                if let Some(val) = args.next() {
                    has_gameplay_override = true;
                    net_mode = Some(NetLaunchMode::UdpJoin(val));
                }
            }
            "--net-steam-host" => {
                has_gameplay_override = true;
                net_mode = Some(NetLaunchMode::SteamHost);
            }
            "--net-steam-join" => {
                if let Some(val) = args.next()
                    && let Ok(steam_id) = val.parse::<u64>()
                {
                    has_gameplay_override = true;
                    net_mode = Some(NetLaunchMode::SteamJoin(steam_id));
                }
            }
            "+connect" => {
                if let Some(val) = args.next() {
                    match parse_connect_target(&val) {
                        Ok(mode) => {
                            has_gameplay_override = true;
                            net_mode = Some(mode);
                        }
                        Err(err) => {
                            startup_toast = Some(format!("INVALID +connect: {err}"));
                        }
                    }
                } else {
                    startup_toast = Some("MISSING ADDRESS AFTER +connect".to_string());
                }
            }
            _ => {}
        }
    }
    let initial_screen = if net_mode.is_some() {
        AppScreen::StagingLobby
    } else if has_gameplay_override {
        AppScreen::Playing
    } else {
        AppScreen::TitleMenu
    };
    let resolved_sector = if has_gameplay_override {
        sector.unwrap_or_else(|| {
            if net_mode.is_some() {
                ActiveSector::ConcordValley
            } else {
                ActiveSector::Courtyard
            }
        })
    } else {
        ActiveSector::BarnHangar
    };
    (
        resolved_sector,
        smoke_test_frames,
        net_mode,
        game_mode,
        initial_screen,
        startup_toast,
    )
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum NetLaunchMode {
    UdpHost(u16),
    UdpJoin(String),
    SteamHost,
    SteamJoin(u64),
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let (sector, smoke_test_frames, net_mode, game_mode, initial_screen, startup_toast) =
        parse_cli_args();
    let paths = AssetPaths::resolve();
    let event_loop = EventLoop::new()?;
    event_loop.set_control_flow(ControlFlow::Poll);

    let mut app = App::new(
        paths,
        sector,
        smoke_test_frames,
        net_mode,
        game_mode,
        initial_screen,
        startup_toast,
    );
    if env::var("ORBITAL_BENCHMARK").as_deref() == Ok("1") {
        let target = smoke_test_frames.unwrap_or_default();
        if app.net_mode.is_some()
            || app.game_mode == GameMode::SoloStory
            || app.initial_screen != AppScreen::Playing
            || target <= FrameTiming::WARMUP
            || env::var("ORBITAL_PRESET").is_err()
            || env::var("ORBITAL_SHOT").is_err()
        {
            return Err("Benchmark requires an offline Sector, ORBITAL_PRESET, ORBITAL_SHOT and more than 32 smoke-test frames".into());
        }
        if env::var_os("ORBITAL_CAPTURE").is_some() || env::var_os("ORBITAL_MOVIE").is_some() {
            return Err("Disable screenshot and movie recording before timing a shot".into());
        }
        app.benchmark = Some(FrameTiming {
            trace: frame_trace::Trace::from_env(target - FrameTiming::WARMUP)?,
            ..Default::default()
        });
    }
    if smoke_test_frames.is_some() && app.net_mode.is_none() {
        if let Ok(name) = env::var("ORBITAL_PRESET") {
            app.capture_graphics = Some(graphics::GraphicsSettings::capture_preset(&name)?);
            eprintln!("[graphics] offline capture preset {name}");
        }
        if let Ok(name) = env::var("ORBITAL_SHOT") {
            app.shot = Some(showcase::Shot::parse(&name, sector)?);
            if let Some(path) = env::var_os("ORBITAL_MOVIE") {
                app.movie = Some(std::fs::File::create_new(path)?);
            }
        }
    }
    event_loop.run_app(&mut app)?;

    if let Some(err) = app.init_error {
        return Err(err.into());
    }
    if app.benchmark.is_some() {
        return Err("Benchmark cancelled".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn frame_and_weapon_snap_together_on_relocation_or_chassis_change() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let scene = SectorScene::load_glb(assets.join("scenes/colonial_courtyard.glb")).unwrap();
        let tuning = PilotTuning::load_ron(assets.join("tuning/pilot.ron")).unwrap();
        let sim = HeadlessSimulation::new(&scene, tuning);
        let prev = sim.frames()[0];
        let combat = sim
            .frame_combat_snapshots()
            .into_iter()
            .find(|c| c.frame_id == prev.id)
            .unwrap();
        for (metres, replace, blend) in [(0.4, false, true), (8., false, false), (0.4, true, false)]
        {
            let mut frame = prev;
            let mut arms = combat;
            if replace {
                frame.kind = if prev.kind == FrameModelKind::Vanguard {
                    FrameModelKind::Minuteman
                } else {
                    FrameModelKind::Vanguard
                };
                arms.kind = frame.kind;
            }
            let offset = Vec3::X * metres;
            frame.position += offset;
            arms.position += offset;
            arms.right_arm_pose.wrist += offset;
            interpolate_frame(&mut frame, &[prev], 0.25);
            interpolate_combat(&mut arms, &[combat], 0.25);
            let expected = offset * if blend { 0.25 } else { 1. };
            assert!(frame.position.abs_diff_eq(prev.position + expected, 1e-5));
            assert!(arms.position.abs_diff_eq(combat.position + expected, 1e-5));
            assert!(
                arms.right_arm_pose
                    .wrist
                    .abs_diff_eq(combat.right_arm_pose.wrist + expected, 1e-5)
            );
        }
    }

    #[test]
    fn benchmark_skips_warmup_and_measures_actual_frame_intervals() {
        let mut timing = FrameTiming::default();
        let mut now = Instant::now();
        for frame in 1..=FrameTiming::WARMUP {
            now += Duration::from_secs(1);
            timing.presented(frame, now);
        }
        assert!(timing.metrics().is_none());
        // A slow outlier affects throughput but stays outside the 95th percentile.
        for i in 1..=20 {
            now += Duration::from_millis(if i == 1 { 110 } else { 10 });
            timing.presented(FrameTiming::WARMUP + i, now);
        }
        assert_eq!(timing.intervals.len(), 20);
        let (fps, stats) = timing.metrics().unwrap();
        assert!((fps - 20. / 0.3).abs() < 1e-6);
        assert_eq!((stats.median, stats.p95), (10., 10.));
    }

    #[test]
    fn benchmark_interpolates_even_median_and_uses_nearest_rank_tail() {
        let mut timing = FrameTiming {
            intervals: [8, 10, 2, 4].map(Duration::from_millis).to_vec(),
            ..Default::default()
        };
        let (_, stats) = timing.metrics().unwrap();
        assert_eq!((stats.median, stats.p95), (6., 10.));
    }

    #[test]
    fn benchmark_preserves_frame_and_upload_peak_indices_before_sorting() {
        let mut timing = FrameTiming::default();
        let mut now = Instant::now();
        timing.presented(FrameTiming::WARMUP, now);
        for i in 0..100 {
            let mut spans = [Duration::ZERO; 5];
            spans[4] = Duration::from_millis(if i == 12 { 40 } else { 3 });
            let elapsed = match i {
                2 => 33_330,
                12 => 45_000,
                80 => 1_500_000,
                _ => 8_000,
            };
            now += Duration::from_micros(elapsed);
            timing.presented(FrameTiming::WARMUP + i + 1, now);
            timing.record_cpu(spans, if i == 3 { 800 } else { 400 }, 1);
        }
        let (_, frame) = timing.metrics().unwrap();
        let upload = FrameTiming::summarize(&mut timing.uploads);
        assert_eq!((frame.p99, frame.max, frame.over_33_33_ms), (45., 1500., 2));
        assert_eq!(frame.peak_frame, FrameTiming::WARMUP + 80);
        assert_eq!((upload.median, upload.p99, upload.max), (3., 3., 40.));
        assert_eq!(upload.peak_frame, FrameTiming::WARMUP + 12);
        assert_eq!(timing.outlined_bytes, 40_400);
        assert_eq!(timing.max_outlined_bytes, 800);
    }

    fn unique_temp_dir(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dir = env::temp_dir().join(format!("orbital_rebellion_{name}_{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn touch_sentinel(root: &Path) {
        let sentinel = root.join(ASSET_SENTINEL);
        fs::create_dir_all(sentinel.parent().unwrap()).unwrap();
        fs::write(sentinel, b"glb").unwrap();
    }

    #[test]
    fn resolve_asset_root_prefers_exe_dir_then_cwd_then_fallback() {
        let exe = unique_temp_dir("exe_root");
        let cwd = unique_temp_dir("cwd_root");
        let fallback = unique_temp_dir("fallback_root");

        // Neither exe nor cwd has sentinel -> fallback.
        assert_eq!(
            resolve_asset_root(Some(&exe), Some(&cwd), &fallback),
            fallback
        );

        // CWD has sentinel -> cwd wins over fallback.
        touch_sentinel(&cwd);
        assert_eq!(resolve_asset_root(Some(&exe), Some(&cwd), &fallback), cwd);

        // Exe dir has sentinel -> exe wins over cwd and fallback.
        touch_sentinel(&exe);
        assert_eq!(resolve_asset_root(Some(&exe), Some(&cwd), &fallback), exe);

        let _ = fs::remove_dir_all(&exe);
        let _ = fs::remove_dir_all(&cwd);
        let _ = fs::remove_dir_all(&fallback);
    }

    #[test]
    fn parse_cli_args_defaults_to_title_menu_on_barn_hangar_and_preserves_overrides() {
        let args = |items: &[&str]| items.iter().map(|s| (*s).to_string()).collect::<Vec<_>>();

        let (sec, smoke, net, mode, screen, toast) = parse_cli_args_from(args(&[]));
        assert_eq!(sec, ActiveSector::BarnHangar);
        assert_eq!(smoke, None);
        assert_eq!(net, None);
        assert_eq!(mode, GameMode::MultiplayerSkirmish);
        assert_eq!(screen, AppScreen::TitleMenu);
        assert_eq!(toast, None);

        let (sec, smoke, _, _, screen, _) = parse_cli_args_from(args(&["--smoke-test-frames", "5"]));
        assert_eq!(sec, ActiveSector::BarnHangar);
        assert_eq!(smoke, Some(5));
        assert_eq!(screen, AppScreen::TitleMenu);

        let (sec, _, _, mode, screen, _) = parse_cli_args_from(args(&["--sector", "courtyard"]));
        assert_eq!(sec, ActiveSector::Courtyard);
        assert_eq!(mode, GameMode::MultiplayerSkirmish);
        assert_eq!(screen, AppScreen::Playing);

        let (sec, _, _, mode, screen, _) =
            parse_cli_args_from(args(&["--mode", "story", "--sector", "star_fort"]));
        assert_eq!(sec, ActiveSector::CoastalStarFort);
        assert_eq!(mode, GameMode::SoloStory);
        assert_eq!(screen, AppScreen::Playing);

        let (sec, _, net, _, screen, _) = parse_cli_args_from(args(&["--net-host", "27015"]));
        assert_eq!(sec, ActiveSector::ConcordValley);
        assert_eq!(net, Some(NetLaunchMode::UdpHost(27015)));
        assert_eq!(screen, AppScreen::StagingLobby);

        let (sec, _, net, _, screen, _) = parse_cli_args_from(args(&["--net-host", "not_a_port"]));
        assert_eq!(sec, ActiveSector::BarnHangar);
        assert_eq!(net, None);
        assert_eq!(screen, AppScreen::TitleMenu);

        let (sec, _, net, _, screen, _) = parse_cli_args_from(args(&["--net-steam-join", "bad_id"]));
        assert_eq!(sec, ActiveSector::BarnHangar);
        assert_eq!(net, None);
        assert_eq!(screen, AppScreen::TitleMenu);

        let (sec, _, net, _, screen, _) = parse_cli_args_from(args(&["--net-join"]));
        assert_eq!(sec, ActiveSector::BarnHangar);
        assert_eq!(net, None);
        assert_eq!(screen, AppScreen::TitleMenu);
    }

    #[test]
    fn parse_cli_args_supports_steam_connect_room_codes_and_rejects_malformed() {
        let args = |items: &[&str]| items.iter().map(|s| (*s).to_string()).collect::<Vec<_>>();
        let host_id = 76561198042424242u64;
        let orb = RoomCode::SteamP2P(host_id).encode();

        let (sec, _, net, _, screen, toast) = parse_cli_args_from(args(&["+connect", &orb]));
        assert_eq!(sec, ActiveSector::ConcordValley);
        assert_eq!(net, Some(NetLaunchMode::SteamJoin(host_id)));
        assert_eq!(screen, AppScreen::StagingLobby);
        assert_eq!(toast, None);

        let eq_arg = format!("+connect={orb}");
        let (sec, _, net, _, screen, toast) = parse_cli_args_from(args(&[&eq_arg]));
        assert_eq!(sec, ActiveSector::ConcordValley);
        assert_eq!(net, Some(NetLaunchMode::SteamJoin(host_id)));
        assert_eq!(screen, AppScreen::StagingLobby);
        assert_eq!(toast, None);

        let (sec, _, net, _, screen, toast) =
            parse_cli_args_from(args(&["+connect", "LOC-127.0.0.1:27015"]));
        assert_eq!(sec, ActiveSector::ConcordValley);
        assert_eq!(net, Some(NetLaunchMode::UdpJoin("127.0.0.1:27015".to_string())));
        assert_eq!(screen, AppScreen::StagingLobby);
        assert_eq!(toast, None);

        let (sec, _, net, _, screen, toast) =
            parse_cli_args_from(args(&["+connect", "127.0.0.1:27016"]));
        assert_eq!(sec, ActiveSector::ConcordValley);
        assert_eq!(net, Some(NetLaunchMode::UdpJoin("127.0.0.1:27016".to_string())));
        assert_eq!(screen, AppScreen::StagingLobby);
        assert_eq!(toast, None);

        let id_str = host_id.to_string();
        let (sec, _, net, _, screen, toast) = parse_cli_args_from(args(&["+connect", &id_str]));
        assert_eq!(sec, ActiveSector::ConcordValley);
        assert_eq!(net, Some(NetLaunchMode::SteamJoin(host_id)));
        assert_eq!(screen, AppScreen::StagingLobby);
        assert_eq!(toast, None);

        let (sec, _, net, _, screen, toast) =
            parse_cli_args_from(args(&["+connect", "ORB-BAD-CODE"]));
        assert_eq!(sec, ActiveSector::BarnHangar);
        assert_eq!(net, None);
        assert_eq!(screen, AppScreen::TitleMenu);
        assert!(toast.is_some_and(|t| t.contains("INVALID +connect")));

        let (sec, _, net, _, screen, toast) = parse_cli_args_from(args(&["+connect"]));
        assert_eq!(sec, ActiveSector::BarnHangar);
        assert_eq!(net, None);
        assert_eq!(screen, AppScreen::TitleMenu);
        assert!(toast.is_some_and(|t| t.contains("MISSING ADDRESS")));
    }

    #[test]
    fn initial_room_code_is_none_when_offline() {
        let udp_join = NetLaunchMode::UdpJoin("127.0.0.1:27015".to_string());
        let steam_join = NetLaunchMode::SteamJoin(76561198000000001);
        assert_eq!(initial_room_code(None, Some(&udp_join)), None);
        assert_eq!(initial_room_code(None, Some(&steam_join)), None);
        assert_eq!(initial_room_code(None, None), None);
    }
}
