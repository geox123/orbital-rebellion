use glam::Vec3;
use orbital_rebellion_engine::{
    DeploymentSector, Faction, FrameModelKind, LobbyPlayerSummary, PlayerId, RoomCode, StoryStage,
    default_pilot_display_name,
};

use crate::net_steam::{STEAM_OFFLINE_MESSAGE, SteamFriendEntry};
use crate::renderer::CameraView;

/// Top-level application screen state separating the live 3D launcher, lobby, play, pause, and rematch flows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppScreen {
    TitleMenu,
    MultiplayerModal,
    StagingLobby,
    Playing,
    Paused,
    MatchEnded,
}

/// Lightweight summary of an existing `saves/story_campaign.ron` file cached for the Title Screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StorySaveSummary {
    pub stage: StoryStage,
    pub bond_level: u8,
}

/// Interactive state backing the Multiplayer Skirmish modal.
#[derive(Clone, Debug)]
pub struct MultiplayerModalState {
    pub room_code_input: String,
    pub local_port_input: String,
    pub room_code_error: Option<String>,
    pub local_port_error: Option<String>,
    pub steam_online: bool,
    pub steam_name: String,
    pub steam_offline_reason: Option<String>,
    pub friends: Vec<SteamFriendEntry>,
    pub active_room_code: Option<String>,
    pub is_hosting: bool,
    pub last_friends_refresh_sec: f32,
}

impl Default for MultiplayerModalState {
    fn default() -> Self {
        Self {
            room_code_input: String::new(),
            local_port_input: "27015".to_string(),
            room_code_error: None,
            local_port_error: None,
            steam_online: false,
            steam_name: default_pilot_display_name(PlayerId(1)),
            steam_offline_reason: None,
            friends: Vec::new(),
            active_room_code: None,
            is_hosting: false,
            last_friends_refresh_sec: -10.0,
        }
    }
}

/// User action emitted by the live 3D Title Screen overlay.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TitleAction {
    None,
    ContinueStory,
    NewStoryCampaign,
    OpenMultiplayerModal,
    OpenBarnHangarFoundry,
    PracticeSector(DeploymentSector),
    Quit,
}

/// User action emitted by the Multiplayer Skirmish modal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MultiplayerModalAction {
    None,
    HostSteamRoom,
    RetrySteam,
    RefreshFriends,
    JoinRoomCode(RoomCode),
    InviteFriend(u64),
    HostLocalUdp(u16),
    JoinLocalUdp(u16),
    CopyRoomCode(String),
    Back,
}

/// User action emitted by the `[Esc]` Pause Menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PauseAction {
    None,
    Resume,
    CopyRoomCode(String),
    InviteFriends,
    ReturnToTitle,
    Quit,
}

/// View model driving the post-match Victory / Defeat overlay and rematch controls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MatchEndedState {
    pub winner: Faction,
    pub is_host: bool,
    pub is_online: bool,
}

/// User action emitted by the post-match `MatchEnded` overlay.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MatchEndedAction {
    None,
    ReturnToLobby,
    ReturnToTitle,
}

/// Read-only view model driving the two-column Pre-Match `StagingLobby` screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StagingLobbyState<'a> {
    pub room_code: Option<&'a str>,
    pub is_host: bool,
    pub can_invite_friends: bool,
    pub connected_count: usize,
    pub local_player_id: Option<PlayerId>,
    pub local_faction: Faction,
    pub local_frame: FrameModelKind,
    pub local_ready: bool,
    pub hangar_refit_kind: Option<FrameModelKind>,
    pub roster: &'a [LobbyPlayerSummary],
}

/// User action emitted by the Pre-Match `StagingLobby` UI.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StagingLobbyAction {
    None,
    SelectFaction(Faction),
    SelectFrame(FrameModelKind),
    ToggleReady,
    CopyRoomCode(String),
    InviteFriends,
    DeployMatch,
    LeaveLobby,
}

const BRASS: egui::Color32 = egui::Color32::from_rgb(236, 194, 102);
const BRASS_BRIGHT: egui::Color32 = egui::Color32::from_rgb(250, 222, 138);
const PARCHMENT: egui::Color32 = egui::Color32::from_rgb(238, 228, 204);
const MUTED: egui::Color32 = egui::Color32::from_rgb(174, 174, 168);
const SKY_CYAN: egui::Color32 = egui::Color32::from_rgb(132, 212, 244);
const OK_GREEN: egui::Color32 = egui::Color32::from_rgb(132, 226, 152);
const WARN_AMBER: egui::Color32 = egui::Color32::from_rgb(245, 192, 96);
const ERR_CORAL: egui::Color32 = egui::Color32::from_rgb(248, 128, 114);

fn panel_bg() -> egui::Color32 {
    egui::Color32::from_rgba_unmultiplied(14, 18, 28, 224)
}

fn modal_bg() -> egui::Color32 {
    egui::Color32::from_rgba_unmultiplied(14, 18, 28, 238)
}

fn dim_scrim() -> egui::Color32 {
    egui::Color32::from_rgba_unmultiplied(6, 8, 14, 138)
}

