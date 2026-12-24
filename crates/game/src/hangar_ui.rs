use egui::{Align2, Area, Button, Color32, Frame, Id, RichText, ScrollArea, Stroke, Ui, vec2};
use orbital_rebellion_engine::{
    BarnHangarProfile, DeploymentSector, EffectiveFrameStats, Faction, FrameTuning,
    FrameVariantCatalog, FrameWeaponKind, LimbSocket, REPAIR_SCRAP_COST, ReactorKind,
};

use crate::menu_ui::display_font;

#[derive(Default)]
pub struct HangarUiResult {
    pub loadout_changed: bool,
    pub deploy_sector: Option<DeploymentSector>,
    pub close_requested: bool,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Tab {
    #[default]
    Chassis,
    Loadout,
    Salvage,
}

const BRASS: Color32 = Color32::from_rgb(240, 197, 115);
const IVORY: Color32 = Color32::from_rgb(245, 241, 225);
const SLATE: Color32 = Color32::from_rgb(24, 32, 40);
const MUTED: Color32 = Color32::from_rgb(176, 190, 199);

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

fn panel() -> Frame {
    Frame::new()
        .fill(Color32::from_rgba_unmultiplied(16, 24, 32, 233))
        .inner_margin(12)
        .stroke(Stroke::new(1.0, Color32::from_rgb(125, 132, 135)))
}

fn button(label: &str, highlight: bool) -> Button<'_> {
    Button::new(
        RichText::new(label)
            .size(13.0)
            .color(if highlight { SLATE } else { IVORY }),
    )
    .corner_radius(0.0)
    .fill(if highlight { BRASS } else { SLATE })
    .stroke(Stroke::new(
        1.0,
        if highlight {
            IVORY
        } else {
            Color32::from_gray(86)
        },
    ))
    .min_size(vec2(0.0, 27.0))
}

fn heading(ui: &mut Ui, text: &str) {
    ui.label(
        RichText::new(text)
            .font(display_font(ui.ctx(), 14.0))
            .color(BRASS),
    );
}

/// The bay keeps the same Chassis visible while switching between socket
/// inspection, refitting, and the parts inventory.
pub fn draw_barn_hangar_ui(
    ctx: &egui::Context,
    profile: &mut BarnHangarProfile,
    variants: &FrameVariantCatalog,
    tuning: &FrameTuning,
) -> HangarUiResult {
    let mut res = HangarUiResult::default();
    let screen = ctx.content_rect();
    let tab_id = Id::unique("barn_hangar_tab");
    let mut tab = ctx.data_mut(|data| data.get_temp::<Tab>(tab_id).unwrap_or_default());
    let compact = screen.width() < 920.0 || screen.height() < 530.0;
    let width = (screen.width() * 0.22).clamp(260.0, 420.0);
    let margin = screen.width() * 0.04;
    let area = |id: &'static str, anchor, x, y| {
        Area::new(Id::unique(id))
            .movable(false)
            .fade_in(false)
            .anchor(anchor, [x, y])
    };
    if compact {
        // Reflow the entire instrument rack into one scrollable strip.
        area("compact_bay", Align2::LEFT_CENTER, 8.0, 0.0).show(ctx, |ui| {
            panel().show(ui, |ui| {
                ui.set_width((screen.width() - 52.0).min(352.0));
                ui.set_max_height((screen.height() - 48.0).max(64.0));
                ScrollArea::vertical()
                    .max_height(screen.height() - 48.0)
                    .show(ui, |ui| {
                        tabs(ui, &mut tab);
                        supplies(ui, profile);
                        controls(ui, tab, profile, tuning, &mut res);
                        readout(ui, tab, profile, variants, tuning);
                        repair(ui, profile, &mut res);
                        deployment(ui, profile, &mut res);
                    });
            });
        });
    } else {
        area("bay_tabs", Align2::LEFT_TOP, margin, 21.0).show(ctx, |ui| {
            panel().show(ui, |ui| tabs(ui, &mut tab));
        });
        area("bay_supplies", Align2::RIGHT_TOP, -margin, 21.0).show(ctx, |ui| {
            panel().show(ui, |ui| supplies(ui, profile));
        });
        for left in [true, false] {
            let (id, anchor, x) = if left {
                ("bay_port", Align2::LEFT_CENTER, margin)
            } else {
                ("bay_starboard", Align2::RIGHT_CENTER, -margin)
            };
            area(id, anchor, x, 0.0).show(ctx, |ui| {
                ui.set_width(width);
                ui.set_max_height(screen.height() - 190.0);
                ui.spacing_mut().item_spacing.y = 7.0;
                ScrollArea::vertical()
                    .id_salt(tab as u8)
                    .max_height(screen.height() - 190.0)
                    .show(ui, |ui| {
                        if left {
                            controls(ui, tab, profile, tuning, &mut res);
                        } else {
                            readout(ui, tab, profile, variants, tuning);
                        }
                    });
            });
        }
        area("bay_repair", Align2::LEFT_BOTTOM, margin, -21.0).show(ctx, |ui| {
            panel().show(ui, |ui| repair(ui, profile, &mut res));
        });
        area("bay_deployment", Align2::RIGHT_BOTTOM, -margin, -21.0).show(ctx, |ui| {
            panel().show(ui, |ui| deployment(ui, profile, &mut res));
        });
    }
    ctx.data_mut(|data| data.insert_temp(tab_id, tab));
    res
}

