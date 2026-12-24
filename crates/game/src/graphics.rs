use serde::{Deserialize, Serialize};
use std::{fs, path::Path};

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct GraphicsSettings {
    pub shadows: u32,
    pub particles: u32,
    pub bloom: bool,
    pub ambient_occlusion: bool,
    pub reflections: bool,
    pub enhanced_reflections: bool,
    pub global_illumination: bool,
    pub antialiasing: bool,
    pub grading: bool,
    pub armor_detail: bool,
    pub surface_depth: bool,
}

impl Default for GraphicsSettings {
    fn default() -> Self {
        Self::HIGH
    }
}

impl GraphicsSettings {
    const HIGH: Self = Self {
        shadows: 2,
        particles: 2,
        bloom: true,
        antialiasing: true,
        grading: true,
        armor_detail: true,
        surface_depth: true,
        ambient_occlusion: true,
        reflections: true,
        enhanced_reflections: false,
        global_illumination: false,
    };
    const MEDIUM: Self = Self {
        shadows: 1,
        particles: 1,
        bloom: false,
        ambient_occlusion: false,
        reflections: false,
        surface_depth: false,
        ..Self::HIGH
    };
    const LOW: Self = Self {
        shadows: 0,
        particles: 0,
        antialiasing: false,
        grading: false,
        armor_detail: false,
        ..Self::MEDIUM
    };
    const ULTRA: Self = Self {
        shadows: 3,
        enhanced_reflections: true,
        global_illumination: true,
        ..Self::HIGH
    };

    /// The menu and offline captures use identical settings.
    pub const PRESETS: [(&'static str, Self); 4] = [
        ("LOW", Self::LOW),
        ("MEDIUM", Self::MEDIUM),
        ("HIGH", Self::HIGH),
        ("ULTRA", Self::ULTRA),
    ];

    pub fn capture_preset(name: &str) -> Result<Self, &'static str> {
        Self::PRESETS
            .into_iter()
            .find(|(label, _)| label.eq_ignore_ascii_case(name))
            .map(|(_, preset)| preset)
            .ok_or("ORBITAL_PRESET must be low, medium, high or ultra")
    }

    pub fn load(path: &Path) -> Self {
        let mut settings: Self = fs::read_to_string(path)
            .ok()
            .and_then(|s| ron::from_str(&s).ok())
            .unwrap_or_default();
        settings.shadows = settings.shadows.min(3);
        settings.particles = settings.particles.min(2);
        settings.enhanced_reflections &= settings.reflections;
        settings
    }

    pub fn save(self, path: &Path) -> Result<(), Box<dyn std::error::Error>> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, ron::ser::to_string_pretty(&self, Default::default())?)?;
        Ok(())
    }
}

#[test]
fn graphics_preferences_round_trip_and_default_missing_fields() {
    let low: GraphicsSettings = ron::from_str("(shadows:0,bloom:false)").unwrap();
    assert!(
        !low.bloom
            && low.antialiasing
            && low.armor_detail
            && low.surface_depth
            && low.ambient_occlusion
            && low.reflections
            && !low.enhanced_reflections
            && !low.global_illumination
            && low.shadows == 0
    );
    let copy: GraphicsSettings = ron::from_str(&ron::to_string(&low).unwrap()).unwrap();
    assert_eq!(copy, low);
}

#[test]
fn ultra_is_opt_in_for_both_saved_settings_and_captures() {
    assert_eq!(
        GraphicsSettings::capture_preset("high").unwrap(),
        GraphicsSettings::default()
    );
    assert!(GraphicsSettings::capture_preset("typo").is_err());
    for (name, settings) in GraphicsSettings::PRESETS {
        let ultra = name == "ULTRA";
        assert_eq!(settings.shadows == 3, ultra);
        assert_eq!(settings.global_illumination, ultra);
        assert_eq!(settings.enhanced_reflections, ultra);
        assert!(!ultra || settings.reflections);
        let copy: GraphicsSettings = ron::from_str(&ron::to_string(&settings).unwrap()).unwrap();
        assert_eq!(copy, settings);
        assert_eq!(
            GraphicsSettings::capture_preset(&name.to_lowercase()).unwrap(),
            settings
        );
    }
}
