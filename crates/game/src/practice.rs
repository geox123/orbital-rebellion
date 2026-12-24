//! Build a fresh practice Sector without changing the Pilot's saved loadout.
use super::*;
use glam::vec3;
use orbital_rebellion_engine::FrameSpawn;
use std::f32::consts::{FRAC_PI_2, PI};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Sortie {
    pub kind: FrameModelKind,
    pub sector: ActiveSector,
    pub yard: bool,
    pub aboard: bool,
}

impl Sortie {
    pub fn from_deck(deck: &deployment::Deck) -> Self {
        Self {
            kind: deck.kind,
            sector: if deck.yard {
                ActiveSector::Courtyard
            } else {
                deployment_to_active_sector(deck.sector)
            },
            yard: deck.yard,
            aboard: deck.aboard,
        }
    }

    pub fn arrange(self, scene: &mut SectorScene, valley: &Path) -> Result<(), String> {
        let crown = self.kind.faction() == Faction::OrbitalCrown;
        let workshop_pad = self.sector == ActiveSector::Courtyard
            && !self.yard
            && self.kind == FrameModelKind::IronwallSapper;
        let (position, yaw) = match self.sector {
            ActiveSector::Courtyard if self.yard => {
                build_yard(scene, valley, crown)?;
                (vec3(9., 0.06, 2.78), PI)
            }
            ActiveSector::Courtyard if workshop_pad => {
                let index = scene
                    .frame_spawns
                    .iter()
                    .position(|f| f.kind == self.kind)
                    .ok_or("Missing workshop deployment pad")?;
                let original = scene.frame_spawns.remove(index);
                (original.position, original.yaw)
            }
            ActiveSector::Courtyard => {
                scene
                    .frame_spawns
                    .retain(|f| f.kind != FrameModelKind::Minuteman);
                (vec3(-5.5, 0.06, 2.5), 0.)
            }
            ActiveSector::ConcordValley if crown => (vec3(64., 0.25, 3.8), FRAC_PI_2),
            ActiveSector::ConcordValley => {
                scene
                    .frame_spawns
                    .retain(|f| f.kind != FrameModelKind::IronwallSapper);
                (vec3(-62., 0.25, -5.5), -FRAC_PI_2)
            }
            ActiveSector::CoastalStarFort => {
                scene.frame_spawns.clear();
                (vec3(0., 0.24, 0.), 0.)
            }
            ActiveSector::BarnHangar => return Err("Choose an outdoor Sector".into()),
        };
        // Spawn within reach, looking up at the selected Frame. Boarding
        // uses the same Core transfer, camera and weapon rules as E.
        // The south wall sits just two metres behind the workshop pad.
        // Approach the Sapper from its side and keep its heading on embark.
        let approach = if workshop_pad { yaw - 1.18 } else { yaw };
        let behind = vec3(approach.sin(), 0., approach.cos());
        scene.pilot_spawn = position + 2.18 * behind + 0.06 * Vec3::Y;
        scene.pilot_spawn_yaw = approach;
        scene.frame_spawns.insert(
            0,
            FrameSpawn {
                kind: self.kind,
                position,
                yaw,
                name: "PracticeFrame".into(),
            },
        );
        Ok(())
    }

    pub fn start(self, sim: &mut HeadlessSimulation, scene: &SectorScene) -> Result<(), String> {
        if self.sector == ActiveSector::ConcordValley {
            sim.enable_skirmish(
                scene,
                SkirmishConfig {
                    pilot_faction: self.kind.faction(),
                    ..Default::default()
                },
            );
        } else if self.sector == ActiveSector::CoastalStarFort {
            // Defend the fort with salvaged equipment. Only story play owns the finale.
            sim.enable_skirmish(scene, SkirmishConfig::default());
        }
        let selected = sim
            .nearby_frame()
            .filter(|f| f.kind == self.kind)
            .ok_or("Cannot reach selected Frame at deployment pad")?;
        sim.set_pilot_pose(
            scene.pilot_spawn,
            scene.pilot_spawn_yaw,
            if self.aboard { -0.09 } else { 0.41 },
        );
        if self.aboard {
            sim.step(
                PilotInput {
                    interact: true,
                    ..Default::default()
                },
                FIXED_DT,
            );
            if sim.snapshot().active_frame_id != Some(selected.id) {
                return Err("Could not board selected Frame".into());
            }
        }
        Ok(())
    }
}

