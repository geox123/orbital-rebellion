use orbital_rebellion_engine::{
    BarnHangarProfile, DeploymentSector, EffectiveFrameStats, Faction, FrameTuning,
    FrameVariantCatalog, FrameWeaponKind, LimbSocket, REPAIR_SCRAP_COST, ReactorKind,
    SalvagedPartId,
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
            draw_header(ui, profile);
            ui.separator();
            draw_socket_rows(ui, profile);
            ui.separator();
            draw_refit_selectors(ui, profile, tuning, &mut res);
            ui.separator();
            draw_effective_stats(ui, profile, stats, &mut res);
            ui.separator();
            draw_salvage_inventory(ui, profile, &mut res);
            ui.separator();
            draw_deploy_footer(ui, profile, &mut res);
        });

    res
}

fn draw_header(ui: &mut egui::Ui, profile: &BarnHangarProfile) {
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
}

fn draw_socket_rows(ui: &mut egui::Ui, profile: &BarnHangarProfile) {
    ui.label("SOCKET INTEGRITY & FACTION ORIGIN");
    for s in profile.active_loadout.sockets {
        let (eff_dur, eff_max) = profile.active_loadout.effective_socket_durability(s);
        let ratio = if eff_max <= 1e-4 {
            0.0
        } else {
            (eff_dur / eff_max).clamp(0.0, 1.0)
        };
        let faction_col = match s.faction() {
            Faction::ContinentalMilitia => egui::Color32::from_rgb(122, 184, 240),
            Faction::OrbitalCrown => egui::Color32::from_rgb(236, 178, 92),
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
                .text(format!("{eff_dur:.0}/{eff_max:.0}")),
        );
    }
}

fn draw_refit_selectors(
    ui: &mut egui::Ui,
    profile: &mut BarnHangarProfile,
    tuning: &FrameTuning,
    res: &mut HangarUiResult,
) {
    ui.horizontal_wrapped(|ui| {
        ui.label("REACTOR:");
        for r in ReactorKind::ALL {
            let unlocked = profile.unlocked_reactors.contains(&r);
            let selected = profile.active_loadout.reactor == r;
            let resp = ui.add_enabled(unlocked, egui::Button::selectable(selected, r.display_name()));
            if resp.clicked() && !selected && profile.set_reactor(r) {
                res.loadout_changed = true;
            }
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.label("PRIMARY:");
        for w in FrameWeaponKind::ALL {
            let unlocked = profile.unlocked_weapons.contains(&w);
            let selected = profile.active_loadout.primary_weapon == w;
            let label = tuning.weapon_spec(w).display_name;
            let resp = ui.add_enabled(unlocked, egui::Button::selectable(selected, label));
            if resp.clicked() && !selected && profile.set_primary_weapon(w) {
                res.loadout_changed = true;
            }
        }
    });
}

fn draw_effective_stats(
    ui: &mut egui::Ui,
    profile: &mut BarnHangarProfile,
    stats: EffectiveFrameStats,
    res: &mut HangarUiResult,
) {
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
    let can_repair = profile.salvage_scrap >= REPAIR_SCRAP_COST;
    let label = format!("REPAIR ALL SOCKETS ({REPAIR_SCRAP_COST} SCRAP)");
    if ui.add_enabled(can_repair, egui::Button::new(label)).clicked() && profile.repair_chassis() {
        res.loadout_changed = true;
    }
}

fn draw_salvage_inventory(
    ui: &mut egui::Ui,
    profile: &mut BarnHangarProfile,
    res: &mut HangarUiResult,
) {
    ui.label(format!(
        "SALVAGED PARTS ({})",
        profile.salvage_inventory.len()
    ));
    let mut swap_id: Option<SalvagedPartId> = None;
    egui::ScrollArea::vertical()
        .max_height(150.0)
        .show(ui, |ui| {
            for entry in &profile.salvage_inventory {
                let p = entry.part;
                ui.horizontal(|ui| {
                    ui.label(format!(
                        "{} · [{}] {} ({:.0}/{:.0})",
                        socket_label(p.socket),
                        p.origin_kind.faction().short_label(),
                        p.origin_kind.display_name(),
                        p.durability,
                        p.max_durability
                    ));
                    if ui.small_button("REFIT").clicked() {
                        swap_id = Some(entry.id);
                    }
                });
            }
        });
    if let Some(id) = swap_id
        && profile.swap_socket_from_salvage(id).is_ok()
    {
        res.loadout_changed = true;
    }
}

fn draw_deploy_footer(
    ui: &mut egui::Ui,
    profile: &mut BarnHangarProfile,
    res: &mut HangarUiResult,
) {
    ui.horizontal(|ui| {
        for sector in DeploymentSector::ALL {
            if ui.button(format!("DEPLOY: {}", sector.display_name())).clicked() {
                profile.selected_sector = sector;
                res.deploy_sector = Some(sector);
            }
        }
        if ui.button("CLOSE").clicked() {
            res.close_requested = true;
        }
    });
}
