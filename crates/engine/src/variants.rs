use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::EngineError;
use crate::frame::{Faction, FrameModelKind, FrameRole};
use crate::frame_combat::FrameWeaponKind;

/// Visual styling descriptor separating weathered Gen-II Continental Militia armor from
/// factory-new Gen-IV Orbital Crown aerospace plates.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FrameVisualStyle {
    pub primary_tint: [f32; 4],
    pub accent_tint: [f32; 4],
    pub visor_rgb: [f32; 3],
    pub has_horizontal_visor: bool,
    pub rust_weathering: f32,
    pub exposed_wiring_bundles: bool,
    pub welded_patch_plates: bool,
    pub aero_brow_crest: bool,
}

/// Data-driven combat, mobility, armor, armament, and visual specification for one Frame variant.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FrameVariantSpec {
    pub kind: FrameModelKind,
    pub display_name: String,
    pub faction: Faction,
    pub role: FrameRole,
    pub generation_label: String,
    pub max_core_armor: f32,
    pub head_durability: f32,
    pub arm_durability: f32,
    pub pauldron_durability: f32,
    pub pauldron_damage_absorption: f32,
    pub walk_speed: f32,
    pub dash_speed: f32,
    pub dash_duration: f32,
    pub dash_cooldown: f32,
    pub hop_velocity: f32,
    pub primary_weapon: FrameWeaponKind,
    pub has_offhand_shield: bool,
    pub shield_damage_multiplier: f32,
    pub visual: FrameVisualStyle,
}

/// Loaded roster of all 8 faction Tactical Frame variants (4 Gen-II Militia, 4 Gen-IV Crown).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FrameVariantCatalog {
    variants: Vec<FrameVariantSpec>,
}

impl Default for FrameVariantCatalog {
    fn default() -> Self {
        Self::embedded_default()
    }
}

impl FrameVariantCatalog {
    pub fn embedded_default() -> Self {
        Self::from_ron_str(include_str!("../../../assets/tuning/frame_variants.ron"))
            .expect("embedded assets/tuning/frame_variants.ron must be valid")
    }

    pub fn load_ron(path: impl AsRef<Path>) -> Result<Self, EngineError> {
        let path = path.as_ref();
        let text = fs::read_to_string(path).map_err(|source| EngineError::Io {
            path: path.display().to_string(),
            source,
        })?;
        Self::from_ron_str(&text)
    }

    pub fn from_ron_str(text: &str) -> Result<Self, EngineError> {
        let catalog: Self =
            ron::from_str(text).map_err(|source| EngineError::Ron(source.to_string()))?;
        catalog.validate()?;
        Ok(catalog)
    }