/// Gentle orbiting camera inside the 3D Barn Hangar kept inside the timber column ring
/// (`±7.5m` corners at radius `10.6m`) and clear of overhead gantry beams (`y = 10.2m`).
pub fn barn_hangar_orbit_camera(time_sec: f32) -> CameraView {
    const TARGET: Vec3 = Vec3::new(-0.9, 3.8, 0.0);
    const ORBIT_CENTER: Vec3 = Vec3::new(0.0, 0.0, 0.0);
    const RADIUS: f32 = 8.6;
    const BASE_ANGLE: f32 = 0.42;
    const ANGULAR_SPEED: f32 = 0.14;

    let angle = BASE_ANGLE + time_sec * ANGULAR_SPEED;
    let eye = Vec3::new(
        ORBIT_CENTER.x + angle.sin() * RADIUS,
        4.55 + (time_sec * 0.25).sin() * 0.18,
        ORBIT_CENTER.z + angle.cos() * RADIUS,
    );
    let dir = (TARGET - eye).normalize_or(Vec3::NEG_Z);
    let pitch = dir.y.clamp(-1.0, 1.0).asin();
    let yaw = (-dir.x).atan2(-dir.z);
    CameraView {
        eye,
        yaw,
        pitch,
        roll: 0.0,
    }
}

/// Gentle elevated overview camera framing *Concord Valley* behind the Pre-Match Staging Lobby.
pub fn concord_valley_lobby_camera(time_sec: f32) -> CameraView {
    const TARGET: Vec3 = Vec3::new(-3.0, 2.5, 0.0);
    const RADIUS: f32 = 86.0;
    const ELEVATION: f32 = 34.0;
    let angle = 0.25 + (time_sec * 0.08).sin() * 0.45;
    let eye = Vec3::new(angle.sin() * RADIUS, ELEVATION, angle.cos() * RADIUS);
    let dir = (TARGET - eye).normalize_or(Vec3::NEG_Z);
    let pitch = dir.y.clamp(-1.0, 1.0).asin();
    let yaw = (-dir.x).atan2(-dir.z);
    CameraView {
        eye,
        yaw,
        pitch,
        roll: 0.0,
    }
}

/// Draws the Title Screen menu anchored on the left so the live 3D Barn Hangar fills the viewport.
pub fn draw_title_menu(ctx: &egui::Context, story_save: Option<StorySaveSummary>) -> TitleAction {
    let mut action = TitleAction::None;

    egui::Area::new(egui::Id::unique("title_menu_panel"))
        .anchor(egui::Align2::LEFT_CENTER, [44.0, 0.0])
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(panel_bg())
                .stroke(egui::Stroke::new(1.5, BRASS))
                .corner_radius(6.0)
                .inner_margin(egui::Margin::symmetric(26, 24))
                .show(ui, |ui| {
                    ui.set_width(316.0);
                    ui.label(
                        egui::RichText::new("ORBITAL REBELLION")
                            .size(28.0)
                            .strong()
                            .color(BRASS_BRIGHT),
                    );
                    ui.label(
                        egui::RichText::new("BARN HANGAR FOUNDRY // LAUNCH TERMINAL")
                            .size(11.0)
                            .color(MUTED),
                    );
                    ui.add_space(8.0);
                    ui.separator();
                    ui.add_space(10.0);

                    if let Some(save) = story_save {
                        ui.label(
                            egui::RichText::new("SOLO STORY MODE — PROTOTYPE FRAME")
                                .size(11.0)
                                .strong()
                                .color(BRASS),
                        );
                        ui.small(
                            egui::RichText::new(format!(
                                "{} · KNOX BOND LV.{}",
                                save.stage.title(),
                                save.bond_level
                            ))
                            .color(MUTED),
                        );
                        ui.add_space(4.0);
                        if menu_button(ui, "CONTINUE CAMPAIGN").clicked() {
                            action = TitleAction::ContinueStory;
                        }
                        if menu_button_secondary(ui, "NEW CAMPAIGN").clicked() {
                            action = TitleAction::NewStoryCampaign;
                        }
                    } else if menu_button(ui, "SOLO STORY MODE").clicked() {
                        action = TitleAction::NewStoryCampaign;
                    }

                    ui.add_space(8.0);
                    if menu_button(ui, "MULTIPLAYER SKIRMISH").clicked() {
                        action = TitleAction::OpenMultiplayerModal;
                    }
                    ui.add_space(6.0);
                    if menu_button(ui, "BARN HANGAR FOUNDRY").clicked() {
                        action = TitleAction::OpenBarnHangarFoundry;
                    }

                    ui.add_space(12.0);
                    ui.separator();
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new("PRACTICE SECTORS")
                            .size(11.0)
                            .strong()
                            .color(BRASS),
                    );
                    ui.add_space(4.0);
                    for sector in DeploymentSector::ALL {
                        let label = match sector {
                            DeploymentSector::Courtyard => "Colonial Courtyard",
                            DeploymentSector::ConcordValley => "Concord Valley",
                            DeploymentSector::CoastalStarFort => "Coastal Star-Fort",
                        };
                        if menu_button_secondary(ui, label).clicked() {
                            action = TitleAction::PracticeSector(sector);
                        }
                    }

                    ui.add_space(12.0);
                    ui.separator();
                    ui.add_space(6.0);
                    if menu_button_secondary(ui, "QUIT").clicked() {
                        action = TitleAction::Quit;
                    }
                });
        });

    action
}