fn tabs(ui: &mut Ui, tab: &mut Tab) {
    ui.horizontal_wrapped(|ui| {
        for (id, name) in [
            (Tab::Chassis, "BARN HANGAR"),
            (Tab::Loadout, "LOADOUT"),
            (Tab::Salvage, "SALVAGE"),
        ] {
            if ui
                .add_sized([100.0, 32.0], button(name, *tab == id))
                .clicked()
            {
                *tab = id;
            }
        }
    });
}

fn supplies(ui: &mut Ui, profile: &BarnHangarProfile) {
    ui.horizontal_wrapped(|ui| {
        heading(ui, profile.active_loadout.base_kind.display_name());
        ui.separator();
        ui.label(
            RichText::new(format!("{} SCRAP", profile.salvage_scrap))
                .monospace()
                .color(IVORY),
        );
    });
}

fn controls(
    ui: &mut Ui,
    tab: Tab,
    profile: &mut BarnHangarProfile,
    tuning: &FrameTuning,
    res: &mut HangarUiResult,
) {
    match tab {
        Tab::Chassis => {
            for socket in [
                LimbSocket::Head,
                LimbSocket::RightPauldron,
                LimbSocket::RightArm,
            ] {
                socket_card(ui, profile, socket);
            }
        }
        Tab::Loadout => {
            panel().show(ui, |ui| {
                heading(ui, "REACTOR");
                for reactor in ReactorKind::ALL {
                    let active = reactor == profile.active_loadout.reactor;
                    if choice(
                        ui,
                        reactor.display_name(),
                        active,
                        profile.unlocked_reactors.contains(&reactor),
                    ) {
                        res.loadout_changed |= profile.set_reactor(reactor);
                    }
                }
                ui.add_space(6.0);
                heading(ui, "PRIMARY WEAPON");
                for weapon in FrameWeaponKind::ALL {
                    let active = weapon == profile.active_loadout.primary_weapon;
                    let label = tuning.weapon_spec(weapon).display_name;
                    if choice(
                        ui,
                        &label,
                        active,
                        profile.unlocked_weapons.contains(&weapon),
                    ) {
                        res.loadout_changed |= profile.set_primary_weapon(weapon);
                    }
                }
            });
        }
        Tab::Salvage => {
            let mut swap = None;
            panel().show(ui, |ui| {
                heading(
                    ui,
                    &format!("SALVAGED PARTS  /  {}", profile.salvage_inventory.len()),
                );
                for entry in &profile.salvage_inventory {
                    let part = entry.part;
                    ui.separator();
                    ui.colored_label(IVORY, part.origin_kind.display_name());
                    ui.colored_label(
                        MUTED,
                        format!(
                            "{}  /  {}  /  {:.0} of {:.0}",
                            socket_label(part.socket),
                            part.faction().short_label(),
                            part.durability,
                            part.max_durability
                        ),
                    );
                    if ui.add(button("REFIT", false)).clicked() {
                        swap = Some(entry.id);
                    }
                }
            });
            if let Some(id) = swap {
                res.loadout_changed |= profile.swap_socket_from_salvage(id).is_ok();
            }
        }
    }
}

fn choice(ui: &mut Ui, label: &str, active: bool, unlocked: bool) -> bool {
    let option = button(label, active).min_size(vec2(ui.available_width(), 27.0));
    ui.add_enabled(unlocked, option)
        .on_disabled_hover_text("Recover this part in a Sector to unlock it.")
        .clicked()
        && !active
}

