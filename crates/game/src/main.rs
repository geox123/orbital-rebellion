mod audio;
mod combat_visuals;
mod frame_visuals;
mod hangar_ui;
mod menu_ui;
mod net_steam;
mod renderer;
mod story_ui;
mod tactical_map;
mod watcher;

use std::collections::HashSet;
use std::env;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use audio::KnoxRadioAudio;
use combat_visuals::{
    DynamicMeshes, ViewmodelState, append_infantry_bots, append_remote_pilots,
    append_skyward_rail_beam, build_combat_visuals,
};
use frame_visuals::build_frame_visuals;
use glam::{Mat4, Vec3, Vec4};
use menu_ui::{
    AppScreen, MatchEndedAction, MatchEndedState, MultiplayerModalAction, MultiplayerModalState,
    PauseAction, StagingLobbyAction, StagingLobbyState, StorySaveSummary, TitleAction,
    barn_hangar_orbit_camera, concord_valley_lobby_camera,
};
use net_steam::{SharedSteamSession, SteamRelayClient, SteamRelayHost};
use orbital_rebellion_engine::{
    ArmPoseSnapshot, ArmSide, BarnHangarProfile, CameraMode, ChassisPowerState,
    ClientConnectionState, ClientNetSession, ClientSessionCore, CombatEvent, DeploymentSector,
    DroppedFrameWeaponSnapshot, DroppedWeaponSnapshot, DualScaleNavMaps, FIXED_DT, Faction,
    FinaleConfig, FinaleEvent, FrameCombatEvent, FrameCombatSnapshot, FrameEvent, FrameModelKind,
    FramePrototype, FrameSnapshot, FrameTuning, FrameVariantCatalog, GameMode, HeadlessSimulation,
    HostNetSession, HostSessionCore, KnoxBarkCatalog, KnoxBarkEvent, KnoxCoreState, KnoxEvent,
    KnoxPosture, KnoxSnapshot, LimbSocket, LobbyPlayerSummary, MAX_HUMAN_PLAYERS, MatchPhase,
    NetInputFrame, PilotInput, PilotSnapshot, PilotTuning, PlayerId, PlayerNetState, RoomCode,
    SectorScene, SeveredLimbDebrisSnapshot, SkirmishConfig, SkirmishEvent, StoryCampaignState,
    StoryEvent, TacticalCommand, TraversalState, WeaponCatalog, WeaponSpec,
    clamp_multiplayer_frame, normalize_frame_for_faction,
};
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
    toon_shader: PathBuf,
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
            toon_shader: root.join("assets/shaders/toon_outline.wgsl"),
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

    fn hud_state(&self) -> (Vec<(Vec3, f32)>, Option<String>, Option<String>) {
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

fn host_hud_state(core: &HostSessionCore, label: &str) -> (Vec<(Vec3, f32)>, Option<String>, Option<String>) {
    let remote = core
        .all_players()
        .into_iter()
        .filter(|p| p.player_id != PlayerId(1))
        .map(|p| (Vec3::from_array(p.position), p.yaw))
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
) -> (Vec<(Vec3, f32)>, Option<String>, Option<String>) {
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
                        remote.push((pos, p.yaw));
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
    hit_marker_timer: f32,
    kill_marker_timer: f32,

    last_cam_key: (Option<u32>, CameraMode),
    last_rendered_cam: CameraView,
    cam_blend: Option<(CameraView, f32)>,

    prev_snap: PilotSnapshot,
    prev_frames: Vec<FrameSnapshot>,
    prev_frame_combats: Vec<FrameCombatSnapshot>,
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

struct App {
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
            .with_title(title)
            .with_inner_size(LogicalSize::new(1280.0, 720.0));
        let window = match event_loop.create_window(attrs) {
            Ok(w) => Arc::new(w),
            Err(e) => {
                self.init_error = Some(format!("create_window failed: {e}"));
                event_loop.exit();
                return;
            }
        };

        let (scene_path, nav_paths) = self.paths.sector_paths(self.sector);
        let scene = match SectorScene::load_glb(scene_path) {
            Ok(s) => s,
            Err(e) => {
                self.init_error = Some(e.to_string());
                event_loop.exit();
                return;
            }
        };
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
            &self.paths.sky_shader,
            &self.paths.toon_shader,
            &self.paths.cockpit_shader,
        ) {
            Ok(r) => r,
            Err(e) => {
                self.init_error = Some(e);
                event_loop.exit();
                return;
            }
        };

        let egui_ctx = egui::Context::default();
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
        configure_sector_mode(&mut sim, self.sector, &scene);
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
            toon_shader: self.paths.toon_shader.clone(),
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
            grapple_queued: false,
            reload_queued: false,
            interact_queued: false,
            eject_queued: false,
            toggle_camera_queued: false,
            extract_core_queued: false,
            jettison_queued: false,
            knox_posture_queued: None,
            cycle_knox_posture_queued: false,
            dynamic_meshes: DynamicMeshes::default(),
            frame_draws: Vec::new(),
            hit_marker_timer: 0.0,
            kill_marker_timer: 0.0,
            last_cam_key: (prev_snap.active_frame_id, prev_snap.camera_mode),
            last_rendered_cam: initial_cam,
            cam_blend: None,
            prev_snap,
            prev_frames,
            prev_frame_combats,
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
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let Some(state) = self.state.as_mut() else {
            return;
        };

        let _ = state.egui_state.on_window_event(&state.window, &event);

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
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    match event.state {
                        ElementState::Pressed => {
                            if code == KeyCode::Escape && !event.repeat {
                                match state.screen {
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
                            } else if code == KeyCode::F5 && !event.repeat {
                                let all = ChangedAssets {
                                    sky_shader: true,
                                    toon_shader: true,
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
                            } else if code == KeyCode::Space && !event.repeat {
                                state.jump_queued = true;
                            } else if code == KeyCode::KeyF && !event.repeat {
                                state.grapple_queued = true;
                            } else if code == KeyCode::KeyR && !event.repeat {
                                state.reload_queued = true;
                            } else if code == KeyCode::KeyE && !event.repeat {
                                state.interact_queued = true;
                            } else if code == KeyCode::KeyX && !event.repeat {
                                state.eject_queued = true;
                            } else if code == KeyCode::KeyV && !event.repeat {
                                state.toggle_camera_queued = true;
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
                                    } else {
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
                let dt = now.duration_since(state.last_frame).as_secs_f32().min(MAX_FRAME_DT);
                state.last_frame = now;
                if dt > 1e-4 {
                    state.fps_smooth = state.fps_smooth * 0.9 + (1.0 / dt) * 0.1;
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
                    }
                    let in_active_play = state.screen == AppScreen::Playing;
                    let input = if in_active_play {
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
                        state.sim.step(input, FIXED_DT);
                    }
                    for ev in state.sim.drain_events() {
                        match ev {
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
                            FrameEvent::HullDamaged { critical, .. } if critical => {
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
                        state.active_bark = Some((bark, Instant::now()));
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
                    state.jump_queued = false;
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

                let time_sec = state.start_time.elapsed().as_secs_f32();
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
                let yaw = state.prev_snap.yaw + (curr.yaw - state.prev_snap.yaw) * alpha;
                let base_pitch =
                    state.prev_snap.pitch + (curr.pitch - state.prev_snap.pitch) * alpha;
                let recoil_pitch = state.prev_snap.recoil_pitch_offset
                    + (curr.recoil_pitch_offset - state.prev_snap.recoil_pitch_offset) * alpha;
                let pitch = (base_pitch + recoil_pitch).clamp(-1.54, 1.54);
                let roll = state.prev_snap.roll + (curr.roll - state.prev_snap.roll) * alpha;

                let raw_frames = active_sim.frames();
                let frames: Vec<FrameSnapshot> = raw_frames
                    .iter()
                    .map(|f| {
                        let mut interp = *f;
                        if let Some(prev) = state.prev_frames.iter().find(|pf| pf.id == f.id) {
                            interp.position = prev.position.lerp(f.position, alpha);
                            interp.yaw = lerp_angle(prev.yaw, f.yaw, alpha);
                        }
                        interp
                    })
                    .collect();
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
                    AppScreen::TitleMenu | AppScreen::StagingLobby
                ) || (state.screen == AppScreen::MultiplayerModal
                    && !state.mp_return_to_pause
                    && !state.mp_return_to_lobby);
                let in_lobby_backdrop = state.screen == AppScreen::StagingLobby
                    || (state.screen == AppScreen::MultiplayerModal && state.mp_return_to_lobby);
                let (camera, blend_t) = if in_lobby_backdrop
                    && state.current_sector == ActiveSector::ConcordValley
                {
                    state.cam_blend = None;
                    (concord_valley_lobby_camera(time_sec), 1.0)
                } else if in_menu_backdrop
                    && state.current_sector == ActiveSector::BarnHangar
                {
                    state.cam_blend = None;
                    (barn_hangar_orbit_camera(time_sec), 1.0)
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
                state.last_rendered_cam = camera;

                let view_proj = state.renderer.view_proj_matrix(camera);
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
                let nearby_frame = active_sim.nearby_frame();
                let nearby_frame_weapon = active_sim.nearby_dropped_frame_weapon();
                let nearby_debris = active_sim.nearby_salvageable_debris();
                let raw_combats = active_sim.frame_combat_snapshots();
                let combats: Vec<FrameCombatSnapshot> = raw_combats
                    .iter()
                    .map(|c| {
                        let mut interp = *c;
                        if let Some(prev) = state
                            .prev_frame_combats
                            .iter()
                            .find(|pc| pc.frame_id == c.frame_id)
                        {
                            interp.position = prev.position.lerp(c.position, alpha);
                            interp.yaw = lerp_angle(prev.yaw, c.yaw, alpha);
                            interp.ground_normal = prev
                                .ground_normal
                                .lerp(c.ground_normal, alpha)
                                .normalize_or(Vec3::Y);
                            interp.left_arm_pose =
                                lerp_arm_pose(prev.left_arm_pose, c.left_arm_pose, alpha);
                            interp.right_arm_pose =
                                lerp_arm_pose(prev.right_arm_pose, c.right_arm_pose, alpha);
                        }
                        interp
                    })
                    .collect();
                let active_combat = curr
                    .active_frame_id
                    .and_then(|id| combats.iter().find(|c| c.frame_id == id).copied());
                let show_cockpit = curr.camera_mode == CameraMode::FirstPersonCockpit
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
                let move_speed =
                    (curr.velocity.x * curr.velocity.x + curr.velocity.z * curr.velocity.z).sqrt();
                let dummies = active_sim.dummies();
                let pickups = active_sim.dropped_weapons();
                let tracers = active_sim.active_tracers();
                let debris = active_sim.severed_debris();
                let dropped_frame_weapons = active_sim.dropped_frame_weapons();
                let hazards = active_sim.socket_hazards();
                let vm = ViewmodelState {
                    camera,
                    weapon: curr.weapon,
                    spec: &weapon_spec,
                    move_speed,
                    grounded: curr.grounded,
                    time_sec,
                    hide_viewmodel: curr.active_frame_id.is_some() || in_menu_backdrop,
                };
                build_combat_visuals(
                    &mut state.dynamic_meshes,
                    &vm,
                    &dummies,
                    &pickups,
                    tracers,
                    &frames,
                    skip_frame_id,
                );
                let finale_snap = active_sim.finale_snapshot();
                let overloaded_frame_id = finale_snap
                    .filter(|f| f.core_overloaded)
                    .map(|f| f.prototype_frame_id);
                build_frame_visuals(
                    &mut state.frame_draws,
                    &mut state.dynamic_meshes.outlined_verts,
                    &mut state.dynamic_meshes.outlined_indices,
                    &frames,
                    &combats,
                    &debris,
                    &dropped_frame_weapons,
                    &hazards,
                    state.sim.frame_variants(),
                    skip_frame_id,
                    overloaded_frame_id,
                    time_sec,
                );
                if let Some(ref fin) = finale_snap
                    && let Some(beam) = fin.active_skyward_beam
                {
                    append_skyward_rail_beam(&mut state.dynamic_meshes, beam, time_sec);
                }
                let storm_flagship_factor =
                    finale_snap.map_or(0.0, |f| f.storm_flagship_factor);
                let mut skirmish_snap = active_sim.skirmish_snapshot();
                if let Some(c_core) = state.net_runtime.as_ref().and_then(GameNetRuntime::client_core)
                    && let Some(net_snap) = &c_core.latest_snapshot
                {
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
                    append_infantry_bots(&mut state.dynamic_meshes, &net_inf);
                } else if let Some(ref sk) = skirmish_snap {
                    append_infantry_bots(&mut state.dynamic_meshes, &sk.infantry);
                }
                let (remote_pilots, net_hud_badge, net_disconnect_reason) = state
                    .net_runtime
                    .as_ref()
                    .map_or((Vec::new(), None, None), GameNetRuntime::hud_state);
                if !remote_pilots.is_empty() {
                    append_remote_pilots(&mut state.dynamic_meshes, &remote_pilots);
                }
                if let Some(reason) = net_disconnect_reason.clone() {
                    leave_multiplayer_to_title(
                        state,
                        &self.paths,
                        Some(format!("DISCONNECTED — {reason}")),
                    );
                    return;
                }
                state.renderer.upload_dynamic_meshes(
                    &state.dynamic_meshes.outlined_verts,
                    &state.dynamic_meshes.outlined_indices,
                    &state.dynamic_meshes.tracer_verts,
                    &state.dynamic_meshes.tracer_indices,
                );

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
                    && at.elapsed().as_secs_f32() > bark.duration_sec.max(2.6)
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
                let mut mp_modal_action = MultiplayerModalAction::None;
                let mut lobby_action = StagingLobbyAction::None;
                let mut pause_action = PauseAction::None;
                let mut match_ended_action = MatchEndedAction::None;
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
                let egui_output = state.egui_ctx.run_ui(raw_input, |ui| {
                    match state.screen {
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
                        cursor_captured: state.cursor_captured,
                        view_proj,
                        grapple_hint,
                        time_sec,
                        frame_tuning: state.sim.frame_tuning(),
                    };
                    draw_pilot_hud(ui, &params);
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
                                .anchor(egui::Align2::CENTER_TOP, [0.0, 48.0])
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
                        egui::Area::new(egui::Id::unique("skirmish_tickets"))
                            .anchor(egui::Align2::CENTER_TOP, [0.0, 12.0])
                            .show(ui.ctx(), |ui| {
                                let zones_text: String = sk
                                    .zones
                                    .iter()
                                    .map(|z| {
                                        let tag = match z.owner {
                                            Some(Faction::ContinentalMilitia) => "M",
                                            Some(Faction::OrbitalCrown) => "C",
                                            None => "-",
                                        };
                                        format!("[{}:{tag}]", z.id.label())
                                    })
                                    .collect::<Vec<_>>()
                                    .join(" ");
                                egui::Frame::new()
                                    .fill(egui::Color32::from_rgba_unmultiplied(18, 20, 26, 195))
                                    .corner_radius(4.0)
                                    .inner_margin(egui::Margin::symmetric(12, 4))
                                    .show(ui, |ui| {
                                        ui.label(format!(
                                            "MIL {:.0}  |  {zones_text}  |  CRN {:.0}   [TAB] MAP",
                                            sk.militia_tickets, sk.crown_tickets
                                        ));
                                    });
                            });
                        if state.tactical_map_open {
                            let res = tactical_map::draw_tactical_map(
                                ui.ctx(),
                                sk,
                                curr.position,
                                &frames,
                                pip_tex,
                                state.pip_focus,
                            );
                            pending_tactical_cmds = res.commands;
                            new_pip_focus = res.pip_focus;
                            close_map = res.close_requested;
                        }
                    }
                    if state.game_mode == GameMode::SoloStory
                        && let Some(ref camp) = state.story_campaign
                    {
                        story_res = story_ui::draw_story_hud(ui.ctx(), camp);
                    }
                    if let Some(af) = active_frame
                        && af.kind == FrameModelKind::Prototype
                    {
                        let od = af.overdrive;
                        let label = if od.is_active() {
                            format!("OVERDRIVE ACTIVE ({:.1}s)", od.active_remaining)
                        } else if od.cooldown_remaining > 0.0 {
                            format!("OVERDRIVE VENTING ({:.1}s)", od.cooldown_remaining)
                        } else {
                            "OVERDRIVE READY [Z]".to_string()
                        };
                        egui::Area::new(egui::Id::unique("overdrive_gauge"))
                            .anchor(egui::Align2::CENTER_BOTTOM, [0.0, -86.0])
                            .show(ui.ctx(), |ui| {
                                ui.add(
                                    egui::ProgressBar::new(od.heat)
                                        .desired_width(220.0)
                                        .text(label),
                                );
                            });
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
                    if let Some(msg) = toast_text.as_deref() {
                        menu_ui::draw_toast(ui.ctx(), msg);
                    }
                });
                match title_action {
                    TitleAction::None => {}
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
                    camera,
                    time_sec,
                    frame_draws: &state.frame_draws,
                    cockpit_overlay,
                    storm_flagship_factor,
                    egui_output,
                    egui_ctx: &state.egui_ctx,
                    pixels_per_point: ppp,
                }) {
                    FrameStatus::Rendered => {
                        state.frames_rendered += 1;
                        if let Some(target) = self.smoke_test_frames
                            && state.frames_rendered >= target
                        {
                            println!(
                                "SMOKE_TEST_OK adapter=\"{}\" frames={}",
                                state.renderer.adapter_label(),
                                state.frames_rendered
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

fn build_pilot_input(state: &AppState) -> PilotInput {
    let mut move_forward = 0.0;
    let mut move_right = 0.0;
    if state.keys.contains(&KeyCode::KeyW) {
        move_forward += 1.0;
    }
    if state.keys.contains(&KeyCode::KeyS) {
        move_forward -= 1.0;
    }
    if state.keys.contains(&KeyCode::KeyD) {
        move_right += 1.0;
    }
    if state.keys.contains(&KeyCode::KeyA) {
        move_right -= 1.0;
    }
    PilotInput {
        move_forward,
        move_right,
        sprint: state.keys.contains(&KeyCode::ShiftLeft)
            || state.keys.contains(&KeyCode::ShiftRight),
        jump: state.jump_queued,
        crouch: state.keys.contains(&KeyCode::ControlLeft)
            || state.keys.contains(&KeyCode::ControlRight)
            || state.keys.contains(&KeyCode::KeyC),
        grapple: state.grapple_queued,
        fire: state.fire_held && state.cursor_captured,
        reload: state.reload_queued,
        interact: state.interact_queued,
        eject: state.eject_queued,
        toggle_camera: state.toggle_camera_queued,
        extract_core: state.extract_core_queued,
        shield_block: (state.sim.active_frame().is_some()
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
            && (state.rmb_held
                || state.keys.contains(&KeyCode::ControlLeft)
                || state.keys.contains(&KeyCode::ControlRight)
                || state.keys.contains(&KeyCode::KeyC)),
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
    if changed.toon_shader {
        match state.renderer.reload_toon_shader(&paths.toon_shader) {
            Ok(()) => {
                succeeded.toon_shader = true;
                reloaded.push("toon_outline.wgsl");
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
    if changed.courtyard_scene {
        match SectorScene::load_glb(&paths.courtyard_scene) {
            Ok(scene) => {
                state.renderer.upload_scene(&scene);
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

struct HudParams<'a> {
    snap: PilotSnapshot,
    weapon_spec: &'a WeaponSpec,
    nearby_pickup: Option<&'a DroppedWeaponSnapshot>,
    active_frame: Option<&'a FrameSnapshot>,
    active_combat: Option<&'a FrameCombatSnapshot>,
    nearby_frame: Option<&'a FrameSnapshot>,
    nearby_frame_weapon: Option<&'a DroppedFrameWeaponSnapshot>,
    nearby_debris: Option<&'a SeveredLimbDebrisSnapshot>,
    knox: &'a KnoxSnapshot,
    active_bark: Option<&'a KnoxBarkEvent>,
    hit_marker: bool,
    kill_marker: bool,
    fps: f32,
    cursor_captured: bool,
    view_proj: Mat4,
    grapple_hint: Option<Vec3>,
    time_sec: f32,
    frame_tuning: &'a FrameTuning,
}

fn project_world_to_screen(view_proj: Mat4, world: Vec3, rect: egui::Rect) -> Option<egui::Pos2> {
    let clip = view_proj * Vec4::new(world.x, world.y, world.z, 1.0);
    if clip.w <= 0.1 {
        return None;
    }
    let ndc = clip.truncate() / clip.w;
    if ndc.z < 0.0 || ndc.z > 1.0 {
        return None;
    }
    let sx = rect.left() + (ndc.x * 0.5 + 0.5) * rect.width();
    let sy = rect.top() + (1.0 - (ndc.y * 0.5 + 0.5)) * rect.height();
    Some(egui::pos2(sx, sy))
}

fn draw_pilot_hud(ui: &mut egui::Ui, params: &HudParams<'_>) {
    let ctx = ui.ctx().clone();
    let snap = params.snap;
    let speed = (snap.velocity.x * snap.velocity.x + snap.velocity.z * snap.velocity.z).sqrt();
    let heading_deg = (-snap.yaw.to_degrees()).rem_euclid(360.0);
    let cardinal = match ((heading_deg + 22.5) / 45.0) as u32 % 8 {
        0 => "N",
        1 => "NE",
        2 => "E",
        3 => "SE",
        4 => "S",
        5 => "SW",
        6 => "W",
        _ => "NW",
    };

    let state_label = match snap.traversal {
        TraversalState::Grounded if snap.sprinting => "SPRINT",
        TraversalState::Grounded => "GROUND",
        TraversalState::Sliding => "SLIDE",
        TraversalState::WallRunning { .. } => "WALL-RUN",
        TraversalState::Mantling => "MANTLE",
        TraversalState::Grappling { .. } => "GRAPPLE",
        TraversalState::Airborne => "AIR",
    };

    // Minimal Pilot crosshair + projected grapple reticle/tether (subtle jitter if Head optics degraded).
    let rect = ctx.content_rect();
    let jitter = if params.active_combat.is_some_and(|c| c.optics_comms_degraded) {
        egui::vec2(
            (params.time_sec * 37.0).sin() * 3.5,
            (params.time_sec * 29.0).cos() * 2.5,
        )
    } else {
        egui::Vec2::ZERO
    };
    let center = rect.center() + jitter;
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::unique("crosshair"),
    ));
    let stroke = egui::Stroke::new(1.6, egui::Color32::from_rgba_unmultiplied(245, 224, 178, 220));
    painter.line_segment([center + egui::vec2(-8.0, 0.0), center + egui::vec2(-3.0, 0.0)], stroke);
    painter.line_segment([center + egui::vec2(3.0, 0.0), center + egui::vec2(8.0, 0.0)], stroke);
    painter.line_segment([center + egui::vec2(0.0, -8.0), center + egui::vec2(0.0, -3.0)], stroke);
    painter.line_segment([center + egui::vec2(0.0, 3.0), center + egui::vec2(0.0, 8.0)], stroke);
    if params.hit_marker || params.kill_marker {
        let hm_col = if params.kill_marker {
            egui::Color32::from_rgb(245, 72, 62)
        } else {
            egui::Color32::from_rgb(255, 240, 200)
        };
        let hm = egui::Stroke::new(2.0, hm_col);
        for (dx, dy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
            painter.line_segment(
                [
                    center + egui::vec2(dx * 5.0, dy * 5.0),
                    center + egui::vec2(dx * 11.0, dy * 11.0),
                ],
                hm,
            );
        }
    }

    let amber = egui::Color32::from_rgb(245, 198, 92);
    if let Some(target) = snap.grapple_target {
        if let Some(screen) = project_world_to_screen(params.view_proj, target, rect) {
            let wrist = egui::pos2(rect.right() - 120.0, rect.bottom() - 40.0);
            painter.line_segment([wrist, screen], egui::Stroke::new(2.6, amber));
            painter.circle_filled(screen, 5.0, amber);
        }
    } else if let Some(hint) = params.grapple_hint
        && let Some(screen) = project_world_to_screen(params.view_proj, hint, rect)
    {
        let r = 10.0;
        let pts = vec![
            screen + egui::vec2(0.0, -r),
            screen + egui::vec2(r, 0.0),
            screen + egui::vec2(0.0, r),
            screen + egui::vec2(-r, 0.0),
        ];
        painter.add(egui::Shape::closed_line(pts, egui::Stroke::new(1.8, amber)));
        painter.text(
            screen + egui::vec2(0.0, 14.0),
            egui::Align2::CENTER_TOP,
            "[F/RMB] GRAPPLE",
            egui::FontId::proportional(11.0),
            amber,
        );
    }

    // Top-center compass readout.
    egui::Area::new(egui::Id::unique("compass"))
        .anchor(egui::Align2::CENTER_TOP, [0.0, 14.0])
        .show(&ctx, |ui| {
            egui::Frame::new()
                .fill(egui::Color32::from_rgba_unmultiplied(20, 18, 24, 165))
                .corner_radius(4.0)
                .inner_margin(egui::Margin::symmetric(12, 4))
                .show(ui, |ui| {
                    ui.colored_label(
                        egui::Color32::from_rgb(240, 212, 148),
                        format!("HEADING {heading_deg:03.0}° {cardinal}   ·   CROWN RING NORTH"),
                    );
                });
        });

    // Top-left Pilot telemetry.
    egui::Area::new(egui::Id::unique("telemetry"))
        .anchor(egui::Align2::LEFT_TOP, [14.0, 14.0])
        .show(&ctx, |ui| {
            egui::Frame::new()
                .fill(egui::Color32::from_rgba_unmultiplied(20, 18, 24, 165))
                .corner_radius(4.0)
                .inner_margin(egui::Margin::symmetric(10, 8))
                .show(ui, |ui| {
                    if let Some(frame) = params.active_frame {
                        let mode_label = match snap.camera_mode {
                            CameraMode::ThirdPersonChase => "3P CHASE",
                            CameraMode::FirstPersonCockpit => "1P COCKPIT",
                        };
                        ui.colored_label(
                            egui::Color32::from_rgb(245, 210, 128),
                            egui::RichText::new(format!(
                                "FRAME // {} [{}]",
                                frame.kind.display_name(),
                                mode_label
                            ))
                            .strong(),
                        );
                        ui.label(format!(
                            "SPD {:4.1} m/s  |  {:4.0} FPS",
                            speed, params.fps
                        ));
                        ui.label(format!(
                            "DASH {}  |  HOP {}",
                            if frame.dash_cooldown <= 0.0 {
                                "READY"
                            } else {
                                "CD"
                            },
                            if frame.hop_cooldown <= 0.0 {
                                "READY"
                            } else {
                                "CD"
                            }
                        ));
                        let core_ratio = (1.0 - frame.hull_damage_ratio).clamp(0.0, 1.0);
                        ui.add(
                            egui::ProgressBar::new(core_ratio)
                                .desired_width(185.0)
                                .fill(if frame.critical_eject_warning {
                                    egui::Color32::from_rgb(220, 48, 42)
                                } else {
                                    egui::Color32::from_rgb(224, 168, 62)
                                })
                                .text(format!("CORE {:.0}/{:.0}", frame.hull, frame.max_hull)),
                        );
                        if let Some(combat) = params.active_combat {
                            let fmt_limb = |label: &str, sock: LimbSocket| {
                                let l = combat.limb(sock);
                                if l.severed {
                                    format!("{label} LOST")
                                } else {
                                    format!("{label} {:3.0}% [{}]", l.ratio() * 100.0, l.origin_kind.short_tag())
                                }
                            };
                            ui.label(
                                egui::RichText::new(format!(
                                    "{}  |  {}",
                                    fmt_limb("HEAD", LimbSocket::Head),
                                    if combat.has_offhand_shield {
                                        if combat.shield_raised { "SHLD UP" } else { "SHLD RDY" }
                                    } else {
                                        "SHLD LOST"
                                    }
                                ))
                                .size(11.0),
                            );
                            ui.label(
                                egui::RichText::new(format!(
                                    "{}  |  {}",
                                    fmt_limb("L-PLDR", LimbSocket::LeftPauldron),
                                    fmt_limb("R-PLDR", LimbSocket::RightPauldron)
                                ))
                                .size(11.0),
                            );
                            ui.label(
                                egui::RichText::new(format!(
                                    "{}  |  {}",
                                    fmt_limb("L-ARM", LimbSocket::LeftArm),
                                    fmt_limb("R-ARM", LimbSocket::RightArm)
                                ))
                                .size(11.0),
                            );
                        }
                    } else {
                        ui.colored_label(
                            egui::Color32::from_rgb(245, 224, 178),
                            egui::RichText::new("PILOT // COLONIAL COURTYARD").strong(),
                        );
                        ui.label(format!(
                            "SPD {:4.1} m/s  |  {}  |  {:4.0} FPS",
                            speed, state_label, params.fps
                        ));
                        ui.label(format!(
                            "DBL-JMP {}  |  SLIDE {}  |  CORE {}",
                            if snap.double_jump_available {
                                "READY"
                            } else {
                                "SPENT"
                            },
                            if snap.slide_ready { "READY" } else { "CD" },
                            if snap.has_lantern_core {
                                "CARRIED"
                            } else {
                                "DOCKED"
                            }
                        ));
                        ui.label(format!(
                            "POS ({:+.1}, {:+.1}, {:+.1})",
                            snap.position.x, snap.position.y, snap.position.z
                        ));
                    }
                });
        });

    if let Some(frame) = params.active_frame
        && frame.critical_eject_warning
    {
        egui::Area::new(egui::Id::unique("critical_eject_banner"))
            .anchor(egui::Align2::CENTER_TOP, [0.0, 56.0])
            .show(&ctx, |ui| {
                egui::Frame::new()
                    .fill(egui::Color32::from_rgba_unmultiplied(120, 18, 16, 225))
                    .stroke(egui::Stroke::new(1.5, egui::Color32::from_rgb(255, 110, 88)))
                    .corner_radius(4.0)
                    .inner_margin(egui::Margin::symmetric(16, 6))
                    .show(ui, |ui| {
                        ui.colored_label(
                            egui::Color32::from_rgb(255, 232, 220),
                            egui::RichText::new("⚠ REACTOR CRITICAL — PRESS [X] TO EJECT").strong(),
                        );
                    });
            });
    }

    if params.active_combat.is_some_and(|c| c.optics_comms_degraded) {
        egui::Area::new(egui::Id::unique("optics_degraded_banner"))
            .anchor(egui::Align2::CENTER_TOP, [0.0, 92.0])
            .show(&ctx, |ui| {
                egui::Frame::new()
                    .fill(egui::Color32::from_rgba_unmultiplied(92, 54, 16, 215))
                    .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(245, 178, 72)))
                    .corner_radius(4.0)
                    .inner_margin(egui::Margin::symmetric(12, 4))
                    .show(ui, |ui| {
                        ui.colored_label(
                            egui::Color32::from_rgb(255, 226, 170),
                            "HEAD LOST — OPTICS / COMMS DEGRADED",
                        );
                    });
            });
    }

    // Top-right Knox Lantern Core comms portrait & posture order card.
    egui::Area::new(egui::Id::unique("knox_comms_card"))
        .anchor(egui::Align2::RIGHT_TOP, [-14.0, 14.0])
        .show(&ctx, |ui| {
            let speaking = params.active_bark.is_some();
            let frame_stroke = if speaking {
                egui::Color32::from_rgb(245, 198, 92)
            } else {
                egui::Color32::from_rgb(138, 112, 68)
            };
            egui::Frame::new()
                .fill(egui::Color32::from_rgba_unmultiplied(18, 18, 22, 195))
                .stroke(egui::Stroke::new(1.2, frame_stroke))
                .corner_radius(4.0)
                .inner_margin(egui::Margin::symmetric(10, 8))
                .show(ui, |ui| {
                    ui.set_max_width(290.0);
                    ui.horizontal(|ui| {
                        let (port_rect, _) =
                            ui.allocate_exact_size(egui::vec2(48.0, 48.0), egui::Sense::hover());
                        let p = ui.painter();
                        let c = port_rect.center();
                        // Brass-lantern octagonal housing + glowing amber Lantern Core lens.
                        p.rect_filled(
                            port_rect,
                            4.0,
                            egui::Color32::from_rgb(28, 24, 22),
                        );
                        p.rect_stroke(
                            port_rect.shrink(3.0),
                            6.0,
                            egui::Stroke::new(2.0, egui::Color32::from_rgb(198, 152, 74)),
                            egui::StrokeKind::Inside,
                        );
                        let pulse = if speaking {
                            0.78 + 0.22 * (params.time_sec * 18.0).sin().abs()
                        } else {
                            0.65
                        };
                        let lens = egui::Color32::from_rgb(
                            (255.0 * pulse) as u8,
                            (186.0 * pulse) as u8,
                            (58.0 * pulse) as u8,
                        );
                        p.circle_filled(c, 11.0, lens);
                        p.circle_stroke(
                            c,
                            13.0,
                            egui::Stroke::new(1.2, egui::Color32::from_rgb(245, 222, 158)),
                        );
                        if speaking {
                            for i in -2..=2 {
                                let h = 4.0
                                    + ((params.time_sec * 19.0 + i as f32 * 1.4).sin().abs()) * 9.0;
                                let x = c.x + i as f32 * 5.0;
                                p.line_segment(
                                    [egui::pos2(x, c.y + 18.0), egui::pos2(x, c.y + 18.0 - h)],
                                    egui::Stroke::new(2.0, egui::Color32::from_rgb(255, 214, 118)),
                                );
                            }
                        }
                        ui.vertical(|ui| {
                            let mode_txt = match params.knox.state {
                                KnoxCoreState::CarriedByPilot { .. } => "ON HARNESS",
                                KnoxCoreState::PilotedByPlayer { .. } => "CO-PILOT LINK",
                                KnoxCoreState::AutonomousFrame { posture, .. } => {
                                    if params.knox.embark_ready {
                                        "READY TO EMBARK"
                                    } else {
                                        posture.label()
                                    }
                                }
                            };
                            ui.colored_label(
                                egui::Color32::from_rgb(245, 212, 132),
                                egui::RichText::new(format!("KNOX // {mode_txt}")).strong(),
                            );
                            if let Some(bark) = params.active_bark {
                                ui.colored_label(
                                    egui::Color32::from_rgb(240, 232, 214),
                                    egui::RichText::new(format!("\"{}\"", bark.subtitle)).size(11.5),
                                );
                            } else {
                                ui.colored_label(
                                    egui::Color32::from_rgb(184, 178, 166),
                                    egui::RichText::new(
                                        "[Q] Cycle · [1]FLW [2]GRD [3]SUP [4]HLD [5]EMB",
                                    )
                                    .size(10.5),
                                );
                            }
                        });
                    });
                });
        });

    // Bottom-right Weapon & Ammo card.
    egui::Area::new(egui::Id::unique("weapon_hud"))
        .anchor(egui::Align2::RIGHT_BOTTOM, [-14.0, -14.0])
        .show(&ctx, |ui| {
            egui::Frame::new()
                .fill(egui::Color32::from_rgba_unmultiplied(20, 18, 24, 185))
                .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(176, 140, 74)))
                .corner_radius(4.0)
                .inner_margin(egui::Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    if let Some(combat) = params.active_combat {
                        let wpn_label = combat
                            .primary_weapon
                            .map(|w| params.frame_tuning.weapon_spec(w).display_name)
                            .unwrap_or_else(|| "PRIMARY OFFLINE".to_string());
                        ui.colored_label(
                            if combat.primary_weapon.is_some() {
                                egui::Color32::from_rgb(245, 224, 178)
                            } else {
                                egui::Color32::from_rgb(242, 88, 74)
                            },
                            egui::RichText::new(wpn_label).strong(),
                        );
                        let ready = combat.primary_weapon.is_some() && snap.weapon.fire_cooldown <= 0.0;
                        let status = if combat.primary_weapon.is_none() {
                            "GRAFT R-ARM"
                        } else if ready {
                            "READY"
                        } else {
                            "CYCLING"
                        };
                        ui.colored_label(
                            if ready {
                                egui::Color32::from_rgb(252, 246, 232)
                            } else {
                                egui::Color32::from_rgb(232, 170, 74)
                            },
                            egui::RichText::new(status).size(20.0).strong(),
                        );
                    } else {
                        ui.colored_label(
                            egui::Color32::from_rgb(245, 224, 178),
                            egui::RichText::new(&params.weapon_spec.display_name).strong(),
                        );
                        let ammo_color = if snap.weapon.ammo_in_mag == 0 {
                            egui::Color32::from_rgb(242, 88, 74)
                        } else {
                            egui::Color32::from_rgb(252, 246, 232)
                        };
                        ui.horizontal(|ui| {
                            ui.colored_label(
                                ammo_color,
                                egui::RichText::new(format!("{:02}", snap.weapon.ammo_in_mag))
                                    .size(22.0)
                                    .strong(),
                            );
                            ui.label(
                                egui::RichText::new(format!("/ {:03}", snap.weapon.reserve_ammo))
                                    .size(15.0)
                                    .color(egui::Color32::from_rgb(198, 192, 178)),
                            );
                        });
                        if snap.weapon.reload_remaining > 0.0 {
                            let dur = params.weapon_spec.reload_duration.max(0.01);
                            let progress =
                                (1.0 - snap.weapon.reload_remaining / dur).clamp(0.0, 1.0);
                            ui.add(
                                egui::ProgressBar::new(progress)
                                    .desired_width(140.0)
                                    .text("RELOADING"),
                            );
                        }
                    }
                });
        });

    if let Some(pickup) = params.nearby_pickup {
        egui::Area::new(egui::Id::unique("pickup_prompt"))
            .anchor(egui::Align2::CENTER_BOTTOM, [0.0, -86.0])
            .show(&ctx, |ui| {
                egui::Frame::new()
                    .fill(egui::Color32::from_rgba_unmultiplied(28, 22, 18, 215))
                    .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(232, 190, 104)))
                    .corner_radius(4.0)
                    .inner_margin(egui::Margin::symmetric(12, 6))
                    .show(ui, |ui| {
                        ui.colored_label(
                            egui::Color32::from_rgb(252, 232, 180),
                            format!(
                                "[E] SWAP FOR {} ({}/{})",
                                pickup.display_name, pickup.ammo_in_mag, pickup.reserve_ammo
                            ),
                        );
                    });
            });
    } else if let Some(combat) = params.active_combat
        && let Some(graft) = combat.active_graft
    {
        egui::Area::new(egui::Id::unique("graft_progress"))
            .anchor(egui::Align2::CENTER_BOTTOM, [0.0, -86.0])
            .show(&ctx, |ui| {
                egui::Frame::new()
                    .fill(egui::Color32::from_rgba_unmultiplied(16, 28, 36, 225))
                    .stroke(egui::Stroke::new(1.5, egui::Color32::from_rgb(92, 220, 248)))
                    .corner_radius(4.0)
                    .inner_margin(egui::Margin::symmetric(14, 8))
                    .show(ui, |ui| {
                        ui.colored_label(
                            egui::Color32::from_rgb(185, 244, 255),
                            format!(
                                "FIELD GRAFTING {} ARM...",
                                graft.origin_kind.display_name()
                            ),
                        );
                        ui.add(
                            egui::ProgressBar::new(graft.progress())
                                .desired_width(220.0)
                                .fill(egui::Color32::from_rgb(80, 212, 242)),
                        );
                    });
            });
    } else if let Some(debris) = params.nearby_debris
        && let Some(combat) = params.active_combat
        && let Some(side) = debris.salvageable_arm
    {
        let sock = side.socket();
        let prompt = if combat.limb(sock).is_intact_full() {
            format!(
                "FIELD GRAFT BLOCKED — {} ARM INTACT",
                match side {
                    ArmSide::Left => "LEFT",
                    ArmSide::Right => "RIGHT",
                }
            )
        } else {
            format!(
                "HOLD [H] FIELD GRAFT {} ARM ({:.0} ARMOR)",
                debris.origin_kind.display_name(),
                debris.remaining_armor
            )
        };
        egui::Area::new(egui::Id::unique("debris_prompt"))
            .anchor(egui::Align2::CENTER_BOTTOM, [0.0, -86.0])
            .show(&ctx, |ui| {
                egui::Frame::new()
                    .fill(egui::Color32::from_rgba_unmultiplied(22, 28, 34, 220))
                    .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(92, 210, 240)))
                    .corner_radius(4.0)
                    .inner_margin(egui::Margin::symmetric(12, 6))
                    .show(ui, |ui| {
                        ui.colored_label(egui::Color32::from_rgb(212, 242, 255), prompt);
                    });
            });
    } else if let Some(wpn) = params.nearby_frame_weapon
        && params.active_combat.is_some_and(|c| !c.limb(LimbSocket::RightArm).severed)
    {
        egui::Area::new(egui::Id::unique("frame_weapon_prompt"))
            .anchor(egui::Align2::CENTER_BOTTOM, [0.0, -86.0])
            .show(&ctx, |ui| {
                egui::Frame::new()
                    .fill(egui::Color32::from_rgba_unmultiplied(28, 22, 18, 215))
                    .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(232, 190, 104)))
                    .corner_radius(4.0)
                    .inner_margin(egui::Margin::symmetric(12, 6))
                    .show(ui, |ui| {
                        ui.colored_label(
                            egui::Color32::from_rgb(252, 232, 180),
                            format!(
                                "[E] PICK UP {}",
                                params.frame_tuning.weapon_spec(wpn.kind).display_name
                            ),
                        );
                    });
            });
    } else if let Some(frame) = params.nearby_frame {
        let prompt = match frame.power {
            ChassisPowerState::Inert if snap.has_lantern_core => {
                format!("[E] SLOT LANTERN CORE & EMBARK {}", frame.kind.display_name())
            }
            ChassisPowerState::Inert => {
                format!("{} INERT — LANTERN CORE REQUIRED", frame.kind.display_name())
            }
            ChassisPowerState::Powered { .. } if !snap.has_lantern_core => {
                format!(
                    "[E] EMBARK {}   ·   [G] EXTRACT LANTERN CORE",
                    frame.kind.display_name()
                )
            }
            ChassisPowerState::Powered { .. } => {
                format!("[E] EMBARK {}", frame.kind.display_name())
            }
        };
        egui::Area::new(egui::Id::unique("frame_prompt"))
            .anchor(egui::Align2::CENTER_BOTTOM, [0.0, -86.0])
            .show(&ctx, |ui| {
                egui::Frame::new()
                    .fill(egui::Color32::from_rgba_unmultiplied(22, 24, 30, 220))
                    .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(232, 190, 104)))
                    .corner_radius(4.0)
                    .inner_margin(egui::Margin::symmetric(12, 6))
                    .show(ui, |ui| {
                        ui.colored_label(egui::Color32::from_rgb(252, 232, 180), prompt);
                    });
            });
    }

    // Bottom-left compact control hint.
    egui::Area::new(egui::Id::unique("controls"))
        .anchor(egui::Align2::LEFT_BOTTOM, [14.0, -14.0])
        .show(&ctx, |ui| {
            let prompt = if params.active_frame.is_some() {
                if cfg!(debug_assertions) {
                    "WASD Walk · Shift Dash · Space Hop · LMB Fire · RMB/Ctrl Shield · E Pickup · H Graft · J Jettison · V Cam · X Eject · K/L/O Dmg (Dbg)"
                } else {
                    "WASD Walk · Shift Dash · Space Hop · LMB Fire · RMB/Ctrl Shield · E Pickup · H Graft · J Jettison · V Cam · X Eject · F5 Assets"
                }
            } else if params.cursor_captured {
                "WASD Move  ·  LMB Fire  ·  R Reload  ·  E Swap/Embark  ·  G Extract Core  ·  Space Jump  ·  Ctrl/C Slide  ·  F/RMB Grapple  ·  F5 Assets"
            } else {
                "Click to lock  ·  E Swap/Embark  ·  G Extract Core  ·  V Cam  ·  X Eject  ·  Backspace Respawn  ·  F5 Assets"
            };
            egui::Frame::new()
                .fill(egui::Color32::from_rgba_unmultiplied(20, 18, 24, 150))
                .corner_radius(4.0)
                .inner_margin(egui::Margin::symmetric(10, 5))
                .show(ui, |ui| {
                    ui.colored_label(egui::Color32::from_rgb(218, 212, 198), prompt);
                });
        });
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
    let (scene_path, nav_paths) = paths.sector_paths(next_sector);
    let scene = SectorScene::load_glb(scene_path).map_err(|e| e.to_string())?;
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
    let active_profile = story_profile.unwrap_or(&state.hangar_profile);
    apply_active_loadout(&mut sim, active_profile);
    if story_profile.is_some() {
        sim.set_story_irreplaceable_frame(sim.frames().first().map(|f| f.id));
    }
    configure_sector_mode(&mut sim, next_sector, &scene);
    state.renderer.upload_scene(&scene);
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
    event_loop.run_app(&mut app)?;

    if let Some(err) = app.init_error {
        return Err(err.into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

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
