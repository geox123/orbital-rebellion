use orbital_rebellion_engine::{
    BarnHangarProfile, DeploymentSector, FrameTuning, FrameVariantCatalog, FrameWeaponKind,
    LimbSocket, ReactorKind,
};

#[derive(Default)]
pub struct HangarUiResult {
    pub loadout_changed: bool,
    pub deploy_sector: Option<DeploymentSector>,
    pub close_requested: bool,
}

fn socket_label(socket: LimbSocket) -> &'static str {
    match socket {
        LimbSocket::Head => "HEAD",
        LimbSocket::LeftArm => "LEFT ARM",
        LimbSocket::RightArm => "RIGHT ARM",
        LimbSocket::LeftPauldron => "LEFT PAULDRON",
        LimbSocket::RightPauldron => "RIGHT PAULDRON",
        LimbSocket::Core => "CORE",
    }
}

/// Interactive Barn Hangar foundry overlay showing per-socket integrity bars, faction origin
/// badges, salvaged limb swaps, reactor/weapon refits, live stats, and Sector deployment.
pub fn draw_barn_hangar_ui(
    ctx: &egui::Context,
    profile: &mut BarnHangarProfile,
    variants: &FrameVariantCatalog,
    tuning: &FrameTuning,
) -> HangarUiResult {
    let mut res = HangarUiResult::default();
    let stats = profile.compute_effective_stats(variants, tuning);

    egui::Window::new("BARN HANGAR — COLONIAL FOUNDRY REFIT")
        .anchor(egui::Align2::LEFT_CENTER, [18.0, 0.0])
        .default_width(390.0)
        .resizable(false)
        .collapsible(false)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.strong(format!(
                    "CHASSIS: {}",
                    profile.active_loadout.base_kind.display_name()
                ));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.colored_label(
                        egui::Color32::from_rgb(242, 198, 112),
                        format!("SCRAP: {}", profile.salvage_scrap),
                    );
                });
            });
            ui.separator();

            ui.label("SOCKET INTEGRITY & FACTION ORIGIN");
            for s in profile.active_loadout.sockets {
                let ratio = s.integrity_ratio();
                let faction_col = match s.faction() {
                    orbital_rebellion_engine::Faction::ContinentalMilitia => {
                        egui::Color32::from_rgb(122, 184, 240)
                    }
                    orbital_rebellion_engine::Faction::OrbitalCrown => {
                        egui::Color32::from_rgb(236, 178, 92)
                    }
                };
                ui.horizontal(|ui| {
                    ui.label(format!("{:<14}", socket_label(s.socket)));
                    ui.colored_label(
                        faction_col,
                        format!(
                            "[{}] {}",
                            s.faction().short_label(),
                            s.origin_kind.display_name()
                        ),
                    );
                });
                ui.add(
                    egui::ProgressBar::new(ratio)
                        .desired_height(8.0)
                        .text(format!("{:.0}/{:.0}", s.durability, s.max_durability)),
                );
            }

            ui.separator();
            ui.horizontal(|ui| {
                ui.label("REACTOR:");
                for r in ReactorKind::ALL {
                    let selected = profile.active_loadout.reactor == r;
                    if ui.selectable_label(selected, r.display_name()).clicked() && !selected {
                        profile.set_reactor(r);
                        res.loadout_changed = true;
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label("PRIMARY:");
                for w in FrameWeaponKind::ALL {
                    let selected = profile.active_loadout.primary_weapon == w;
                    let label = tuning.weapon_spec(w).display_name;
                    if ui.selectable_label(selected, label).clicked() && !selected {
                        profile.set_primary_weapon(w);
                        res.loadout_changed = true;
                    }
                }
            });

            ui.separator();
            ui.label("EFFECTIVE COMBAT STATS");
            ui.monospace(format!(
                "Core Armor: {:.0}   Total Limb: {:.0}\nWalk: {:.1} m/s   Dash: {:.1} m/s (CD {:.2}s)\nWeapon DPS: {:.0}   Shield: {}",
                stats.max_core_armor,
                stats.total_limb_integrity,
                stats.walk_speed,
                stats.dash_speed,
                stats.dash_cooldown,
                stats.weapon_dps,
                if stats.has_offhand_shield {
                    format!("YES ({:.0}% DMG)", stats.shield_damage_multiplier * 100.0)
                } else {
                    "NO".to_string()
                }
            ));

            if ui.button("REPAIR ALL SOCKETS (25 SCRAP)").clicked() {
                profile.repair_chassis();
                res.loadout_changed = true;
            }

            ui.separator();
            ui.label(format!(
                "SALVAGED PARTS ({})",
                profile.salvage_inventory.len()
            ));
            let mut swap_id: Option<u32> = None;
            egui::ScrollArea::vertical()
                .max_height(150.0)
                .show(ui, |ui| {
                    for part in &profile.salvage_inventory {
                        ui.horizontal(|ui| {
                            ui.label(format!(
                                "{} · [{}] {} ({:.0}/{:.0})",
                                socket_label(part.socket),
                                part.origin_kind.faction().short_label(),
                                part.origin_kind.display_name(),
                                part.durability,
                                part.max_durability
                            ));
                            if ui.small_button("REFIT").clicked() {
                                swap_id = Some(part.id);
                            }
                        });
                    }
                });
            if let Some(id) = swap_id
                && profile.swap_socket_from_salvage(id).is_ok()
            {
                res.loadout_changed = true;
            }

            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("DEPLOY: COURTYARD").clicked() {
                    profile.selected_sector = DeploymentSector::Courtyard;
                    res.deploy_sector = Some(DeploymentSector::Courtyard);
                }
                if ui.button("DEPLOY: CONCORD VALLEY").clicked() {
                    profile.selected_sector = DeploymentSector::ConcordValley;
                    res.deploy_sector = Some(DeploymentSector::ConcordValley);
                }
                if ui.button("CLOSE").clicked() {
                    res.close_requested = true;
                }
            });
        });

    res
}
