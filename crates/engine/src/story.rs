use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::EngineError;
use crate::frame::FrameModelKind;
use crate::hangar::{BarnHangarProfile, DeploymentSector};
use crate::variants::FrameVariantCatalog;

/// Top-level play mode separating Solo Story Mode from Multiplayer Skirmish.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum GameMode {
    #[default]
    MultiplayerSkirmish,
    SoloStory,
}

/// Narrative progression stages through the Barn Hangar and three playable Story Sectors.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum StoryStage {
    #[default]
    Mission1FoundryAwakening,
    InterludeHangar1,
    Mission2ConcordDefense,
    InterludeHangar2,
    Mission3CoastalStarFort,
    CampaignCompleted,
}

impl StoryStage {
    pub fn title(self) -> &'static str {
        match self {
            Self::Mission1FoundryAwakening => "MISSION 1: FOUNDRY AWAKENING",
            Self::InterludeHangar1 => "BARN HANGAR — REFIT I",
            Self::Mission2ConcordDefense => "MISSION 2: CONCORD VALLEY DEFENSE",
            Self::InterludeHangar2 => "BARN HANGAR — REFIT II",
            Self::Mission3CoastalStarFort => "MISSION 3: COASTAL STAR-FORT",
            Self::CampaignCompleted => "CAMPAIGN COMPLETE",
        }
    }

    pub fn sector(self) -> Option<DeploymentSector> {
        match self {
            Self::Mission1FoundryAwakening => Some(DeploymentSector::Courtyard),
            Self::Mission2ConcordDefense => Some(DeploymentSector::ConcordValley),
            _ => None,
        }
    }

    pub fn is_hangar_interlude(self) -> bool {
        matches!(self, Self::InterludeHangar1 | Self::InterludeHangar2)
    }

    pub fn next(self) -> Self {
        match self {
            Self::Mission1FoundryAwakening => Self::InterludeHangar1,
            Self::InterludeHangar1 => Self::Mission2ConcordDefense,
            Self::Mission2ConcordDefense => Self::InterludeHangar2,
            Self::InterludeHangar2 => Self::Mission3CoastalStarFort,
            Self::Mission3CoastalStarFort | Self::CampaignCompleted => Self::CampaignCompleted,
        }
    }
}

/// Outcome state of the active Solo Story mission.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum StoryMissionStatus {
    #[default]
    Active,
    ObjectiveComplete,
    MissionFailed {
        reason: String,
    },
}

/// Discrete Solo Story Mode events emitted by simulation or campaign progression.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StoryEvent {
    MissionFailed { frame_id: u32, reason: String },
    StageAdvanced { stage: StoryStage, bond_level: u8 },
    BondDialogueUnlocked { line: String },
}

/// Persistent Solo Story Mode campaign state carrying Knox bond level, dialogue, salvage, and the Prototype Frame.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StoryCampaignState {
    pub stage: StoryStage,
    pub checkpoint_stage: StoryStage,
    pub status: StoryMissionStatus,
    pub knox_bond_level: u8,
    pub unlocked_bond_lines: Vec<String>,
    pub hangar_profile: BarnHangarProfile,
}

impl StoryCampaignState {
    pub fn new(variants: &FrameVariantCatalog) -> Self {
        Self {
            stage: StoryStage::Mission1FoundryAwakening,
            checkpoint_stage: StoryStage::Mission1FoundryAwakening,
            status: StoryMissionStatus::Active,
            knox_bond_level: 1,
            unlocked_bond_lines: vec![
                "KNOX: \"Founders' ignition confirmed. You're my first Pilot, and this Chassis is the only one like it.\"".to_string(),
            ],
            hangar_profile: BarnHangarProfile::starter(FrameModelKind::Prototype, variants),
        }
    }

    pub fn advance_stage(&mut self) -> Vec<StoryEvent> {
        let next = self.stage.next();
        self.stage = next;
        self.status = StoryMissionStatus::Active;
        if !next.is_hangar_interlude() {
            self.checkpoint_stage = next;
        }
        let mut events = Vec::new();
        let new_line = match next {
            StoryStage::InterludeHangar1 => {
                self.knox_bond_level = self.knox_bond_level.max(2);
                Some("KNOX: \"You held the courtyard. Let the foundry weld that salvaged armor on — we keep each other standing.\"")
            }
            StoryStage::InterludeHangar2 => {
                self.knox_bond_level = self.knox_bond_level.max(3);
                Some("KNOX: \"Concord Valley holds because of you. If the Crown brings the flagship to the Star-Fort... I won't let you fall.\"")
            }
            StoryStage::CampaignCompleted => {
                self.knox_bond_level = self.knox_bond_level.max(4);
                Some("KNOX: \"Tell the valley... the sky belongs to all of us.\"")
            }
            _ => None,
        };
        if let Some(line) = new_line {
            let owned = line.to_string();
            if !self.unlocked_bond_lines.contains(&owned) {
                self.unlocked_bond_lines.push(owned.clone());
                events.push(StoryEvent::BondDialogueUnlocked { line: owned });
            }
        }
        events.push(StoryEvent::StageAdvanced {
            stage: next,
            bond_level: self.knox_bond_level,
        });
        events
    }

    pub fn mark_mission_failed(&mut self, reason: impl Into<String>) {
        self.status = StoryMissionStatus::MissionFailed {
            reason: reason.into(),
        };
    }

    pub fn retry_from_checkpoint(&mut self) {
        self.stage = self.checkpoint_stage;
        self.status = StoryMissionStatus::Active;
        self.hangar_profile.repair_chassis();
    }

    pub fn save_ron(&self, path: impl AsRef<Path>) -> Result<(), EngineError> {
        let path = path.as_ref();
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(|source| EngineError::Io {
                path: parent.display().to_string(),
                source,
            })?;
        }
        let text = ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default())
            .map_err(|e| EngineError::Ron(e.to_string()))?;
        fs::write(path, text).map_err(|source| EngineError::Io {
            path: path.display().to_string(),
            source,
        })
    }

    pub fn load_ron(path: impl AsRef<Path>) -> Result<Self, EngineError> {
        let path = path.as_ref();
        let text = fs::read_to_string(path).map_err(|source| EngineError::Io {
            path: path.display().to_string(),
            source,
        })?;
        ron::from_str(&text).map_err(|e| EngineError::Ron(e.to_string()))
    }
}