/// Draws the Multiplayer Skirmish modal with Steam status, Friends list, Room Code join,
/// and compact `127.0.0.1` local loopback controls.
pub fn draw_multiplayer_modal(
    ctx: &egui::Context,
    modal: &mut MultiplayerModalState,
) -> MultiplayerModalAction {
    let mut action = MultiplayerModalAction::None;
    draw_dim_scrim(ctx, "mp_modal_scrim");

    let area = egui::Area::new(egui::Id::unique("multiplayer_modal"))
        .order(egui::Order::Foreground)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .movable(false)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(modal_bg())
                .stroke(egui::Stroke::new(1.5, SKY_CYAN))
                .corner_radius(6.0)
                .inner_margin(egui::Margin::symmetric(26, 22))
                .show(ui, |ui| {
                    ui.set_width(470.0);
                    draw_mp_header(ui, modal, &mut action);
                    ui.add_space(10.0);
                    ui.separator();
                    ui.add_space(10.0);

                    draw_mp_host_section(ui, modal, &mut action);
                    ui.add_space(10.0);
                    ui.separator();
                    ui.add_space(8.0);

                    draw_mp_friends_section(ui, modal, &mut action);
                    ui.add_space(10.0);
                    ui.separator();
                    ui.add_space(8.0);

                    draw_mp_room_code_section(ui, modal, &mut action);
                    ui.add_space(10.0);
                    ui.separator();
                    ui.add_space(8.0);

                    draw_mp_local_loopback_section(ui, modal, &mut action);
                    ui.add_space(12.0);

                    if menu_button_secondary(ui, "BACK").clicked() {
                        action = MultiplayerModalAction::Back;
                    }
                });
        });
    ctx.move_to_top(area.response.layer_id);

    action
}

fn draw_mp_header(
    ui: &mut egui::Ui,
    modal: &MultiplayerModalState,
    action: &mut MultiplayerModalAction,
) {
    ui.vertical_centered(|ui| {
        ui.label(
            egui::RichText::new("MULTIPLAYER SKIRMISH")
                .size(22.0)
                .strong()
                .color(SKY_CYAN),
        );
    });
    ui.add_space(6.0);

    let (banner_col, banner_bg, banner_text) = if modal.steam_online {
        (
            OK_GREEN,
            egui::Color32::from_rgba_unmultiplied(18, 40, 28, 210),
            format!("STEAM ONLINE — {}", modal.steam_name),
        )
    } else {
        (
            WARN_AMBER,
            egui::Color32::from_rgba_unmultiplied(46, 34, 18, 215),
            modal
                .steam_offline_reason
                .clone()
                .unwrap_or_else(|| STEAM_OFFLINE_MESSAGE.to_string()),
        )
    };
    egui::Frame::new()
        .fill(banner_bg)
        .stroke(egui::Stroke::new(1.0, banner_col))
        .corner_radius(4.0)
        .inner_margin(egui::Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.colored_label(banner_col, egui::RichText::new(banner_text).size(12.0));
                if !modal.steam_online {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("RETRY STEAM").clicked() {
                            *action = MultiplayerModalAction::RetrySteam;
                        }
                    });
                }
            });
        });
}

fn draw_mp_host_section(
    ui: &mut egui::Ui,
    modal: &MultiplayerModalState,
    action: &mut MultiplayerModalAction,
) {
    let host_btn = ui.add_enabled(
        modal.steam_online,
        egui::Button::new(
            egui::RichText::new("HOST STEAM ROOM")
                .size(14.0)
                .strong()
                .color(if modal.steam_online {
                    BRASS_BRIGHT
                } else {
                    MUTED
                }),
        )
        .fill(egui::Color32::from_rgba_unmultiplied(36, 44, 64, 235))
        .stroke(egui::Stroke::new(
            1.0,
            if modal.steam_online { BRASS } else { MUTED },
        ))
        .min_size(egui::vec2(ui.available_width(), 34.0)),
    );
    if !modal.steam_online {
        host_btn.on_disabled_hover_text(STEAM_OFFLINE_MESSAGE);
        ui.small(
            egui::RichText::new("Host Steam Room requires the Steam desktop client.")
                .color(MUTED),
        );
    } else if host_btn.clicked() {
        *action = MultiplayerModalAction::HostSteamRoom;
    }

    if let Some(code) = &modal.active_room_code {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("ACTIVE ROOM CODE:").size(11.0).color(MUTED));
            ui.colored_label(SKY_CYAN, egui::RichText::new(code).monospace().strong());
            if ui.small_button("COPY").clicked() {
                *action = MultiplayerModalAction::CopyRoomCode(code.clone());
            }
        });
    }
}

