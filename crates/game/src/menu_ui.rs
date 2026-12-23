use glam::Vec3;
use orbital_rebellion_engine::{DeploymentSector, StoryStage};

use crate::renderer::CameraView;

/// Top-level application screen state separating the live 3D launcher, lobby, play, and pause flows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppScreen {
    TitleMenu,
    MultiplayerModal,
    Playing,
    Paused,
}

/// Lightweight summary of an existing `saves/story_campaign.ron` file cached for the Title Screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StorySaveSummary {
    pub stage: StoryStage,
    pub bond_level: u8,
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MultiplayerModalAction {
    None,
    Back,
}

/// User action emitted by the `[Esc]` Pause Menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PauseAction {
    None,
    Resume,
    CopyRoomCode(String),
    ReturnToTitle,
    Quit,
}

const BRASS: egui::Color32 = egui::Color32::from_rgb(236, 194, 102);
const BRASS_BRIGHT: egui::Color32 = egui::Color32::from_rgb(250, 222, 138);
const PARCHMENT: egui::Color32 = egui::Color32::from_rgb(238, 228, 204);
const MUTED: egui::Color32 = egui::Color32::from_rgb(174, 174, 168);
const SKY_CYAN: egui::Color32 = egui::Color32::from_rgb(132, 212, 244);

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

/// Draws the Multiplayer Skirmish modal placeholder while Steam / Room Code controls are in progress.
pub fn draw_multiplayer_modal(ctx: &egui::Context) -> MultiplayerModalAction {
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
                .inner_margin(egui::Margin::symmetric(30, 24))
                .show(ui, |ui| {
                    ui.set_width(380.0);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            egui::RichText::new("MULTIPLAYER SKIRMISH")
                                .size(22.0)
                                .strong()
                                .color(SKY_CYAN),
                        );
                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new(
                                "Steam Friends and Room Code controls are coming next.",
                            )
                            .color(PARCHMENT),
                        );
                        ui.add_space(6.0);
                        ui.small(
                            egui::RichText::new(
                                "Direct CLI launches (--net-host / --net-join / --net-steam-*) remain available.",
                            )
                            .color(MUTED),
                        );
                        ui.add_space(16.0);
                        if menu_button(ui, "BACK").clicked() {
                            action = MultiplayerModalAction::Back;
                        }
                    });
                });
        });
    ctx.move_to_top(area.response.layer_id);

    action
}

/// Draws the centered `[Esc]` Pause Menu. `Copy Room Code` appears only when `room_code` is `Some`.
pub fn draw_pause_menu(ctx: &egui::Context, room_code: Option<&str>) -> PauseAction {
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
            pause_action = draw_pause_menu(ctx, None);
        });
        assert!(
            !underlying_clicked,
            "pause scrim must block clicks to underlying HUD"
        );
        assert_eq!(pause_action, PauseAction::None);

        // Clicking the pause panel after clicking the scrim must still trigger RESUME.
        let panel_resume_pos = egui::pos2(640.0, 345.0);
        click_at(&ctx, panel_resume_pos, |ctx| {
            pause_action = draw_pause_menu(ctx, None);
        });
        assert_eq!(pause_action, PauseAction::Resume);
    }
}
