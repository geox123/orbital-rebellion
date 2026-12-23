use orbital_rebellion_engine::{
    ReactorOverdriveState, StoryCampaignState, StoryMissionStatus, StoryStage,
};

#[derive(Default)]
pub struct StoryUiResult {
    pub advance_stage: bool,
    pub retry_checkpoint: bool,
    pub open_hangar: bool,
}

/// Renders the Reactor Overdrive heat/cooldown gauge for the Story `Prototype` Frame.
pub fn draw_overdrive_gauge(ctx: &egui::Context, od: ReactorOverdriveState) {
    let label = if od.is_active() {
        format!("OVERDRIVE ACTIVE ({:.1}s)", od.active_remaining)
    } else if od.cooldown_remaining > 0.0 {
        format!("OVERDRIVE VENTING ({:.1}s)", od.cooldown_remaining)
    } else {
        "OVERDRIVE READY [Z]".to_string()
    };
    egui::Area::new(egui::Id::unique("overdrive_gauge"))
        .anchor(egui::Align2::CENTER_BOTTOM, [0.0, -86.0])
        .show(ctx, |ui| {
            ui.add(
                egui::ProgressBar::new(od.heat)
                    .desired_width(220.0)
                    .text(label),
            );
        });
}

/// Renders the Coastal Star-Fort finale subtitle banner and End-Credits completion screen.
pub fn draw_finale_overlay(
    ctx: &egui::Context,
    finale: &orbital_rebellion_engine::FinaleSnapshot,
    subtitle: Option<&str>,
) {
    if let Some(line) = subtitle {
        egui::Area::new(egui::Id::unique("finale_subtitle"))
            .anchor(egui::Align2::CENTER_BOTTOM, [0.0, -128.0])
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(egui::Color32::from_rgba_unmultiplied(12, 16, 26, 232))
                    .stroke(egui::Stroke::new(
                        1.5,
                        egui::Color32::from_rgb(248, 212, 118),
                    ))
                    .corner_radius(5.0)
                    .inner_margin(egui::Margin::symmetric(18, 10))
                    .show(ui, |ui| {
                        ui.colored_label(egui::Color32::from_rgb(252, 228, 152), line);
                    });
            });
    }
    if matches!(finale.phase, orbital_rebellion_engine::FinalePhase::EndCredits { .. }) {
        egui::Area::new(egui::Id::unique("finale_end_credits"))
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(egui::Color32::from_rgba_unmultiplied(10, 12, 20, 238))
                    .stroke(egui::Stroke::new(
                        2.0,
                        egui::Color32::from_rgb(132, 206, 250),
                    ))
                    .corner_radius(6.0)
                    .inner_margin(egui::Margin::symmetric(34, 24))
                    .show(ui, |ui| {
                        ui.vertical_centered(|ui| {
                            ui.heading(
                                egui::RichText::new("ORBITAL REBELLION")
                                    .color(egui::Color32::from_rgb(248, 214, 122)),
                            );
                            ui.label("THE SKY BELONGS TO ALL OF US");
                            ui.separator();
                            ui.label("IN MEMORY OF KNOX — LANTERN CORE 01");
                            ui.label("LIBERTY PROTOTYPE XF-01 — COASTAL STAR-FORT");
                            ui.small("THANK YOU FOR PLAYING");
                        });
                    });
            });
    }
}

/// Renders the Solo Story Mode HUD card, Knox bond dialogue, and Mission Failed retry overlay.
pub fn draw_story_hud(ctx: &egui::Context, campaign: &StoryCampaignState) -> StoryUiResult {
    let mut res = StoryUiResult::default();
    let failed = matches!(campaign.status, StoryMissionStatus::MissionFailed { .. });

    egui::Area::new(egui::Id::unique("story_mode_banner"))
        .anchor(egui::Align2::LEFT_TOP, [14.0, 14.0])
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(egui::Color32::from_rgba_unmultiplied(18, 26, 44, 218))
                .stroke(egui::Stroke::new(
                    1.0,
                    egui::Color32::from_rgb(232, 186, 86),
                ))
                .corner_radius(4.0)
                .inner_margin(egui::Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.colored_label(
                        egui::Color32::from_rgb(246, 206, 114),
                        format!("SOLO STORY — {}", campaign.stage.title()),
                    );
                    ui.label(format!(
                        "KNOX BOND LV.{}  |  PROTOTYPE XF-01",
                        campaign.knox_bond_level
                    ));
                    if let Some(latest_line) = campaign.unlocked_bond_lines.last() {
                        ui.small(latest_line);
                    }
                    if !failed {
                        ui.horizontal(|ui| {
                            if campaign.stage.is_hangar_interlude()
                                && ui.small_button("OPEN HANGAR [F2]").clicked()
                            {
                                res.open_hangar = true;
                            }
                            if campaign.stage != StoryStage::CampaignCompleted
                                && campaign.stage != StoryStage::Mission3CoastalStarFort
                                && ui.small_button("CONTINUE").clicked()
                            {
                                res.advance_stage = true;
                            }
                        });
                    }
                });
        });

    if let StoryMissionStatus::MissionFailed { ref reason } = campaign.status {
        egui::Area::new(egui::Id::unique("story_mission_failed"))
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(egui::Color32::from_rgba_unmultiplied(36, 12, 14, 240))
                    .stroke(egui::Stroke::new(
                        2.0,
                        egui::Color32::from_rgb(248, 92, 88),
                    ))
                    .corner_radius(6.0)
                    .inner_margin(egui::Margin::symmetric(28, 18))
                    .show(ui, |ui| {
                        ui.heading(
                            egui::RichText::new("MISSION FAILED")
                                .color(egui::Color32::from_rgb(255, 134, 124)),
                        );
                        ui.label(reason);
                        if ui.button("RETRY CHECKPOINT").clicked() {
                            res.retry_checkpoint = true;
                        }
                    });
            });
    }

    res
}