fn draw_mp_friends_section(
    ui: &mut egui::Ui,
    modal: &MultiplayerModalState,
    action: &mut MultiplayerModalAction,
) {
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new("STEAM FRIENDS")
                .size(11.0)
                .strong()
                .color(BRASS),
        );
        if modal.steam_online {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("REFRESH").clicked() {
                    *action = MultiplayerModalAction::RefreshFriends;
                }
            });
        }
    });
    ui.add_space(4.0);

    if !modal.steam_online {
        ui.small(
            egui::RichText::new("Start Steam to see online Friends and send invites.").color(MUTED),
        );
        return;
    }
    if modal.friends.is_empty() {
        ui.small(egui::RichText::new("No Steam friends found.").color(MUTED));
        return;
    }

    egui::ScrollArea::vertical()
        .id_salt("mp_steam_friends_scroll")
        .max_height(132.0)
        .show(ui, |ui| {
            for friend in &modal.friends {
                ui.horizontal(|ui| {
                    let (status_label, status_col) = if friend.join_connect.is_some() {
                        ("JOINABLE", OK_GREEN)
                    } else if friend.in_game {
                        ("IN GAME", SKY_CYAN)
                    } else if friend.online {
                        ("ONLINE", PARCHMENT)
                    } else {
                        ("OFFLINE", MUTED)
                    };
                    ui.label(egui::RichText::new(&friend.name).color(PARCHMENT));
                    ui.small(egui::RichText::new(status_label).color(status_col));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let has_steam_room_code = modal
                            .active_room_code
                            .as_deref()
                            .is_some_and(|c| matches!(RoomCode::parse(c), Ok(RoomCode::SteamP2P(_))));
                        if modal.is_hosting
                            && has_steam_room_code
                            && ui.small_button("INVITE").clicked()
                        {
                            *action = MultiplayerModalAction::InviteFriend(friend.steam_id);
                        }
                        if let Some(connect) = &friend.join_connect
                            && ui.small_button("JOIN").clicked()
                            && let Ok(code) = RoomCode::parse(connect)
                        {
                            *action = MultiplayerModalAction::JoinRoomCode(code);
                        }
                    });
                });
            }
        });
}

fn draw_mp_room_code_section(
    ui: &mut egui::Ui,
    modal: &mut MultiplayerModalState,
    action: &mut MultiplayerModalAction,
) {
    ui.label(
        egui::RichText::new("JOIN BY ROOM CODE")
            .size(11.0)
            .strong()
            .color(BRASS),
    );
    ui.add_space(4.0);

    let mut submit = false;
    ui.horizontal(|ui| {
        let edit = ui.add(
            egui::TextEdit::singleline(&mut modal.room_code_input)
                .desired_width(330.0)
                .hint_text("ORB-XXXX-XXXX-XXXX-XXXX or LOC-127.0.0.1:27015"),
        );
        if edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            submit = true;
        }
        if ui.button("JOIN ROOM").clicked() {
            submit = true;
        }
    });
    if submit
        && let Some(code) = submit_room_code(modal)
    {
        *action = MultiplayerModalAction::JoinRoomCode(code);
    }
    if let Some(err) = &modal.room_code_error {
        ui.colored_label(ERR_CORAL, egui::RichText::new(err).size(11.5));
    }
}

fn submit_room_code(modal: &mut MultiplayerModalState) -> Option<RoomCode> {
    match RoomCode::parse(&modal.room_code_input) {
        Ok(code) => {
            modal.room_code_error = None;
            Some(code)
        }
        Err(err) => {
            modal.room_code_error = Some(err.to_string());
            None
        }
    }
}

fn draw_mp_local_loopback_section(
    ui: &mut egui::Ui,
    modal: &mut MultiplayerModalState,
    action: &mut MultiplayerModalAction,
) {
    ui.label(
        egui::RichText::new("LOCAL LOOPBACK (127.0.0.1)")
            .size(11.0)
            .strong()
            .color(MUTED),
    );
    ui.add_space(3.0);
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("PORT").size(12.0).color(PARCHMENT));
        ui.add(egui::TextEdit::singleline(&mut modal.local_port_input).desired_width(72.0));
        if ui.button("HOST LOCAL").clicked() {
            match parse_port(&modal.local_port_input, true) {
                Ok(port) => {
                    modal.local_port_error = None;
                    *action = MultiplayerModalAction::HostLocalUdp(port);
                }
                Err(msg) => modal.local_port_error = Some(msg),
            }
        }
        if ui.button("JOIN LOCAL").clicked() {
            match parse_port(&modal.local_port_input, false) {
                Ok(port) => {
                    modal.local_port_error = None;
                    *action = MultiplayerModalAction::JoinLocalUdp(port);
                }
                Err(msg) => modal.local_port_error = Some(msg),
            }
        }
    });
    if let Some(err) = &modal.local_port_error {
        ui.colored_label(ERR_CORAL, egui::RichText::new(err).size(11.5));
    }
}

fn parse_port(raw: &str, allow_zero: bool) -> Result<u16, String> {
    let range = if allow_zero { "0–65535" } else { "1–65535" };
    let port = raw
        .trim()
        .parse::<u16>()
        .map_err(|_| format!("Enter a valid UDP port ({range})"))?;
    if !allow_zero && port == 0 {
        return Err("Join port must be between 1 and 65535".to_string());
    }
    Ok(port)
}

/// Draws the two-column Pre-Match Staging Lobby (`CONTINENTAL MILITIA` vs `ORBITAL CROWN`).
pub fn draw_staging_lobby(
    ctx: &egui::Context,
    state: &StagingLobbyState<'_>,
) -> StagingLobbyAction {
    let mut action = StagingLobbyAction::None;
    draw_dim_scrim(ctx, "staging_lobby_scrim");

    let area = egui::Area::new(egui::Id::unique("staging_lobby_panel"))
        .order(egui::Order::Foreground)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .movable(false)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(modal_bg())
                .stroke(egui::Stroke::new(1.5, BRASS))
                .corner_radius(6.0)
                .inner_margin(egui::Margin::symmetric(26, 22))
                .show(ui, |ui| {
                    ui.set_width(780.0);
                    draw_lobby_header(ui, state, &mut action);
                    ui.add_space(10.0);
                    ui.separator();
                    ui.add_space(10.0);

                    ui.columns(2, |cols| {
                        draw_lobby_faction_column(
                            &mut cols[0],
                            Faction::ContinentalMilitia,
                            "JOIN MILITIA",
                            SKY_CYAN,
                            state,
                            &mut action,
                        );
                        draw_lobby_faction_column(
                            &mut cols[1],
                            Faction::OrbitalCrown,
                            "JOIN CROWN",
                            ERR_CORAL,
                            state,
                            &mut action,
                        );
                    });

                    ui.add_space(12.0);
                    ui.separator();
                    ui.add_space(8.0);
                    draw_lobby_frame_picker(ui, state, &mut action);
                    ui.add_space(12.0);
                    ui.separator();
                    ui.add_space(10.0);
                    draw_lobby_footer(ui, state, &mut action);
                });
        });
    ctx.move_to_top(area.response.layer_id);

    action
}