/// Workshop to the south, a brick firing line to the north and a sparring
/// Chassis to the west. Keep the source positions for material fracture cuts.
fn build_yard(scene: &mut SectorScene, valley: &Path, crown: bool) -> Result<(), String> {
    let mill = SectorScene::load_glb(valley).map_err(|e| e.to_string())?;
    let clear = |name: &str| {
        name.starts_with("CoverWall")
            || (name.starts_with("Well") && name != "WellAndWorkshop")
            || name.starts_with("CenterWalk")
            || matches!(
                name,
                "CourtyardWell"
                    | "FoundryBarricades"
                    | "FrameCradleLegWest"
                    | "FrameCradleLegEast"
                    | "FrameTorsoBlock"
                    | "FrameHatchDeck"
                    | "BoardingRigAndCover"
            )
    };
    scene.meshes.retain(|m| !clear(&m.name));
    scene.colliders.retain(|m| !clear(&m.name));
    scene
        .grapple_anchors
        .retain(|a| !a.name.contains("FrameHatch"));
    for c in &mut scene.colliders {
        if c.name == "FoundryChimney" {
            c.name = "AlleyChimney".into();
        }
    }
    for m in &mut scene.meshes {
        // The combined prop mesh contains balcony detail, streetlights and
        // strapping for the breakable crates. Remove just the well and cradle.
        if m.name == "WellAndWorkshop" {
            m.indices = m
                .indices
                .as_chunks::<3>()
                .0
                .iter()
                .filter(|tri| {
                    let p = tri
                        .iter()
                        .map(|&i| Vec3::from(m.vertices[i as usize].position))
                        .sum::<Vec3>()
                        / 3.;
                    !(p.x.abs() < 2.6 && p.z.abs() < 2.65 || p.x > 9. && p.x < 12. && p.z < -13.)
                })
                .flatten()
                .copied()
                .collect();
        }
        if m.name == "FoundryChimney" {
            m.name = "AlleyChimney".into();
        }
    }
    for mut m in mill.meshes {
        if matches!(m.name.as_str(), "MillYard" | "AbandonedFreight") {
            m.indices = m
                .indices
                .as_chunks::<3>()
                .0
                .iter()
                .filter(|tri| {
                    tri.iter().all(|&i| {
                        let [x, _, z] = m.vertices[i as usize].position;
                        z < -8. && x.abs() < 13.
                    })
                })
                .flatten()
                .copied()
                .collect();
            if m.indices.is_empty() {
                continue;
            }
        } else if !m.name.starts_with("FoundryNorthBay") {
            continue;
        }
        scene.meshes.push(m);
    }
    scene.colliders.extend(
        mill.colliders
            .into_iter()
            .filter(|c| c.name.starts_with("FoundryNorthBay")),
    );
    scene.frame_spawns = vec![FrameSpawn {
        kind: if crown {
            FrameModelKind::Minuteman
        } else {
            FrameModelKind::Vanguard
        },
        name: "SparringChassis".into(),
        position: vec3(-7.8, 0.06, 8.),
        yaw: -FRAC_PI_2,
    }];
    scene.weapon_pickups.clear();
    scene.frame_weapon_pickups.clear();
    Ok(())
}

