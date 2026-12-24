use glam::Vec3;
use orbital_rebellion_engine::{
    CapturePointId, ChassisPowerState, Faction, FrameSnapshot, KnoxPosture, MatchOutcome,
    RespawnSectorChoice, SkirmishSnapshot, TacticalCommand,
};

const MAP_MIN_X: f32 = -105.0;
const MAP_MAX_X: f32 = 105.0;
const MAP_MIN_Z: f32 = -85.0;
const MAP_MAX_Z: f32 = 85.0;
const CREEK_WORLD_X: f32 = -36.0;

pub struct TacticalMapUiResult {
    pub commands: Vec<TacticalCommand>,
    pub pip_focus: Vec3,
    pub close_requested: bool,
}

/// Draws the overhead tactical command map for *Concord Valley* with live unit markers,
/// abandoned boardable **Chassis**, squad/Knox order controls, respawn **Sector** selection,
/// and the throttled `480×270` 10 Hz picture-in-picture live preview.
pub fn draw_tactical_map(
    ctx: &egui::Context,
    skirmish: &SkirmishSnapshot,
    pilot_pos: Vec3,
    frames: &[FrameSnapshot],
    pip_texture_id: egui::TextureId,
    current_focus: Vec3,
    orders: Option<&crate::millrace::Orders>,
) -> TacticalMapUiResult {
    let mut commands = Vec::new();
    let mut pip_focus = current_focus;
    let mut close_requested = false;

    egui::Window::new("CONCORD VALLEY — TACTICAL COMMAND")
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .collapsible(false)
        .resizable(false)
        .fixed_size(egui::vec2(860.0, 480.0))
        .show(ctx, |ui| {
            // Top faction ticket bars.
            ui.horizontal(|ui| {
                ui.colored_label(
                    egui::Color32::from_rgb(130, 178, 255),
                    orders.map_or_else(
                        || format!("CONTINENTAL MILITIA: {:.0}", skirmish.militia_tickets),
                        |o| format!("MILLRACE   /   {}", o.title),
                    ),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("CLOSE [TAB]").clicked() {
                        close_requested = true;
                    }
                    ui.colored_label(
                        egui::Color32::from_rgb(245, 110, 110),
                        orders.map_or_else(
                            || format!("ORBITAL CROWN: {:.0}", skirmish.crown_tickets),
                            |o| format!("{:02}:{:02}", o.seconds / 60, o.seconds % 60),
                        ),
                    );
                });
            });
            if let MatchOutcome::Victory { winner } = skirmish.outcome {
                ui.colored_label(
                    egui::Color32::from_rgb(255, 224, 130),
                    format!("MATCH COMPLETE — {} VICTORY", winner.label()),
                );
            }
            ui.separator();

            ui.horizontal(|ui| {
                // Left: overhead 2D tactical projection canvas.
                let map_size = egui::vec2(460.0, 390.0);
                let (rect, resp) = ui.allocate_exact_size(map_size, egui::Sense::click());
                let painter = ui.painter_at(rect);
                painter.rect_filled(rect, 4.0, egui::Color32::from_rgb(24, 30, 26));
                painter.rect_stroke(
                    rect,
                    4.0,
                    egui::Stroke::new(1.5, egui::Color32::from_rgb(120, 108, 86)),
                    egui::StrokeKind::Inside,
                );

                // Project world X in [-105, 105], Z in [-85, 85] onto the tactical canvas.
                let world_to_map = |p: Vec3| {
                    let tx = ((p.x - MAP_MIN_X) / (MAP_MAX_X - MAP_MIN_X)).clamp(0.0, 1.0);
                    let tz = ((p.z - MAP_MIN_Z) / (MAP_MAX_Z - MAP_MIN_Z)).clamp(0.0, 1.0);
                    egui::pos2(rect.left() + tx * rect.width(), rect.top() + tz * rect.height())
                };

                // Creek & road guides.
                let road_y = world_to_map(Vec3::ZERO).y;
                painter.line_segment(
                    [egui::pos2(rect.left() + 30.0, road_y), egui::pos2(rect.right() - 30.0, road_y)],
                    egui::Stroke::new(4.0, egui::Color32::from_rgb(82, 68, 52)),
                );
                let creek_x = world_to_map(Vec3::new(CREEK_WORLD_X, 0.0, 0.0)).x;
                painter.line_segment(
                    [egui::pos2(creek_x, rect.top() + 8.0), egui::pos2(creek_x, rect.bottom() - 8.0)],
                    egui::Stroke::new(5.0, egui::Color32::from_rgb(44, 86, 118)),
                );

                // Capture zones [A], [B], [C].
                for zone in &skirmish.zones {
                    let c = world_to_map(zone.position);
                    let color = match zone.owner {
                        Some(Faction::ContinentalMilitia) => egui::Color32::from_rgb(90, 155, 255),
                        Some(Faction::OrbitalCrown) => egui::Color32::from_rgb(235, 82, 82),
                        None => egui::Color32::from_rgb(220, 204, 156),
                    };
                    painter.circle_filled(c, 22.0, color.linear_multiply(0.22));
                    painter.circle_stroke(c, 22.0, egui::Stroke::new(2.0, color));
                    painter.text(
                        c,
                        egui::Align2::CENTER_CENTER,
                        zone.id.label(),
                        egui::FontId::monospace(14.0),
                        color,
                    );
                }

                // Infantry bots (small dots).
                for inf in &skirmish.infantry {
                    if !inf.alive {
                        continue;
                    }
                    let c = world_to_map(inf.position);
                    let col = match inf.faction {
                        Faction::ContinentalMilitia => egui::Color32::from_rgb(100, 175, 255),
                        Faction::OrbitalCrown => egui::Color32::from_rgb(245, 95, 95),
                    };
                    painter.circle_filled(c, 3.0, col);
                }

                // Active & abandoned boardable Chassis markers.
                for f in frames {
                    let c = world_to_map(f.position);
                    let (col, glyph) = if matches!(f.power, ChassisPowerState::Inert) {
                        (egui::Color32::from_rgb(245, 200, 82), "◇")
                    } else if f.kind.faction() == Faction::ContinentalMilitia {
                        (egui::Color32::from_rgb(120, 210, 255), "◆")
                    } else {
                        (egui::Color32::from_rgb(255, 118, 118), "◆")
                    };
                    painter.text(
                        c,
                        egui::Align2::CENTER_CENTER,
                        glyph,
                        egui::FontId::monospace(12.0),
                        col,
                    );
                }

                // Player Pilot marker.
                let pp = world_to_map(pilot_pos);
                painter.circle_filled(pp, 5.5, egui::Color32::from_rgb(255, 238, 120));
                painter.circle_stroke(pp, 7.5, egui::Stroke::new(1.5, egui::Color32::BLACK));

                if resp.clicked()
                    && let Some(pos) = resp.interact_pointer_pos()
                {
                    let wx = MAP_MIN_X + ((pos.x - rect.left()) / rect.width()) * (MAP_MAX_X - MAP_MIN_X);
                    let wz = MAP_MIN_Z + ((pos.y - rect.top()) / rect.height()) * (MAP_MAX_Z - MAP_MIN_Z);
                    pip_focus = Vec3::new(wx, 0.0, wz);
                }

                ui.add_space(10.0);

                // Right: 480x270 10 Hz PiP preview + Orders + Respawn Sector selector.
                ui.vertical(|ui| {
                    ui.label("RECON FEED (480×270 @ 10 Hz)");
                    ui.image((pip_texture_id, egui::vec2(360.0, 202.0)));
                    ui.add_space(6.0);

                    ui.label("SQUAD OBJECTIVE:");
                    ui.horizontal(|ui| {
                        for id in CapturePointId::ALL {
                            let selected = skirmish.ordered_objective == id;
                            if ui.selectable_label(selected, format!("[{}]", id.label())).clicked() {
                                commands.push(TacticalCommand::OrderSquadObjective(id));
                                if let Some(z) = skirmish.zones.iter().find(|z| z.id == id) {
                                    pip_focus = z.position;
                                }
                            }
                        }
                    });

                    ui.add_space(4.0);
                    ui.label("KNOX PARTNER ORDER:");
                    ui.horizontal_wrapped(|ui| {
                        for posture in [
                            KnoxPosture::Follow,
                            KnoxPosture::Guard,
                            KnoxPosture::Suppress,
                            KnoxPosture::Hold,
                            KnoxPosture::Embark,
                        ] {
                            if ui.small_button(posture.label()).clicked() {
                                commands.push(TacticalCommand::OrderPartnerPosture(posture));
                            }
                        }
                    });

                    ui.add_space(4.0);
                    ui.label("RESPAWN SECTOR:");
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .selectable_label(
                                skirmish.selected_respawn == RespawnSectorChoice::HomeBase,
                                "BASE",
                            )
                            .clicked()
                        {
                            commands.push(TacticalCommand::SelectRespawn(
                                RespawnSectorChoice::HomeBase,
                            ));
                        }
                        for zone in &skirmish.zones {
                            let owned = zone.owner == Some(skirmish.pilot_faction);
                            let choice = RespawnSectorChoice::Zone(zone.id);
                            ui.add_enabled_ui(owned, |ui| {
                                if ui
                                    .selectable_label(
                                        skirmish.selected_respawn == choice,
                                        format!("ZONE {}", zone.id.label()),
                                    )
                                    .clicked()
                                {
                                    commands.push(TacticalCommand::SelectRespawn(choice));
                                }
                            });
                        }
                    });

                    ui.add_space(4.0);
                    ui.colored_label(
                        egui::Color32::from_rgb(200, 194, 178),
                        format!(
                            "Abandoned Chassis: {}  |  Pilot HP: {:.0}{}",
                            skirmish.abandoned_chassis_ids.len(),
                            skirmish.pilot_health,
                            if skirmish.pilot_downed {
                                format!(" (RESPAWN {:.1}s)", skirmish.pilot_respawn_timer)
                            } else {
                                String::new()
                            }
                        ),
                    );
                });
            });
        });

    TacticalMapUiResult {
        commands,
        pip_focus,
        close_requested,
    }
}