fn draw_lobby_header(
    ui: &mut egui::Ui,
    state: &StagingLobbyState<'_>,
    action: &mut StagingLobbyAction,
) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(
                egui::RichText::new("STAGING LOBBY // CONCORD VALLEY")
                    .size(22.0)
                    .strong()
                    .color(BRASS_BRIGHT),
            );
            ui.horizontal(|ui| {
                if let Some(code) = state.room_code {
                    ui.label(egui::RichText::new("ROOM CODE:").size(11.5).color(MUTED));
                    ui.colored_label(SKY_CYAN, egui::RichText::new(code).monospace().strong());
                } else {
                    ui.colored_label(MUTED, egui::RichText::new("CONNECTING...").size(11.5));
                }
            });
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if let Some(code) = state.room_code
                && ui.button("COPY ROOM CODE").clicked()
            {
                *action = StagingLobbyAction::CopyRoomCode(code.to_string());
            }
            if state.can_invite_friends && ui.button("INVITE FRIENDS").clicked() {
                *action = StagingLobbyAction::InviteFriends;
            }
        });
    });
}

fn draw_lobby_faction_column(
    ui: &mut egui::Ui,
    faction: Faction,
    join_label: &str,
    accent: egui::Color32,
    state: &StagingLobbyState<'_>,
    action: &mut StagingLobbyAction,
) {
    let is_local_faction = state.local_faction == faction;
    egui::Frame::new()
        .fill(egui::Color32::from_rgba_unmultiplied(18, 22, 34, 210))
        .stroke(egui::Stroke::new(
            if is_local_faction { 1.6 } else { 1.0 },
            if is_local_faction { accent } else { MUTED },
        ))
        .corner_radius(5.0)
        .inner_margin(egui::Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_min_height(140.0);
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(faction.label())
                        .size(13.0)
                        .strong()
                        .color(accent),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if is_local_faction {
                        ui.small(egui::RichText::new("SELECTED").color(accent));
                    } else if ui.small_button(join_label).clicked() {
                        *action = StagingLobbyAction::SelectFaction(faction);
                    }
                });
            });
            ui.add_space(6.0);
            ui.separator();
            ui.add_space(6.0);

            let members: Vec<&LobbyPlayerSummary> = state
                .roster
                .iter()
                .filter(|p| p.faction == faction)
                .collect();
            if members.is_empty() {
                ui.small(egui::RichText::new("No Pilots assigned.").color(MUTED));
            } else {
                for p in members {
                    let is_you = state.local_player_id == Some(p.player_id);
                    ui.horizontal(|ui| {
                        let name_label = if is_you {
                            format!("{} (YOU)", p.display_name)
                        } else {
                            p.display_name.clone()
                        };
                        ui.label(egui::RichText::new(name_label).color(PARCHMENT).strong());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let (badge, col) = if p.ready {
                                ("READY", OK_GREEN)
                            } else {
                                ("NOT READY", WARN_AMBER)
                            };
                            ui.small(egui::RichText::new(badge).strong().color(col));
                        });
                    });
                    ui.small(
                        egui::RichText::new(format!("  Frame: {}", p.selected_frame.display_name()))
                            .color(MUTED),
                    );
                    ui.add_space(4.0);
                }
            }
        });
}

fn draw_lobby_frame_picker(
    ui: &mut egui::Ui,
    state: &StagingLobbyState<'_>,
    action: &mut StagingLobbyAction,
) {
    ui.label(
        egui::RichText::new(format!(
            "STARTING TACTICAL FRAME — {}",
            state.local_faction.label()
        ))
        .size(11.5)
        .strong()
        .color(BRASS),
    );
    ui.add_space(4.0);
    let variants = FrameModelKind::standard_for_faction(state.local_faction);
    ui.horizontal_wrapped(|ui| {
        for kind in variants {
            let selected = state.local_frame == kind;
            let text = egui::RichText::new(format!(
                "{} ({})",
                kind.display_name(),
                kind.role().label()
            ))
            .size(12.0)
            .color(if selected { BRASS_BRIGHT } else { PARCHMENT });
            let btn = egui::Button::new(text)
                .fill(if selected {
                    egui::Color32::from_rgba_unmultiplied(46, 54, 78, 240)
                } else {
                    egui::Color32::from_rgba_unmultiplied(24, 28, 40, 220)
                })
                .stroke(egui::Stroke::new(
                    if selected { 1.6 } else { 1.0 },
                    if selected {
                        BRASS
                    } else {
                        egui::Color32::from_rgb(112, 98, 72)
                    },
                ));
            if ui.add(btn).clicked() {
                *action = StagingLobbyAction::SelectFrame(kind);
            }
        }
    });
    ui.add_space(4.0);
    match state.local_faction {
        Faction::ContinentalMilitia => {
            if state.hangar_refit_kind == Some(state.local_frame) {
                ui.small(
                    egui::RichText::new(format!(
                        "BARN HANGAR REFIT ACTIVE — deploying custom {} Chassis loadout.",
                        state.local_frame.display_name()
                    ))
                    .color(OK_GREEN),
                );
            } else if let Some(refit_kind) = state.hangar_refit_kind {
                ui.small(
                    egui::RichText::new(format!(
                        "Saved Barn Hangar refit applies to {} (select it on Continental Militia to deploy custom loadout).",
                        refit_kind.display_name()
                    ))
                    .color(MUTED),
                );
            }
        }
        Faction::OrbitalCrown => {
            ui.small(
                egui::RichText::new(
                    "Orbital Crown Tactical Frames always deploy factory-new.",
                )
                .color(MUTED),
            );
        }
    }
}