fn socket_card(ui: &mut Ui, profile: &BarnHangarProfile, socket: LimbSocket) {
    let loadout = &profile.active_loadout;
    let part = loadout.socket(socket);
    let (dur, max) = loadout.effective_socket_durability(part);
    let ratio = part.integrity_ratio();
    let origin = match part.faction() {
        Faction::ContinentalMilitia => Color32::from_rgb(145, 202, 241),
        Faction::OrbitalCrown => BRASS,
    };
    let color = if ratio < 0.33 {
        Color32::from_rgb(245, 102, 74)
    } else if ratio < 0.7 {
        BRASS
    } else {
        IVORY
    };
    panel().show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        ui.horizontal(|ui| {
            ui.label(RichText::new(socket_label(socket)).size(12.0).color(MUTED));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(part.faction().short_label())
                        .size(11.0)
                        .color(origin),
                );
            });
        });
        ui.label(
            RichText::new(part.origin_kind.display_name())
                .font(display_font(ui.ctx(), 15.0))
                .color(IVORY),
        );
        ui.label(
            RichText::new(format!(
                "{:.0}% INTEGRITY   {:.0} / {:.0}",
                ratio * 100.0,
                dur,
                max
            ))
            .monospace()
            .size(12.0)
            .color(color),
        );
        let (bar, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), 7.0), egui::Sense::hover());
        ui.painter().rect_filled(bar, 0.0, Color32::from_gray(71));
        let filled = egui::Rect::from_min_size(bar.min, vec2(bar.width() * ratio, bar.height()));
        ui.painter().rect_filled(filled, 0.0, color);
        for i in 1..20 {
            ui.painter().vline(
                bar.left() + bar.width() * i as f32 / 20.0,
                bar.y_range(),
                Stroke::new(1.5, SLATE),
            );
        }
    });
}

fn readout(
    ui: &mut Ui,
    tab: Tab,
    profile: &BarnHangarProfile,
    variants: &FrameVariantCatalog,
    tuning: &FrameTuning,
) {
    if tab == Tab::Chassis {
        for socket in [
            LimbSocket::Core,
            LimbSocket::LeftPauldron,
            LimbSocket::LeftArm,
        ] {
            socket_card(ui, profile, socket);
        }
    } else {
        // Recompute after the controls have applied this frame's change.
        let stats = profile.compute_effective_stats(variants, tuning);
        panel().show(ui, |ui| stats_card(ui, stats));
    }
}

fn stats_card(ui: &mut Ui, stats: EffectiveFrameStats) {
    heading(ui, "COMBAT PERFORMANCE");
    for (label, value) in [
        ("Core armor", format!("{:.0}", stats.max_core_armor)),
        (
            "Total integrity",
            format!("{:.0}", stats.total_limb_integrity),
        ),
        ("Walk", format!("{:.1} m/s", stats.walk_speed)),
        ("Dash", format!("{:.1} m/s", stats.dash_speed)),
        ("Dash cooldown", format!("{:.2} s", stats.dash_cooldown)),
        ("Weapon DPS", format!("{:.0}", stats.weapon_dps)),
        (
            "Shield damage",
            if stats.has_offhand_shield {
                format!("{:.0}%", stats.shield_damage_multiplier * 100.0)
            } else {
                "None".into()
            },
        ),
    ] {
        ui.separator();
        ui.horizontal(|ui| {
            ui.colored_label(MUTED, label);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(value).color(IVORY).monospace());
            });
        });
    }
}

fn repair(ui: &mut Ui, profile: &mut BarnHangarProfile, res: &mut HangarUiResult) {
    ui.horizontal_wrapped(|ui| {
        if ui.add(button("CLOSE", false)).clicked() {
            res.close_requested = true;
        }
        let label = format!("REPAIR ALL  /  {REPAIR_SCRAP_COST} SCRAP");
        if ui
            .add_enabled(
                profile.salvage_scrap >= REPAIR_SCRAP_COST,
                button(&label, false),
            )
            .clicked()
        {
            res.loadout_changed |= profile.repair_chassis();
        }
    });
}

fn deployment(ui: &mut Ui, profile: &mut BarnHangarProfile, res: &mut HangarUiResult) {
    ui.horizontal_wrapped(|ui| {
        egui::ComboBox::from_id_salt("deployment_sector")
            .selected_text(profile.selected_sector.display_name())
            .width(188.0)
            .show_ui(ui, |ui| {
                for sector in DeploymentSector::ALL {
                    ui.selectable_value(
                        &mut profile.selected_sector,
                        sector,
                        sector.display_name(),
                    );
                }
            });
        if ui
            .add_sized([104.0, 32.0], button("DEPLOY", true))
            .clicked()
        {
            res.deploy_sector = Some(profile.selected_sector);
        }
    });
}