    fn validate(&self) -> Result<(), EngineError> {
        if self.variants.len() != FrameModelKind::ROSTER_ALL.len() {
            return Err(EngineError::Ron(format!(
                "frame_variants.ron expected {} variants, got {}",
                FrameModelKind::ROSTER_ALL.len(),
                self.variants.len()
            )));
        }
        for required in FrameModelKind::ROSTER_ALL {
            let matches: Vec<&FrameVariantSpec> =
                self.variants.iter().filter(|v| v.kind == required).collect();
            if matches.len() != 1 {
                return Err(EngineError::Ron(format!(
                    "frame_variants.ron must contain exactly 1 entry for {required:?}, found {}",
                    matches.len()
                )));
            }
            let spec = matches[0];
            if spec.faction != required.faction() {
                return Err(EngineError::Ron(format!(
                    "variant {required:?} faction {:?} does not match {:?}",
                    spec.faction,
                    required.faction()
                )));
            }
            if spec.role != required.role() {
                return Err(EngineError::Ron(format!(
                    "variant {required:?} role {:?} does not match {:?}",
                    spec.role,
                    required.role()
                )));
            }
            if spec.display_name.trim().is_empty() || spec.generation_label.trim().is_empty() {
                return Err(EngineError::Ron(format!(
                    "variant {required:?} labels must not be empty"
                )));
            }
            for (name, val) in [
                ("max_core_armor", spec.max_core_armor),
                ("head_durability", spec.head_durability),
                ("arm_durability", spec.arm_durability),
                ("pauldron_durability", spec.pauldron_durability),
                ("walk_speed", spec.walk_speed),
                ("dash_speed", spec.dash_speed),
                ("dash_duration", spec.dash_duration),
                ("dash_cooldown", spec.dash_cooldown),
                ("hop_velocity", spec.hop_velocity),
            ] {
                if !val.is_finite() || val <= 0.0 {
                    return Err(EngineError::Ron(format!(
                        "variant {required:?} field {name} must be finite and > 0"
                    )));
                }
            }
            if !spec.pauldron_damage_absorption.is_finite()
                || !(0.0..=0.9).contains(&spec.pauldron_damage_absorption)
            {
                return Err(EngineError::Ron(format!(
                    "variant {required:?} pauldron_damage_absorption must be finite in 0.0..=0.9"
                )));
            }
            if !spec.shield_damage_multiplier.is_finite()
                || !(0.1..=1.0).contains(&spec.shield_damage_multiplier)
            {
                return Err(EngineError::Ron(format!(
                    "variant {required:?} shield_damage_multiplier must be finite in 0.1..=1.0"
                )));
            }
            if !spec.visual.rust_weathering.is_finite()
                || !(0.0..=1.0).contains(&spec.visual.rust_weathering)
            {
                return Err(EngineError::Ron(format!(
                    "variant {required:?} rust_weathering must be finite in 0.0..=1.0"
                )));
            }
            for c in spec
                .visual
                .primary_tint
                .into_iter()
                .chain(spec.visual.accent_tint)
                .chain(spec.visual.visor_rgb)
            {
                if !c.is_finite() || !(0.0..=2.0).contains(&c) {
                    return Err(EngineError::Ron(format!(
                        "variant {required:?} visual colors must be finite in 0.0..=2.0"
                    )));
                }
            }
            if !spec.visual.has_horizontal_visor {
                return Err(EngineError::Ron(format!(
                    "variant {required:?} must use a horizontal visor"
                )));
            }
        }
        Ok(())
    }

    pub fn all(&self) -> &[FrameVariantSpec] {
        &self.variants
    }

    pub fn story_prototype() -> FrameVariantSpec {
        FrameVariantSpec {
            kind: FrameModelKind::Prototype,
            display_name: FrameModelKind::Prototype.display_name().to_string(),
            faction: Faction::ContinentalMilitia,
            role: FrameRole::Assault,
            generation_label: "GEN-III FOUNDERS PROTOTYPE".to_string(),
            max_core_armor: 640.0,
            head_durability: 115.0,
            arm_durability: 155.0,
            pauldron_durability: 120.0,
            pauldron_damage_absorption: 0.60,
            walk_speed: 10.6,
            dash_speed: 27.5,
            dash_duration: 0.34,
            dash_cooldown: 0.72,
            hop_velocity: 11.2,
            primary_weapon: FrameWeaponKind::FrameRailMusket,
            has_offhand_shield: true,
            shield_damage_multiplier: 0.38,
            visual: FrameVisualStyle {
                primary_tint: [0.18, 0.28, 0.52, 1.0],
                accent_tint: [0.92, 0.72, 0.30, 1.0],
                visor_rgb: [0.98, 0.84, 0.42],
                has_horizontal_visor: true,
                rust_weathering: 0.08,
                exposed_wiring_bundles: false,
                welded_patch_plates: false,
                aero_brow_crest: true,
            },
        }
    }

    pub fn spec(&self, kind: FrameModelKind) -> &FrameVariantSpec {
        if kind == FrameModelKind::Prototype {
            static PROTOTYPE_SPEC: std::sync::OnceLock<FrameVariantSpec> =
                std::sync::OnceLock::new();
            return PROTOTYPE_SPEC.get_or_init(Self::story_prototype);
        }
        self.variants
            .iter()
            .find(|v| v.kind == kind)
            .expect("validated FrameVariantCatalog contains all 8 roster variants")
    }

    pub fn by_faction(&self, faction: Faction) -> impl Iterator<Item = &FrameVariantSpec> {
        self.variants.iter().filter(move |v| v.faction == faction)
    }
}