fn draw_lobby_footer(
    ui: &mut egui::Ui,
    state: &StagingLobbyState<'_>,
    action: &mut StagingLobbyAction,
) {
    if state.is_host && state.connected_count <= 1 {
        ui.small(
            egui::RichText::new(
                "Solo host — friends can still join mid-match using the Room Code.",
            )
            .color(WARN_AMBER),
        );
        ui.add_space(4.0);
    }
    ui.horizontal(|ui| {
        let ready_label = if state.local_ready {
            "CANCEL READY"
        } else {
            "READY"
        };
        if ui
            .add_sized(
                [150.0, 34.0],
                egui::Button::new(
                    egui::RichText::new(ready_label)
                        .size(13.0)
                        .strong()
                        .color(if state.local_ready {
                            WARN_AMBER
                        } else {
                            OK_GREEN
                        }),
                )
                .fill(egui::Color32::from_rgba_unmultiplied(24, 34, 42, 230))
                .stroke(egui::Stroke::new(
                    1.2,
                    if state.local_ready {
                        WARN_AMBER
                    } else {
                        OK_GREEN
                    },
                )),
            )
            .clicked()
        {
            *action = StagingLobbyAction::ToggleReady;
        }
        if ui
            .add_sized(
                [140.0, 34.0],
                egui::Button::new(egui::RichText::new("LEAVE LOBBY").size(13.0).color(PARCHMENT))
                    .fill(egui::Color32::from_rgba_unmultiplied(24, 28, 40, 220))
                    .stroke(egui::Stroke::new(
                        1.0,
                        egui::Color32::from_rgb(112, 98, 72),
                    )),
            )
            .clicked()
        {
            *action = StagingLobbyAction::LeaveLobby;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if state.is_host {
                if ui
                    .add_sized(
                        [260.0, 36.0],
                        egui::Button::new(
                            egui::RichText::new("DEPLOY TO CONCORD VALLEY")
                                .size(13.5)
                                .strong()
                                .color(BRASS_BRIGHT),
                        )
                        .fill(egui::Color32::from_rgba_unmultiplied(46, 54, 78, 240))
                        .stroke(egui::Stroke::new(1.5, BRASS)),
                    )
                    .clicked()
                {
                    *action = StagingLobbyAction::DeployMatch;
                }
            } else {
                ui.colored_label(
                    MUTED,
                    egui::RichText::new("Waiting for Host to deploy...").size(12.5),
                );
            }
        });
    });
}

/// Draws the centered `[Esc]` Pause Menu. `Copy Room Code` appears only when `room_code` is `Some`.
pub fn draw_pause_menu(
    ctx: &egui::Context,
    room_code: Option<&str>,
    can_invite_friends: bool,
) -> PauseAction {
    let mut action = PauseAction::None;
    draw_dim_scrim(ctx, "pause_menu_scrim");

    let area = egui::Area::new(egui::Id::unique("pause_menu_panel"))
        .order(egui::Order::Foreground)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .movable(false)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(modal_bg())
                .stroke(egui::Stroke::new(1.5, BRASS))
                .corner_radius(6.0)
                .inner_margin(egui::Margin::symmetric(30, 24))
                .show(ui, |ui| {
                    ui.set_width(300.0);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            egui::RichText::new("PAUSED")
                                .size(24.0)
                                .strong()
                                .color(BRASS_BRIGHT),
                        );
                        if let Some(code) = room_code {
                            ui.add_space(4.0);
                            ui.small(
                                egui::RichText::new(format!("ROOM CODE: {code}"))
                                    .color(SKY_CYAN),
                            );
                        }
                    });
                    ui.add_space(10.0);
                    ui.separator();
                    ui.add_space(10.0);

                    if menu_button(ui, "RESUME").clicked() {
                        action = PauseAction::Resume;
                    }
                    if let Some(code) = room_code {
                        ui.add_space(6.0);
                        if menu_button(ui, "COPY ROOM CODE").clicked() {
                            action = PauseAction::CopyRoomCode(code.to_string());
                        }
                    }
                    if can_invite_friends {
                        ui.add_space(6.0);
                        if menu_button(ui, "INVITE FRIENDS").clicked() {
                            action = PauseAction::InviteFriends;
                        }
                    }
                    ui.add_space(6.0);
                    if menu_button_secondary(ui, "RETURN TO TITLE").clicked() {
                        action = PauseAction::ReturnToTitle;
                    }
                    ui.add_space(6.0);
                    if menu_button_secondary(ui, "QUIT").clicked() {
                        action = PauseAction::Quit;
                    }
                });
        });
    ctx.move_to_top(area.response.layer_id);

    action
}

