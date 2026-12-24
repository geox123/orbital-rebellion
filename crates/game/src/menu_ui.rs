use crate::graphics::GraphicsSettings;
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
    Operation,
    Deployment,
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
    OpenDeployment,
    OpenMillrace,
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

fn modal_bg() -> egui::Color32 {
    egui::Color32::from_rgba_unmultiplied(14, 18, 28, 238)
}

fn dim_scrim() -> egui::Color32 {
    egui::Color32::from_rgba_unmultiplied(6, 8, 14, 138)
}

/// Restrict the orbit to a three-quarter view. A full revolution hides the
/// Lantern Core and lets the hoist cables pass through the foreground.
pub fn barn_hangar_orbit_camera(time_sec: f32) -> CameraView {
    let angle = -0.34 + (time_sec * 0.115).sin() * 0.19;
    let radius = 7.24 + (time_sec * 0.1).sin() * 0.22;
    CameraView {
        eye: Vec3::new(angle.sin() * radius, 2.72, angle.cos() * radius),
        yaw: angle + 0.39,
        pitch: 0.116,
        roll: 0.0,
    }
}

/// Head-on view down the inspection deck, framed between the refit instruments.
pub fn barn_hangar_refit_camera() -> CameraView {
    CameraView {
        eye: Vec3::new(0.0, 2.94, 7.25),
        yaw: 0.0,
        pitch: 0.085,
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

/// Display is the bundled condensed face. The bare egui test context only
/// has the default families.
pub(super) fn display_font(ctx: &egui::Context, size: f32) -> egui::FontId {
    let family = egui::FontFamily::Name("Display".into());
    if ctx.fonts(|fonts| fonts.families().contains(&family)) {
        egui::FontId::new(size, family)
    } else {
        egui::FontId::proportional(size)
    }
}

fn title_scrim(ctx: &egui::Context) {
    let screen = ctx.content_rect();
    let mut mesh = egui::Mesh::default();
    for (i, (x, a)) in [(0.0, 252), (0.26, 226), (0.39, 137), (0.54, 0)]
        .into_iter()
        .enumerate()
    {
        let color = egui::Color32::from_rgba_unmultiplied(7, 14, 23, a);
        let x = screen.left() + x * screen.width();
        mesh.colored_vertex(egui::pos2(x, screen.top()), color);
        mesh.colored_vertex(egui::pos2(x, screen.bottom()), color);
        if i > 0 {
            let p = i as u32 * 2;
            mesh.add_triangle(p - 2, p - 1, p);
            mesh.add_triangle(p, p - 1, p + 1);
        }
    }
    ctx.layer_painter(egui::LayerId::background()).add(mesh);
}

/// A five-point star and an inclined orbit, drawn at the native pixel density.
fn draw_wordmark(ui: &mut egui::Ui, scale: f32) {
    use egui::{Align2, Shape, Stroke, Vec2, vec2};
    let (rect, _) = ui.allocate_exact_size(
        vec2(ui.available_width(), 142.0 * scale),
        egui::Sense::hover(),
    );
    let p = ui.painter();
    let center = rect.center_top() + vec2(0.0, 21.0 * scale);
    let at = |i: f32, radius: f32| {
        center
            + Vec2::angled(i * std::f32::consts::TAU / 10.0 - std::f32::consts::FRAC_PI_2)
                * radius
                * scale
    };
    let mut star = egui::Mesh::default();
    star.colored_vertex(center, BRASS_BRIGHT);
    for i in 0..10 {
        star.colored_vertex(at(i as f32, if i % 2 == 0 { 20.0 } else { 8.0 }), BRASS);
        star.add_triangle(0, i + 1, (i + 1) % 10 + 1);
    }
    p.add(star);
    let position = |t: f32| center + vec2(36.0 * t.cos(), 7.0 * t.sin() - 9.0 * t.cos()) * scale;
    let orbit = (0..56)
        .map(|i| position(i as f32 * std::f32::consts::TAU / 56.0))
        .collect();
    p.add(Shape::closed_line(orbit, Stroke::new(1.5 * scale, BRASS)));
    let phase = ui.ctx().input(|input| input.time as f32) * 0.96;
    let glint = position(phase);
    p.circle_filled(glint, 6.5 * scale, BRASS_BRIGHT.gamma_multiply(0.18));
    p.circle_filled(glint, 2.35 * scale, egui::Color32::WHITE);
    for side in [-1.0, 1.0] {
        for (y, end) in [(0.0, 130.0), (4.0, 106.0)] {
            p.line_segment(
                [
                    center + vec2(side * 47.0, y) * scale,
                    center + vec2(side * end, y) * scale,
                ],
                Stroke::new(scale, BRASS.gamma_multiply(0.8)),
            );
        }
    }
    for (line, y, size, color) in [
        ("O R B I T A L", 66.0, 34.0, BRASS),
        ("REBELLION", 112.0, 56.0, PARCHMENT),
    ] {
        p.text(
            rect.center_top() + vec2(0.0, y) * scale,
            Align2::CENTER_CENTER,
            line,
            display_font(ui.ctx(), size * scale),
            color,
        );
    }
}

#[derive(Clone, Copy)]
enum MenuRow {
    Primary,
    Standard,
    Practice(usize),
    Exit,
}

fn title_button(ui: &mut egui::Ui, label: &str, row: MenuRow, scale: f32) -> bool {
    use egui::{Align2, Color32, Stroke, vec2};
    let compact = matches!(row, MenuRow::Practice(_) | MenuRow::Exit);
    let primary = matches!(row, MenuRow::Primary);
    let height = if compact { 34.0 } else { 45.0 };
    let (rect, response) = ui.allocate_exact_size(
        vec2(ui.available_width(), height * scale),
        egui::Sense::click(),
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    let hot = response.hovered() || response.has_focus();
    let t = ui.ctx().animate_bool_with_time(response.id, hot, 0.1);
    let p = ui.painter();
    let fg = if primary {
        Color32::from_rgb(26, 24, 23)
    } else if hot {
        BRASS_BRIGHT
    } else {
        PARCHMENT
    };
    if primary {
        p.rect_filled(rect, 0.0, if hot { BRASS_BRIGHT } else { BRASS });
        p.rect_stroke(
            rect.shrink(3.0 * scale),
            0.0,
            Stroke::new(scale, Color32::from_black_alpha(94)),
            egui::StrokeKind::Inside,
        );
    } else {
        if !compact || hot {
            p.rect_filled(
                rect,
                0.0,
                if hot {
                    Color32::from_rgba_unmultiplied(107, 77, 41, 180)
                } else {
                    Color32::from_rgba_unmultiplied(34, 43, 52, 207)
                },
            );
        }
        p.hline(
            rect.x_range(),
            rect.bottom(),
            Stroke::new(1.0, BRASS.gamma_multiply(if hot { 0.95 } else { 0.27 })),
        );
    }
    let x = if let MenuRow::Practice(index) = row {
        p.text(
            rect.left_center() + vec2(19.0 * scale, 0.0),
            Align2::LEFT_CENTER,
            format!("{:02}", index + 1),
            egui::FontId::monospace(12.0 * scale),
            BRASS,
        );
        52.0
    } else {
        19.0
    };
    let font = if matches!(row, MenuRow::Practice(_)) {
        egui::FontId::proportional(16.0 * scale)
    } else {
        display_font(ui.ctx(), if compact { 13.0 * scale } else { 17.0 * scale })
    };
    p.text(
        rect.left_center() + vec2((x + t * 4.0) * scale, 0.0),
        Align2::LEFT_CENTER,
        label,
        font,
        fg,
    );
    if !compact || hot {
        let tip = rect.right_center() - vec2((19.0 - t * 4.0) * scale, 0.0);
        p.add(egui::Shape::line(
            vec![
                tip - vec2(5.0, 5.0) * scale,
                tip,
                tip - vec2(5.0, -5.0) * scale,
            ],
            Stroke::new(2.0 * scale, if primary { fg } else { BRASS }),
        ));
    }
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

/// Leave the right side of the bay clear for the live Tactical Frame.
pub fn draw_title_menu(ctx: &egui::Context, story_save: Option<StorySaveSummary>) -> TitleAction {
    let mut action = TitleAction::None;
    if graphics_open(ctx) {
        return action;
    }
    let screen = ctx.content_rect();
    let scale = (screen.width() / 1190.0)
        .min(screen.height() / 700.0)
        .clamp(0.68, 1.65);
    title_scrim(ctx);
    egui::Area::new(egui::Id::unique("title_menu_panel"))
        .anchor(egui::Align2::LEFT_CENTER, [screen.width() * 0.053, 0.0])
        .movable(false)
        .fade_in(false)
        .show(ctx, |ui| {
            ui.set_width(342.0 * scale);
            ui.set_max_height(screen.height() * 0.94);
            ui.spacing_mut().item_spacing.y = 4.0 * scale;
            egui::ScrollArea::vertical()
                .max_height(screen.height() * 0.94)
                .show(ui, |ui| {
                    draw_wordmark(ui, scale);
                    ui.add_space(10.0 * scale);
                    if title_button(ui, "OPERATION MILLRACE", MenuRow::Primary, scale) {
                        action = TitleAction::OpenMillrace;
                    }
                    if title_button(ui, "FRAME DEPLOYMENT", MenuRow::Standard, scale) {
                        action = TitleAction::OpenDeployment;
                    }
                    if let Some(save) = story_save {
                        ui.label(
                            egui::RichText::new(format!(
                                "{}  /  KNOX BOND {}",
                                save.stage.title(),
                                save.bond_level
                            ))
                            .size(12.0 * scale)
                            .color(BRASS),
                        );
                        if title_button(ui, "CONTINUE CAMPAIGN", MenuRow::Standard, scale) {
                            action = TitleAction::ContinueStory;
                        }
                        if title_button(ui, "NEW CAMPAIGN", MenuRow::Standard, scale) {
                            action = TitleAction::NewStoryCampaign;
                        }
                    } else if title_button(ui, "SOLO STORY MODE", MenuRow::Standard, scale) {
                        action = TitleAction::NewStoryCampaign;
                    }
                    if title_button(ui, "MULTIPLAYER SKIRMISH", MenuRow::Standard, scale) {
                        action = TitleAction::OpenMultiplayerModal;
                    }
                    if title_button(ui, "BARN HANGAR FOUNDRY", MenuRow::Standard, scale) {
                        action = TitleAction::OpenBarnHangarFoundry;
                    }
                    ui.add_space(16.0 * scale);
                    ui.label(
                        egui::RichText::new("PRACTICE SECTORS")
                            .font(display_font(ctx, 12.0 * scale))
                            .extra_letter_spacing(1.6 * scale)
                            .color(BRASS),
                    );
                    for (index, sector) in DeploymentSector::ALL.into_iter().enumerate() {
                        let label = match sector {
                            DeploymentSector::Courtyard => "Colonial Courtyard",
                            DeploymentSector::ConcordValley => "Concord Valley",
                            DeploymentSector::CoastalStarFort => "Coastal Star-Fort",
                        };
                        if title_button(ui, label, MenuRow::Practice(index), scale) {
                            action = TitleAction::PracticeSector(sector);
                        }
                    }
                    ui.add_space(14.0 * scale);
                    ui.columns(2, |cols| {
                        if title_button(&mut cols[0], "GRAPHICS", MenuRow::Exit, scale) {
                            show_graphics(ctx);
                        }
                        if title_button(&mut cols[1], "QUIT", MenuRow::Exit, scale) {
                            action = TitleAction::Quit;
                        }
                    });
                });
        });
    action
}

fn graphics_open(ctx: &egui::Context) -> bool {
    ctx.data(|data| {
        data.get_temp::<bool>(egui::Id::unique("graphics_open"))
            .unwrap_or_default()
    })
}

fn show_graphics(ctx: &egui::Context) {
    ctx.data_mut(|data| data.insert_temp(egui::Id::unique("graphics_open"), true));
}

/// Escape closes the settings before the enclosing pause menu.
pub fn dismiss_graphics(ctx: &egui::Context) -> bool {
    let open = graphics_open(ctx);
    if open {
        ctx.data_mut(|data| data.remove::<bool>(egui::Id::unique("graphics_open")));
    }
    open
}

fn graphics_choices(ui: &mut egui::Ui, names: &[&str], current: u32) -> Option<u32> {
    let mut selection = None;
    ui.horizontal(|ui| {
        let width = (ui.available_width() + ui.spacing().item_spacing.x) / names.len() as f32
            - ui.spacing().item_spacing.x;
        for (index, name) in names.iter().enumerate() {
            let active = current == index as u32;
            let color = if active {
                egui::Color32::from_rgb(23, 26, 31)
            } else {
                PARCHMENT
            };
            let fill = if active {
                BRASS
            } else {
                egui::Color32::from_rgb(34, 43, 52)
            };
            let text = egui::RichText::new(*name)
                .font(display_font(ui.ctx(), 13.0))
                .color(color);
            let option = egui::Button::new(text).corner_radius(0.0).fill(fill);
            if ui.add_sized([width, 31.0], option).clicked() {
                selection = Some(index as u32);
            }
        }
    });
    selection
}

fn graphics_row(ui: &mut egui::Ui, name: &str, choices: &[&str], current: u32) -> Option<u32> {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(name).size(15.0).color(PARCHMENT));
        let width = if choices.len() > 2 { 186.0 } else { 144.0 };
        let size = egui::vec2(width, 31.0);
        ui.add_space((ui.available_width() - size.x - ui.spacing().item_spacing.x).max(0.0));
        ui.allocate_ui_with_layout(size, egui::Layout::top_down(egui::Align::Min), |ui| {
            graphics_choices(ui, choices, current)
        })
        .inner
    })
    .inner
}

fn graphics_toggle(ui: &mut egui::Ui, name: &str, value: &mut bool) {
    if let Some(index) = graphics_row(ui, name, &["OFF", "ON"], u32::from(*value)) {
        *value = index != 0;
    }
}

/// Keep the live scene visible at the right for an immediate comparison.
pub fn draw_graphics(ctx: &egui::Context, settings: &mut GraphicsSettings) {
    if !graphics_open(ctx) {
        return;
    }
    let screen = ctx.content_rect();
    draw_dim_scrim(ctx, "graphics_scrim");
    let area = egui::Area::new(egui::Id::unique("graphics_panel"))
        .order(egui::Order::Foreground)
        .anchor(egui::Align2::LEFT_CENTER, [screen.width() * 0.05, 0.0])
        .movable(false)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(modal_bg())
                .stroke(egui::Stroke::new(1.0, BRASS))
                .inner_margin(22)
                .show(ui, |ui| {
                    ui.set_width((screen.width() - 76.0).clamp(300.0, 392.0));
                    ui.set_max_height((screen.height() - 78.0).max(64.0));
                    ui.spacing_mut().item_spacing = egui::vec2(6.0, 5.0);
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        ui.label(
                            egui::RichText::new("GRAPHICS")
                                .font(display_font(ctx, 25.0))
                                .color(BRASS_BRIGHT),
                        );
                        ui.colored_label(
                            MUTED,
                            "Changes apply immediately. Ultra needs a fast GPU.",
                        );
                        let presets = GraphicsSettings::PRESETS;
                        let preset = presets.iter().position(|(_, p)| p == settings);
                        ui.colored_label(
                            BRASS,
                            if preset.is_some() {
                                "QUALITY PRESET"
                            } else {
                                "QUALITY PRESET  /  CUSTOM"
                            },
                        );
                        let labels = presets.map(|(name, _)| name);
                        let current = preset.unwrap_or(presets.len()) as u32;
                        if let Some(index) = graphics_choices(ui, &labels, current) {
                            *settings = presets[index as usize].1;
                        }
                        ui.separator();
                        let reflections = u32::from(settings.reflections)
                            + u32::from(settings.enhanced_reflections);
                        if let Some(index) =
                            graphics_row(ui, "Reflections", &["OFF", "HIGH", "ULTRA"], reflections)
                        {
                            settings.reflections = index != 0;
                            settings.enhanced_reflections = index == 2;
                        }
                        graphics_toggle(
                            ui,
                            "Global illumination",
                            &mut settings.global_illumination,
                        );
                        ui.separator();
                        ui.colored_label(PARCHMENT, "Shadows");
                        if let Some(index) =
                            graphics_choices(ui, &["OFF", "NEAR", "FAR", "ULTRA"], settings.shadows)
                        {
                            settings.shadows = index;
                        }
                        ui.colored_label(PARCHMENT, "Particle density");
                        if let Some(index) =
                            graphics_choices(ui, &["OFF", "MEDIUM", "HIGH"], settings.particles)
                        {
                            settings.particles = index;
                        }
                        ui.separator();
                        graphics_toggle(ui, "Bloom", &mut settings.bloom);
                        graphics_toggle(ui, "Ambient occlusion", &mut settings.ambient_occlusion);
                        graphics_toggle(ui, "Anti-aliasing", &mut settings.antialiasing);
                        graphics_toggle(ui, "Color grading", &mut settings.grading);
                        graphics_toggle(ui, "Armor detail", &mut settings.armor_detail);
                        graphics_toggle(ui, "Surface depth", &mut settings.surface_depth);
                        ui.add_space(9.0);
                        if menu_button(ui, "BACK").clicked() {
                            dismiss_graphics(ctx);
                        }
                    });
                });
        });
    ctx.move_to_top(area.response.layer_id);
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
            egui::RichText::new("Host Steam Room requires the Steam desktop client.").color(MUTED),
        );
    } else if host_btn.clicked() {
        *action = MultiplayerModalAction::HostSteamRoom;
    }

    if let Some(code) = &modal.active_room_code {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("ACTIVE ROOM CODE:")
                    .size(11.0)
                    .color(MUTED),
            );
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
                        let has_steam_room_code =
                            modal.active_room_code.as_deref().is_some_and(|c| {
                                matches!(RoomCode::parse(c), Ok(RoomCode::SteamP2P(_)))
                            });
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
    if submit && let Some(code) = submit_room_code(modal) {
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
                        egui::RichText::new(format!(
                            "  Frame: {}",
                            p.selected_frame.display_name()
                        ))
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
            let text =
                egui::RichText::new(format!("{} ({})", kind.display_name(), kind.role().label()))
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
                egui::RichText::new("Orbital Crown Tactical Frames always deploy factory-new.")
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
                egui::Button::new(egui::RichText::new(ready_label).size(13.0).strong().color(
                    if state.local_ready {
                        WARN_AMBER
                    } else {
                        OK_GREEN
                    },
                ))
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
                egui::Button::new(
                    egui::RichText::new("LEAVE LOBBY")
                        .size(13.0)
                        .color(PARCHMENT),
                )
                .fill(egui::Color32::from_rgba_unmultiplied(24, 28, 40, 220))
                .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(112, 98, 72))),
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
    if graphics_open(ctx) {
        return action;
    }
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
                                egui::RichText::new(format!("ROOM CODE: {code}")).color(SKY_CYAN),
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
                    ui.columns(2, |cols| {
                        if menu_button_secondary(&mut cols[0], "GRAPHICS").clicked() {
                            show_graphics(ctx);
                        }
                        if menu_button_secondary(&mut cols[1], "QUIT").clicked() {
                            action = PauseAction::Quit;
                        }
                    });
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
pub fn draw_toast(ctx: &egui::Context, msg: &str, cockpit: bool) {
    egui::Area::new(egui::Id::unique("toast"))
        .order(egui::Order::Tooltip)
        .anchor(
            egui::Align2::CENTER_BOTTOM,
            [
                0.0,
                if cockpit {
                    -0.23 * ctx.content_rect().height()
                } else {
                    -48.0
                },
            ],
        )
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(egui::Color32::from_rgba_unmultiplied(36, 28, 20, 215))
                .stroke(egui::Stroke::new(
                    1.0,
                    egui::Color32::from_rgb(228, 186, 102),
                ))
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
        egui::Button::new(
            egui::RichText::new(label)
                .size(14.0)
                .strong()
                .color(BRASS_BRIGHT),
        )
        .fill(egui::Color32::from_rgba_unmultiplied(36, 44, 64, 235))
        .stroke(egui::Stroke::new(1.0, BRASS)),
    )
}