pub(super) fn open(state: &mut AppState, paths: &AssetPaths) -> Result<(), String> {
    if state.current_sector != ActiveSector::BarnHangar {
        load_sector_into_state_with_profile(state, paths, ActiveSector::BarnHangar, None)?;
    }
    state.screen = AppScreen::Deployment;
    state.hangar_ui_open = false;
    state.tactical_map_open = false;
    state.toast = None;
    state.keys.clear();
    set_cursor_capture(&state.window, &mut state.cursor_captured, false);
    Ok(())
}

pub(super) fn deploy(
    state: &mut AppState,
    paths: &AssetPaths,
    order: Sortie,
    interactive: bool,
) -> Result<(), String> {
    load_sector(state, paths, order.sector, SectorSetup::Practice(order))?;
    state.story_campaign = None;
    state.game_mode = GameMode::MultiplayerSkirmish;
    state.hangar_ui_open = false;
    state.foundry_return_to_title = false;
    state.tactical_map_open = false;
    state.screen = AppScreen::Playing;
    state.toast = None;
    state.hangar_profile.clear_sector_harvest_log();
    if interactive {
        set_cursor_capture(&state.window, &mut state.cursor_captured, true);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn scene_path(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/scenes")
            .join(format!("{name}.glb"))
    }
    fn loaded(order: Sortie, scene: &SectorScene) -> HeadlessSimulation {
        let mut sim = HeadlessSimulation::new(
            scene,
            PilotTuning::load_ron(
                Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/tuning/pilot.ron"),
            )
            .unwrap(),
        );
        order.start(&mut sim, scene).unwrap();
        sim
    }
    #[test]
    fn practice_pads_board_every_chassis_or_start_within_reach() {
        let valley = scene_path("concord_valley");
        for (name, sector, yard) in [
            ("colonial_courtyard", ActiveSector::Courtyard, true),
            ("colonial_courtyard", ActiveSector::Courtyard, false),
            ("concord_valley", ActiveSector::ConcordValley, false),
            ("coastal_star_fort", ActiveSector::CoastalStarFort, false),
        ] {
            let original = SectorScene::load_glb(scene_path(name)).unwrap();
            let mut layout = original.clone();
            for kind in FrameModelKind::ROSTER_ALL {
                let order = Sortie {
                    kind,
                    sector,
                    yard,
                    aboard: true,
                };
                if !yard || kind == FrameModelKind::Minuteman || kind == FrameModelKind::Vanguard {
                    layout = original.clone();
                    order.arrange(&mut layout, &valley).unwrap();
                }
                layout.frame_spawns[0].kind = kind;
                for aboard in [true, false] {
                    let mut sim = loaded(Sortie { aboard, ..order }, &layout);
                    if !aboard {
                        assert!(sim.active_frame().is_none());
                        sim.step(
                            PilotInput {
                                interact: true,
                                ..Default::default()
                            },
                            FIXED_DT,
                        );
                    }
                    assert_eq!(sim.active_frame().unwrap().kind, kind);
                    if yard && aboard {
                        for n in 0..54 {
                            sim.set_melee_input(n < 48, n == 0);
                            sim.step(PilotInput::default(), FIXED_DT);
                        }
                        assert_eq!(
                            sim.broken_cover().first().map(|c| c.name.as_str()),
                            Some("BreachHouseBack"),
                            "{kind:?}"
                        );
                    }
                    if sector == ActiveSector::Courtyard
                        && !yard
                        && kind == FrameModelKind::IronwallSapper
                    {
                        assert!(layout.pilot_spawn.z < 19.0);
                        assert_eq!(sim.frames().iter().filter(|f| f.kind == kind).count(), 1);
                        sim.set_melee_input(false, true);
                        for _ in 0..14 {
                            sim.step(PilotInput::default(), FIXED_DT);
                        }
                        assert_eq!(sim.broken_cover()[0].name, "BreachHouseFront");
                    }
                }
            }
        }
    }
    #[test]
    fn belt_shots_land_on_the_score_and_return_to_the_rifle() {
        for kind in [FrameModelKind::Minuteman, FrameModelKind::Vanguard] {
            let mut order = Sortie::from_deck(&deployment::Deck::default());
            order.kind = kind;
            let mut scene = SectorScene::load_glb(scene_path("colonial_courtyard")).unwrap();
            order.arrange(&mut scene, &scene_path("concord_valley")).unwrap();
            let mut sim = loaded(order, &scene);
            let shot = showcase::Shot::Belt(kind);
            shot.place_sparring_frames(&mut sim);
            let mut hits = Vec::new();
            let mut elapsed = 0.;
            for frame in 0..252 {
                let f = frame as f32;
                elapsed += shot.tick(f + 1.) - shot.tick(f);
                if elapsed >= 1. {
                    elapsed -= 1.;
                    let (held, pressed) = shot.melee(frame);
                    sim.set_melee_input(held, pressed);
                    sim.step(shot.input(frame), FIXED_DT);
                    for hit in sim.drain_melee_hits() {
                        assert!(!hit.breached);
                        hits.push(frame);
                    }
                }
                if matches!(frame, 59 | 179) {
                    assert_eq!(sim.belt_tool_pose().map(|(_, lift)| lift), Some(1.));
                }
                if frame >= 231 {
                    assert!(sim.belt_tool_pose().is_none());
                }
            }
            assert_eq!(hits, [73, 104, 140], "{kind:?}");
        }
    }

    #[test]
    fn recorded_charge_opens_both_walls_and_brings_down_the_roof() {
        let order = Sortie::from_deck(&deployment::Deck::default());
        let mut scene = SectorScene::load_glb(scene_path("colonial_courtyard")).unwrap();
        order
            .arrange(&mut scene, &scene_path("concord_valley"))
            .unwrap();
        let mut sim = loaded(order, &scene);
        let shot = showcase::Shot::Yard;
        for _ in 0..16 {
            sim.step(PilotInput::default(), FIXED_DT);
        }
        let mut strikes = Vec::new();
        for i in 0..218 {
            let (held, pressed) = shot.melee(i);
            sim.set_melee_input(held, pressed);
            sim.step(shot.input(i), FIXED_DT);
            for hit in sim.drain_melee_hits() {
                if hit.breached {
                    strikes.push(i);
                }
            }
        }
        assert_eq!(strikes, [74, 139]);
        let end = sim.active_frame().unwrap().position;
        assert_eq!(
            sim.broken_cover()
                .iter()
                .map(|c| c.name.as_str())
                .collect::<Vec<_>>(),
            vec!["BreachHouseBack", "BreachHouseFront", "BreachHouseRoof"],
            "ended at {end:?}"
        );
        assert!(end.z > 14., "ended at {end:?}");
    }
    #[test]
    fn yard_starts_within_striking_distance_and_resets_both_materials() {
        let order = Sortie::from_deck(&deployment::Deck::default());
        let mut scene = SectorScene::load_glb(scene_path("colonial_courtyard")).unwrap();
        order
            .arrange(&mut scene, &scene_path("concord_valley"))
            .unwrap();
        let mut sim = loaded(order, &scene);
        for (p, yaw, target) in [
            (scene.frame_spawns[0].position, PI, "BreachHouseBack"),
            (vec3(0., 0.07, -7.), 0., "FoundryNorthBay2"),
        ] {
            let id = sim.active_frame().unwrap().id;
            sim.set_frame_pose(id, p, yaw);
            sim.sync_pilot_pose_keep_state(p, yaw, 0.);
            for n in 0..95 {
                sim.set_melee_input(n < 54, n == 0);
                sim.step(PilotInput::default(), FIXED_DT);
            }
            assert!(
                sim.broken_cover().iter().any(|x| x.name == target),
                "{target}"
            );
        }
        assert!(loaded(order, &scene).broken_cover().is_empty());
    }
}