/// Draws the post-match Victory / Defeat overlay with rematch (`RETURN TO LOBBY`) and exit controls.
pub fn draw_match_ended(ctx: &egui::Context, state: &MatchEndedState) -> MatchEndedAction {
    let mut action = MatchEndedAction::None;
    draw_dim_scrim(ctx, "match_ended_scrim");

    let (banner, accent) = match state.winner {
        Faction::ContinentalMilitia => ("CONTINENTAL MILITIA VICTORY", SKY_CYAN),
        Faction::OrbitalCrown => ("ORBITAL CROWN VICTORY", ERR_CORAL),
    };

    let area = egui::Area::new(egui::Id::unique("match_ended_panel"))
        .order(egui::Order::Foreground)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .movable(false)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(modal_bg())
                .stroke(egui::Stroke::new(2.0, accent))
                .corner_radius(6.0)
                .inner_margin(egui::Margin::symmetric(34, 26))
                .show(ui, |ui| {
                    ui.set_width(380.0);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            egui::RichText::new("MATCH COMPLETE")
                                .size(12.0)
                                .strong()
                                .color(MUTED),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new(banner)
                                .size(22.0)
                                .strong()
                                .color(accent),
                        );
                        ui.add_space(4.0);
                        ui.small(
                            egui::RichText::new("CONCORD VALLEY SECTOR SECURED").color(PARCHMENT),
                        );
                    });
                    ui.add_space(14.0);
                    ui.separator();
                    ui.add_space(12.0);

                    if state.is_online {
                        if state.is_host {
                            if menu_button(ui, "RETURN TO LOBBY").clicked() {
                                action = MatchEndedAction::ReturnToLobby;
                            }
                            ui.add_space(8.0);
                        } else {
                            ui.vertical_centered(|ui| {
                                ui.colored_label(
                                    MUTED,
                                    egui::RichText::new("Waiting for Host to return to lobby...")
                                        .size(12.5),
                                );
                            });
                            ui.add_space(8.0);
                        }
                    }
                    if menu_button_secondary(ui, "RETURN TO TITLE").clicked() {
                        action = MatchEndedAction::ReturnToTitle;
                    }
                });
        });
    ctx.move_to_top(area.response.layer_id);

    action
}

/// Draws a transient status/error toast above menus, pause overlays, and active HUD.
pub fn draw_toast(ctx: &egui::Context, msg: &str) {
    egui::Area::new(egui::Id::unique("toast"))
        .order(egui::Order::Tooltip)
        .anchor(egui::Align2::CENTER_BOTTOM, [0.0, -48.0])
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(egui::Color32::from_rgba_unmultiplied(36, 28, 20, 215))
                .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(228, 186, 102)))
                .corner_radius(4.0)
                .inner_margin(egui::Margin::symmetric(14, 6))
                .show(ui, |ui| {
                    ui.colored_label(egui::Color32::from_rgb(252, 232, 180), msg);
                });
        });
}

fn draw_dim_scrim(ctx: &egui::Context, id: &str) {
    let rect = ctx.content_rect();
    egui::Area::new(egui::Id::unique(id))
        .order(egui::Order::Foreground)
        .fixed_pos(rect.min)
        .movable(false)
        .interactable(true)
        .show(ctx, |ui| {
            let (allocated, _) = ui.allocate_exact_size(rect.size(), egui::Sense::click());
            ui.painter().rect_filled(allocated, 0.0, dim_scrim());
        });
}

fn menu_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    ui.add_sized(
        [ui.available_width(), 34.0],
        egui::Button::new(egui::RichText::new(label).size(14.0).strong().color(BRASS_BRIGHT))
            .fill(egui::Color32::from_rgba_unmultiplied(36, 44, 64, 235))
            .stroke(egui::Stroke::new(1.0, BRASS)),
    )
}

