use std::sync::{Arc, Mutex};
use std::time::Duration;

use orbital_rebellion_engine::{
    ClientConnectionState, ClientSessionCore, HeadlessSimulation, HostSessionCore,
    MAX_HUMAN_PLAYERS, NetInputFrame, PlayerId, RoomCode, SectorScene, SkirmishConfig,
    default_pilot_display_name,
};
use renet_steam::{AccessPermission, SteamClientTransport, SteamServerConfig, SteamServerTransport};
use steamworks::{
    CallbackHandle, Client as SteamClient, FriendFlags, FriendState,
    GameRichPresenceJoinRequested, SteamId,
};

pub const STEAM_OFFLINE_MESSAGE: &str = "Steam offline — use Room Code / Local UDP";

/// Snapshot of a Steam friend shown in the Multiplayer Skirmish modal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SteamFriendEntry {
    pub steam_id: u64,
    pub name: String,
    pub online: bool,
    pub in_game: bool,
    /// Validated Room Code string read from the friend's Rich Presence `"connect"` key, if any.
    pub join_connect: Option<String>,
}

/// Single shared lazy Steam session owned by `AppState`.
///
/// Initializes `SteamClient::init_app` at most once (only when the user opens Multiplayer
/// Skirmish, triggers a Steam action, or passes `--net-steam-*` / `+connect`). When Steam is
/// unavailable, the offline notice is cached without tight per-frame retries.
pub struct SharedSteamSession {
    app_id: u32,
    _join_callback: Option<CallbackHandle>,
    client: Option<SteamClient>,
    init_attempted: bool,
    offline_reason: Option<String>,
    pending_join_connect: Arc<Mutex<Option<String>>>,
    rich_presence_active: bool,
}

impl SharedSteamSession {
    /// Creates an uninitialized lazy session without contacting Steam.
    pub fn new(app_id: u32) -> Self {
        Self {
            app_id,
            _join_callback: None,
            client: None,
            init_attempted: false,
            offline_reason: None,
            pending_join_connect: Arc::new(Mutex::new(None)),
            rich_presence_active: false,
        }
    }

    pub fn is_online(&self) -> bool {
        self.client.is_some()
    }

    pub fn offline_reason(&self) -> Option<&str> {
        self.offline_reason.as_deref()
    }

    /// Initializes Steam once if not yet attempted; returns the cached error on subsequent calls.
    pub fn ensure_initialized(&mut self) -> Result<SteamClient, String> {
        if let Some(c) = &self.client {
            return Ok(c.clone());
        }
        if self.init_attempted {
            return Err(self
                .offline_reason
                .clone()
                .unwrap_or_else(|| STEAM_OFFLINE_MESSAGE.to_string()));
        }
        self.try_init()
    }

    /// Manual user-triggered retry after Steam was offline on a previous attempt.
    pub fn retry_init(&mut self) -> Result<SteamClient, String> {
        if let Some(c) = &self.client {
            return Ok(c.clone());
        }
        self.try_init()
    }

    fn try_init(&mut self) -> Result<SteamClient, String> {
        self.init_attempted = true;
        match SteamClient::init_app(self.app_id) {
            Ok(steam) => {
                steam.networking_utils().init_relay_network_access();
                let slot = Arc::clone(&self.pending_join_connect);
                let handle =
                    steam.register_callback(move |ev: GameRichPresenceJoinRequested| {
                        let connect = ev.connect.trim();
                        if !connect.is_empty()
                            && let Ok(mut guard) = slot.lock()
                        {
                            *guard = Some(connect.to_string());
                        }
                    });
                self._join_callback = Some(handle);
                self.offline_reason = None;
                self.client = Some(steam.clone());
                Ok(steam)
            }
            Err(err) => {
                eprintln!("[steam] init_app({}) unavailable: {err}", self.app_id);
                let msg = STEAM_OFFLINE_MESSAGE.to_string();
                self.offline_reason = Some(msg.clone());
                Err(msg)
            }
        }
    }

    /// Returns the local Steam persona name when online, or `"Host"` when offline or empty.
    pub fn local_display_name(&self) -> String {
        self.client
            .as_ref()
            .map(|c| {
                let name = c.friends().name();
                if name.trim().is_empty() {
                    default_pilot_display_name(PlayerId(1))
                } else {
                    name
                }
            })
            .unwrap_or_else(|| default_pilot_display_name(PlayerId(1)))
    }

    /// Returns the local Steam user's 64-bit Steam ID when online.
    pub fn local_steam_id(&self) -> Option<u64> {
        self.client.as_ref().map(|c| c.user().steam_id().raw())
    }

    /// Queries the immediate Steam Friends list, sorting joinable and online friends first.
    pub fn friends_snapshot(&self) -> Vec<SteamFriendEntry> {
        let Some(steam) = &self.client else {
            return Vec::new();
        };
        let mut entries: Vec<SteamFriendEntry> = steam
            .friends()
            .get_friends(FriendFlags::IMMEDIATE)
            .into_iter()
            .map(|friend| {
                let state = friend.state();
                let online = !matches!(state, FriendState::Offline | FriendState::Invisible);
                let in_game = friend
                    .game_played()
                    .is_some_and(|game| game.game.app_id().0 == self.app_id);
                let join_connect = if in_game {
                    friend
                        .rich_presence("connect")
                        .map(|s| s.trim().to_string())
                        .filter(|s| matches!(RoomCode::parse(s), Ok(RoomCode::SteamP2P(_))))
                } else {
                    None
                };
                SteamFriendEntry {
                    steam_id: friend.id().raw(),
                    name: friend.name(),
                    online,
                    in_game,
                    join_connect,
                }
            })
            .collect();
        entries.sort_by(|a, b| {
            let rank = |e: &SteamFriendEntry| -> u8 {
                if e.join_connect.is_some() {
                    0
                } else if e.in_game {
                    1
                } else if e.online {
                    2
                } else {
                    3
                }
            };
            rank(a)
                .cmp(&rank(b))
                .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
        });
        entries
    }