fn menu_button_secondary(ui: &mut egui::Ui, label: &str) -> egui::Response {
    ui.add_sized(
        [ui.available_width(), 28.0],
        egui::Button::new(egui::RichText::new(label).size(13.0).color(PARCHMENT))
            .fill(egui::Color32::from_rgba_unmultiplied(24, 28, 40, 220))
            .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(112, 98, 72))),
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

    /// Let egui size its areas before checking the visible, clickable labels.
    fn visible_label(
        ctx: &egui::Context,
        text: &str,
        mut draw: impl FnMut(&egui::Context),
    ) -> egui::Pos2 {
        let mut pass = || {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1280.0, 720.0),
                    )),
                    ..Default::default()
                },
                |ui| draw(ui.ctx()),
            );
            out.textures_delta.clear();
            out.shapes
        };
        let _ = pass();
        let _ = pass();
        for clipped in pass() {
            if let egui::Shape::Text(shape) = clipped.shape
                && shape.galley.text() == text
            {
                let rect = shape.visual_bounding_rect();
                assert!(clipped.clip_rect.contains_rect(rect), "clipped {text}");
                return rect.center();
            }
        }
        panic!("missing {text}");
    }

    #[test]
    fn operation_is_available_with_or_without_campaign_progress() {
        for save in [None, Some(StorySaveSummary {
            stage: StoryStage::Mission2ConcordDefense,
            bond_level: 3,
        })] {
            let ctx = egui::Context::default();
            ctx.set_fonts(crate::fonts::game_fonts());
            let mut action = TitleAction::None;
            let mut menu = |ctx: &egui::Context| action = draw_title_menu(ctx, save);
            let pos = visible_label(&ctx, "OPERATION MILLRACE", &mut menu);
            click_at(&ctx, pos, &mut menu);
            assert_eq!(action, TitleAction::OpenMillrace);
        }
    }

    #[test]
    fn practice_deploys_the_selected_chassis_sector_and_starting_position() {
        use crate::deployment::{Action, Deck};
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::fonts::game_fonts());
        let mut title = TitleAction::None;
        let mut menu = |ctx: &egui::Context| title = draw_title_menu(ctx, None);
        let pos = visible_label(&ctx, "FRAME DEPLOYMENT", &mut menu);
        click_at(&ctx, pos, &mut menu);
        assert_eq!(title, TitleAction::OpenDeployment);

        let mut deck = Deck::default();
        let variants = orbital_rebellion_engine::FrameVariantCatalog::default();
        let mut action = Action::None;
        let mut draw = |ctx: &egui::Context| action = deck.draw(ctx, &variants);
        for label in ["AEGIS MK.IV", "CONCORD VALLEY", "ON FOOT", "DEPLOY"] {
            let pos = visible_label(&ctx, label, &mut draw);
            click_at(&ctx, pos, &mut draw);
        }
        assert_eq!(action, Action::Deploy);
        assert_eq!(deck.kind, FrameModelKind::Aegis);
        assert_eq!(deck.sector, DeploymentSector::ConcordValley);
        assert!(!deck.aboard && !deck.yard);
    }

    #[test]
    fn graphics_can_be_opened_from_a_saved_campaign_and_changed_live() {
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::fonts::game_fonts());
        let save = Some(StorySaveSummary {
            stage: StoryStage::Mission2ConcordDefense,
            bond_level: 3,
        });
        let mut settings = GraphicsSettings::default();
        {
            let mut draw = |ctx: &egui::Context| {
                assert_eq!(draw_title_menu(ctx, save), TitleAction::None);
                draw_graphics(ctx, &mut settings);
            };
            let pos = visible_label(&ctx, "GRAPHICS", &mut draw);
            click_at(&ctx, pos, &mut draw);
            assert!(graphics_open(&ctx));
            let pos = visible_label(&ctx, "LOW", &mut draw);
            click_at(&ctx, pos, &mut draw);
            let pos = visible_label(&ctx, "NEAR", &mut draw);
            click_at(&ctx, pos, &mut draw);
        }
        assert_eq!(settings.shadows, 1);
        assert_eq!(settings.particles, 0);
        assert!(!settings.bloom && !settings.antialiasing && !settings.grading);
        assert!(!settings.ambient_occlusion && !settings.reflections && !settings.armor_detail);
        assert!(!settings.surface_depth);
        assert!(dismiss_graphics(&ctx));
        assert!(!dismiss_graphics(&ctx));
    }

    #[test]
    fn ultra_reflections_can_be_disabled_while_keeping_indirect_light() {
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::fonts::game_fonts());
        let mut settings = GraphicsSettings::default();
        show_graphics(&ctx);
        let select = |label: &str, settings: &mut GraphicsSettings| {
            let mut draw = |ctx: &egui::Context| draw_graphics(ctx, settings);
            let pos = visible_label(&ctx, label, &mut draw);
            click_at(&ctx, pos, &mut draw);
        };
        select("ULTRA", &mut settings);
        assert_eq!(settings, GraphicsSettings::capture_preset("ultra").unwrap());
        // Reflections are the first row after the preset buttons.
        select("OFF", &mut settings);
        assert!(!settings.reflections && !settings.enhanced_reflections);
        assert!(settings.global_illumination);
        assert_eq!(settings.shadows, 3);
        select("FAR", &mut settings);
        assert_eq!(settings.shadows, 2);
        assert!(settings.global_illumination);
        visible_label(&ctx, "QUALITY PRESET  /  CUSTOM", |ctx| {
            draw_graphics(ctx, &mut settings)
        });
        select("HIGH", &mut settings);
        assert_eq!(settings, GraphicsSettings::default());
        select("BACK", &mut settings);
        assert!(!graphics_open(&ctx));
    }

    #[test]
    fn foundry_shows_both_arms_and_allows_a_salvage_refit() {
        use orbital_rebellion_engine::{
            BarnHangarProfile, FrameTuning, FrameVariantCatalog, LimbSocket,
        };
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::fonts::game_fonts());
        let variants = FrameVariantCatalog::default();
        let tuning = FrameTuning::default();
        let mut profile = BarnHangarProfile::starter(FrameModelKind::Minuteman, &variants);
        let mut refitted = false;
        {
            let mut draw = |ctx: &egui::Context| {
                let res =
                    crate::hangar_ui::draw_barn_hangar_ui(ctx, &mut profile, &variants, &tuning);
                refitted |= res.loadout_changed;
            };
            visible_label(&ctx, "RIGHT ARM", &mut draw);
            visible_label(&ctx, "LEFT ARM", &mut draw);
            let pos = visible_label(&ctx, "SALVAGE", &mut draw);
            click_at(&ctx, pos, &mut draw);
            let pos = visible_label(&ctx, "REFIT", &mut draw);
            click_at(&ctx, pos, &mut draw);
        }
        assert!(refitted);
        assert_eq!(
            profile
                .active_loadout
                .socket(LimbSocket::RightArm)
                .origin_kind,
            FrameModelKind::Arbalest
        );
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
        assert!(
            !underlying_clicked,
            "match ended scrim must block underlying clicks"
        );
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