fn menu_button_secondary(ui: &mut egui::Ui, label: &str) -> egui::Response {
    ui.add_sized(
        [ui.available_width(), 28.0],
        egui::Button::new(egui::RichText::new(label).size(13.0).color(PARCHMENT))
            .fill(egui::Color32::from_rgba_unmultiplied(24, 28, 40, 220))
            .stroke(egui::Stroke::new(
                1.0,
                egui::Color32::from_rgb(112, 98, 72),
            )),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn click_at(ctx: &egui::Context, pos: egui::Pos2, mut draw: impl FnMut(&egui::Context)) {
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 720.0));
        let make_input = |events: Vec<egui::Event>| egui::RawInput {
            screen_rect: Some(screen),
            events,
            ..Default::default()
        };
        let mut out = ctx.run_ui(make_input(vec![egui::Event::PointerMoved(pos)]), |ui| {
            draw(ui.ctx());
        });
        out.textures_delta.clear();
        let mut out = ctx.run_ui(
            make_input(vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ]),
            |ui| {
                draw(ui.ctx());
            },
        );
        out.textures_delta.clear();
        let mut out = ctx.run_ui(
            make_input(vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ]),
            |ui| {
                draw(ui.ctx());
            },
        );
        out.textures_delta.clear();
    }

    #[test]
    fn pause_scrim_blocks_underlying_clicks_and_keeps_panel_interactive() {
        let ctx = egui::Context::default();
        let underlying_pos = egui::pos2(80.0, 80.0);
        let mut underlying_clicked = false;
        let mut pause_action = PauseAction::None;

        click_at(&ctx, underlying_pos, |ctx| {
            egui::Area::new(egui::Id::unique("underlying_hud"))
                .fixed_pos(egui::pos2(20.0, 20.0))
                .show(ctx, |ui| {
                    if ui
                        .add_sized([160.0, 120.0], egui::Button::new("UNDERLYING"))
                        .clicked()
                    {
                        underlying_clicked = true;
                    }
                });
            pause_action = draw_pause_menu(ctx, None, false);
        });
        assert!(
            !underlying_clicked,
            "pause scrim must block clicks to underlying HUD"
        );
        assert_eq!(pause_action, PauseAction::None);

        // Clicking the pause panel after clicking the scrim must still trigger RESUME.
        let panel_resume_pos = egui::pos2(640.0, 345.0);
        click_at(&ctx, panel_resume_pos, |ctx| {
            pause_action = draw_pause_menu(ctx, None, false);
        });
        assert_eq!(pause_action, PauseAction::Resume);
    }

    #[test]
    fn multiplayer_modal_validates_invalid_room_code_inline() {
        let ctx = egui::Context::default();
        let mut modal = MultiplayerModalState {
            room_code_input: "NOT-A-VALID-CODE".to_string(),
            ..Default::default()
        };
        assert_eq!(submit_room_code(&mut modal), None);
        assert!(
            modal
                .room_code_error
                .as_deref()
                .is_some_and(|e| e.contains("unrecognized Room Code format"))
        );

        let valid = RoomCode::SteamP2P(76561198000000001).encode();
        modal.room_code_input = valid;
        assert_eq!(
            submit_room_code(&mut modal),
            Some(RoomCode::SteamP2P(76561198000000001))
        );
        assert_eq!(modal.room_code_error, None);

        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 720.0));
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| {
                let _ = draw_multiplayer_modal(ui.ctx(), &mut modal);
            },
        );
        out.textures_delta.clear();
        assert_eq!(
            parse_port("0", false),
            Err("Join port must be between 1 and 65535".to_string())
        );
        assert_eq!(
            parse_port("abc", true),
            Err("Enter a valid UDP port (0–65535)".to_string())
        );
        assert_eq!(
            parse_port("abc", false),
            Err("Enter a valid UDP port (1–65535)".to_string())
        );
        assert_eq!(parse_port("27015", false), Ok(27015));
        assert_eq!(parse_port("0", true), Ok(0));
    }

    #[test]
    fn staging_lobby_renders_both_faction_columns_and_host_controls() {
        let ctx = egui::Context::default();
        let roster = vec![
            LobbyPlayerSummary {
                player_id: PlayerId(1),
                display_name: "Host".to_string(),
                faction: Faction::ContinentalMilitia,
                selected_frame: FrameModelKind::Minuteman,
                ready: true,
                hello_received: true,
            },
            LobbyPlayerSummary {
                player_id: PlayerId(2),
                display_name: "Rival".to_string(),
                faction: Faction::OrbitalCrown,
                selected_frame: FrameModelKind::Arbalest,
                ready: false,
                hello_received: true,
            },
        ];
        let state = StagingLobbyState {
            room_code: Some("LOC-127.0.0.1:27015"),
            is_host: true,
            can_invite_friends: false,
            connected_count: 2,
            local_player_id: Some(PlayerId(1)),
            local_faction: Faction::ContinentalMilitia,
            local_frame: FrameModelKind::Minuteman,
            local_ready: true,
            hangar_refit_kind: Some(FrameModelKind::Minuteman),
            roster: &roster,
        };
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 720.0));
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| {
                let act = draw_staging_lobby(ui.ctx(), &state);
                assert_eq!(act, StagingLobbyAction::None);
            },
        );
        out.textures_delta.clear();
    }

    #[test]
    fn match_ended_shows_return_to_lobby_for_host_only_and_blocks_clicks() {
        let ctx = egui::Context::default();
        let mut underlying_clicked = false;
        let host_state = MatchEndedState {
            winner: Faction::OrbitalCrown,
            is_host: true,
            is_online: true,
        };
        let mut action = MatchEndedAction::None;
        click_at(&ctx, egui::pos2(80.0, 80.0), |ctx| {
            egui::Area::new(egui::Id::unique("underlying_match_hud"))
                .fixed_pos(egui::pos2(20.0, 20.0))
                .show(ctx, |ui| {
                    if ui
                        .add_sized([160.0, 120.0], egui::Button::new("UNDERLYING"))
                        .clicked()
                    {
                        underlying_clicked = true;
                    }
                });
            action = draw_match_ended(ctx, &host_state);
        });
        assert!(!underlying_clicked, "match ended scrim must block underlying clicks");
        assert_eq!(action, MatchEndedAction::None);

        let client_state = MatchEndedState {
            winner: Faction::ContinentalMilitia,
            is_host: false,
            is_online: true,
        };
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 720.0));
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| {
                let act = draw_match_ended(ui.ctx(), &client_state);
                assert_eq!(act, MatchEndedAction::None);
            },
        );
        out.textures_delta.clear();
    }
}