    /// Advertises the host's Room Code in Steam Rich Presence so friends see a 1-click Join option.
    pub fn set_host_rich_presence(&mut self, room_code: &str) {
        if let Some(steam) = &self.client
            && !room_code.contains('\0')
        {
            let friends = steam.friends();
            friends.set_rich_presence("connect", Some(room_code));
            friends.set_rich_presence("status", Some("Hosting Concord Valley Skirmish"));
            self.rich_presence_active = true;
        }
    }

    /// Clears Steam Rich Presence metadata when leaving a session or shutting down.
    pub fn clear_rich_presence(&mut self) {
        if let Some(steam) = &self.client
            && self.rich_presence_active
        {
            steam.friends().clear_rich_presence();
            self.rich_presence_active = false;
        }
    }

    /// Sends a Steam game invite carrying `room_code` to the specified friend.
    pub fn invite_friend(&self, steam_id: u64, room_code: &str) -> Result<(), String> {
        let Some(steam) = &self.client else {
            return Err(STEAM_OFFLINE_MESSAGE.to_string());
        };
        if room_code.contains('\0') {
            return Err("Room Code contains invalid NUL byte".to_string());
        }
        let friend = steam.friends().get_friend(SteamId::from_raw(steam_id));
        friend.invite_user_to_game(room_code);
        Ok(())
    }

    /// Pumps Steam callbacks (when online) and returns any pending invite / Rich Presence join string.
    pub fn run_callbacks(&mut self) -> Option<String> {
        if let Some(steam) = &self.client {
            steam.run_callbacks();
        }
        self.take_pending_join()
    }

    /// Returns any queued `GameRichPresenceJoinRequested` connect string without re-pumping callbacks.
    pub fn take_pending_join(&mut self) -> Option<String> {
        self.pending_join_connect
            .lock()
            .ok()
            .and_then(|mut g| g.take())
    }
}

impl Drop for SharedSteamSession {
    fn drop(&mut self) {
        self.clear_rich_presence();
    }
}

/// Zero-port-forwarding Steam peer-to-peer relay host using the shared lazy `SteamClient`.
pub struct SteamRelayHost {
    steam: SteamClient,
    transport: SteamServerTransport,
    pub core: HostSessionCore,
}

impl SteamRelayHost {
    pub fn start(
        steam: SteamClient,
        max_clients: usize,
        scene: &SectorScene,
        sim: HeadlessSimulation,
        config: SkirmishConfig,
    ) -> Result<Self, String> {
        let core = HostSessionCore::new(scene, sim, config);
        let transport = SteamServerTransport::new(
            steam.clone(),
            SteamServerConfig {
                max_clients: max_clients.clamp(1, MAX_HUMAN_PLAYERS - 1),
                access_permission: AccessPermission::Public,
            },
        )
        .map_err(|e| format!("SteamServerTransport failed: {e}"))?;
        Ok(Self {
            steam,
            transport,
            core,
        })
    }

    pub fn host_steam_id(&self) -> u64 {
        self.steam.user().steam_id().raw()
    }

    pub fn step(&mut self, host_input: NetInputFrame, dt: f32) {
        let delta = Duration::from_secs_f32(dt.max(1e-4));
        self.steam.run_callbacks();
        self.core.server.update(delta);
        self.transport.update(&mut self.core.server);
        self.core.step_server(host_input, dt);
        self.transport.send_packets(&mut self.core.server);
    }

    pub fn shutdown_gracefully(&mut self, reason: impl Into<String>) {
        self.core.announce_closing(reason);
        self.transport.send_packets(&mut self.core.server);
        self.core.server.disconnect_all();
    }
}

/// Steam peer-to-peer relay client driving the shared `ClientSessionCore` protocol.
pub struct SteamRelayClient {
    steam: SteamClient,
    transport: SteamClientTransport,
    pub core: ClientSessionCore,
}

impl SteamRelayClient {
    pub fn join(steam: SteamClient, host_steam_id_raw: u64) -> Result<Self, String> {
        let core = ClientSessionCore::new();
        let host_id = SteamId::from_raw(host_steam_id_raw);
        let transport = SteamClientTransport::new(steam.clone(), &host_id)
            .map_err(|e| format!("SteamClientTransport failed: {e}"))?;
        Ok(Self {
            steam,
            transport,
            core,
        })
    }

    pub fn step(&mut self, input: NetInputFrame, dt: f32) {
        if matches!(self.core.state, ClientConnectionState::ReturnedToMenu { .. }) {
            return;
        }
        let delta = Duration::from_secs_f32(dt.max(1e-4));
        self.steam.run_callbacks();
        self.core.client.update(delta);
        self.transport.update(&mut self.core.client);
        self.core.step_client(input, dt);
        if let Err(err) = self.transport.send_packets(&mut self.core.client) {
            self.core.state = ClientConnectionState::ReturnedToMenu {
                reason: format!("Steam send_packets failed: {err}"),
            };
        }
    }

    /// Gracefully notifies the Steam Host immediately so lobby/match state cleans up promptly.
    pub fn disconnect(&mut self) {
        self.transport.disconnect();
        self.core.client.disconnect();
    }
}
