use std::time::Duration;

use orbital_rebellion_engine::{
    ClientConnectionState, ClientSessionCore, HeadlessSimulation, HostSessionCore, NetInputFrame,
    SectorScene, SkirmishConfig,
};
use renet_steam::{AccessPermission, SteamClientTransport, SteamServerConfig, SteamServerTransport};
use steamworks::{Client as SteamClient, SteamId};

/// Lazy zero-port-forwarding Steam peer-to-peer relay host (AppID 480 dev default).
/// Only initialized when the player explicitly hosts via Steam P2P, so headless CI
/// and local UDP loopback never require the Steam desktop client to be running.
pub struct SteamRelayHost {
    steam: SteamClient,
    transport: SteamServerTransport,
    pub core: HostSessionCore,
}

impl SteamRelayHost {
    pub fn start(
        app_id: u32,
        max_clients: usize,
        scene: &SectorScene,
        sim: HeadlessSimulation,
        config: SkirmishConfig,
    ) -> Result<Self, String> {
        let steam = SteamClient::init_app(app_id)
            .map_err(|e| format!("Steam client unavailable ({e}) — use UDP loopback instead"))?;
        steam.networking_utils().init_relay_network_access();
        let core = HostSessionCore::new(scene, sim, config);
        let transport = SteamServerTransport::new(
            steam.clone(),
            SteamServerConfig {
                max_clients: max_clients.clamp(2, 4),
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

/// Lazy Steam peer-to-peer relay client driving the shared `ClientSessionCore` protocol.
pub struct SteamRelayClient {
    steam: SteamClient,
    transport: SteamClientTransport,
    pub core: ClientSessionCore,
}

impl SteamRelayClient {
    pub fn join(app_id: u32, host_steam_id_raw: u64) -> Result<Self, String> {
        let steam = SteamClient::init_app(app_id)
            .map_err(|e| format!("Steam client unavailable ({e}) — use UDP loopback instead"))?;
        steam.networking_utils().init_relay_network_access();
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
}
