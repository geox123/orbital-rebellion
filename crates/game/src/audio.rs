use std::sync::Arc;

use kira::effect::distortion::{DistortionBuilder, DistortionKind};
use kira::effect::filter::{FilterBuilder, FilterMode};
use kira::sound::static_sound::{StaticSoundData, StaticSoundHandle, StaticSoundSettings};
use kira::track::{TrackBuilder, TrackHandle};
use kira::{AudioManager, AudioManagerSettings, Decibels, DefaultBackend, Frame, Tween};
use orbital_rebellion_engine::{FrameModelKind, KnoxBarkEvent};

mod effects;

const SAMPLE_RATE: u32 = 44_100;

/// Radio-filtered audio bus for Knox's Lantern Core transmissions (`kira 0.12.6`).
/// Falls back silently if no audio output device is available (e.g., headless CI / smoke test).
pub struct KnoxRadioAudio {
    _manager: Option<AudioManager<DefaultBackend>>,
    radio_track: Option<TrackHandle>,
    effects: Option<effects::Effects>,
    exploration_stem: Option<StaticSoundHandle>,
    combat_stem: Option<StaticSoundHandle>,
    climax_stem: Option<StaticSoundHandle>,
    last_combat_intensity: f32,
    last_climax_weight: f32,
}

impl KnoxRadioAudio {
    pub fn new() -> Self {
        let Ok(mut manager) = AudioManager::<DefaultBackend>::new(AudioManagerSettings::default())
        else {
            eprintln!("[audio] no output device available; Knox radio running muted");
            return Self {
                _manager: None,
                radio_track: None,
                effects: None,
                exploration_stem: None,
                combat_stem: None,
                climax_stem: None,
                last_combat_intensity: -1.0,
                last_climax_weight: -1.0,
            };
        };

        let radio_builder = TrackBuilder::new()
            .volume(Decibels(-10.0))
            .with_effect(
                FilterBuilder::new()
                    .mode(FilterMode::BandPass)
                    .cutoff(1450.0)
                    .resonance(0.65),
            )
            .with_effect(
                DistortionBuilder::new()
                    .kind(DistortionKind::SoftClip)
                    .drive(Decibels(4.5)),
            );

        let radio_track = match manager.add_sub_track(radio_builder) {
            Ok(track) => Some(track),
            Err(err) => {
                eprintln!("[audio] failed to create Knox radio sub-track: {err}");
                None
            }
        };

        let play_stem =
            |mgr: &mut AudioManager<DefaultBackend>, label: &str, data| match mgr.play(data) {
                Ok(handle) => Some(handle),
                Err(err) => {
                    eprintln!("[audio] failed to start {label} music stem: {err}");
                    None
                }
            };
        let exploration_stem = play_stem(
            &mut manager,
            "exploration",
            synthesize_music_stem(110.0, 1.0, false),
        );
        let combat_stem = play_stem(
            &mut manager,
            "combat",
            synthesize_music_stem(146.75, 2.5, true),
        );
        let climax_stem = play_stem(
            &mut manager,
            "climax",
            synthesize_music_stem(164.75, 4.0, true),
        );

        Self {
            _manager: Some(manager),
            radio_track,
            effects: Some(effects::Effects::new()),
            exploration_stem,
            combat_stem,
            climax_stem,
            last_combat_intensity: -1.0,
            last_climax_weight: -1.0,
        }
    }

    /// Smoothly crossfades synchronized exploration, heavy combat, and climax music stems.
    pub fn set_music_intensity(&mut self, combat_intensity: f32, climax_weight: f32) {
        let combat = combat_intensity.clamp(0.0, 1.0);
        let climax = climax_weight.clamp(0.0, 1.0);
        if (combat - self.last_combat_intensity).abs() < 0.01
            && (climax - self.last_climax_weight).abs() < 0.01
        {
            return;
        }
        self.last_combat_intensity = combat;
        self.last_climax_weight = climax;
        let tween = Tween::default();
        if let Some(stem) = self.exploration_stem.as_mut() {
            let db = -18.0 - 16.0 * (combat * 0.7 + climax * 0.5).clamp(0.0, 1.0);
            stem.set_volume(Decibels(db), tween);
        }
        if let Some(stem) = self.combat_stem.as_mut() {
            let db = -48.0 + 30.0 * combat;
            stem.set_volume(Decibels(db), tween);
        }
        if let Some(stem) = self.climax_stem.as_mut() {
            let db = -60.0 + 42.0 * climax;
            stem.set_volume(Decibels(db), tween);
        }
    }

    pub fn belt_tool(&mut self, pose: Option<(u32, f32)>, kind: Option<FrameModelKind>) {
        if let (Some(manager), Some(fx)) = (&mut self._manager, &mut self.effects)
            && let Some(sound) = fx.belt_tool(pose, kind)
        {
            let _ = manager.play(sound);
        }
    }

    pub fn swing(&mut self) {
        if let (Some(manager), Some(fx)) = (&mut self._manager, &mut self.effects) {
            let _ = manager.play(fx.contact(0, 1.));
        }
    }

    pub fn strike(&mut self, power: f32, blocked: bool) {
        if let (Some(manager), Some(fx)) = (&mut self._manager, &mut self.effects) {
            let _ = manager.play(fx.contact(if blocked {2} else {1}, power));
        }
    }

    pub fn play_shot(&mut self, frame: bool) {
        if let (Some(manager), Some(fx)) = (&mut self._manager, &mut self.effects) {
            let _ = manager.play(fx.shot(frame));
        }
    }

    pub fn play_collapse(&mut self, bridge: bool, brick: bool, distance: f32) {
        if let (Some(manager), Some(fx)) = (&mut self._manager, &mut self.effects) {
            let _ = manager.play(fx.collapse(bridge, brick, distance));
        }
    }

    pub fn play_bark(&mut self, bark: &KnoxBarkEvent) {
        let Some(track) = self.radio_track.as_mut() else {
            return;
        };
        let sound = synthesize_radio_bark(bark.pitch_hz, bark.duration_sec);
        if let Err(err) = track.play(sound) {
            eprintln!("[audio] failed to play Knox bark: {err}");
        }
    }
}

/// Synthesizes a compact brass-lantern radio transmission (squelch click + cadence tones + tail).
fn synthesize_radio_bark(pitch_hz: f32, duration_sec: f32) -> StaticSoundData {
    let base_hz = if pitch_hz.is_finite() {
        pitch_hz.clamp(120.0, 420.0)
    } else {
        200.0
    };
    let dur = if duration_sec.is_finite() {
        duration_sec.clamp(0.35, 1.8)
    } else {
        1.0
    };
    let total_samples = (dur * SAMPLE_RATE as f32) as usize;
    let mut frames = Vec::with_capacity(total_samples);

    let click_len = (0.025 * SAMPLE_RATE as f32) as usize;
    let mut noise_seed: u32 = 0x9E37_79B9;
    let mut next_noise = || {
        noise_seed = noise_seed
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        ((noise_seed >> 16) as f32 / 32_768.0) - 1.0
    };

    for i in 0..total_samples {
        let t = i as f32 / SAMPLE_RATE as f32;
        let sample = if i < click_len || i + click_len >= total_samples {
            // Crisp radio squelch click at start and end of transmission.
            next_noise() * 0.22
        } else {
            // Syllabic AM cadence envelope mimicking terse tactical radio speech.
            let syllable = (t * 7.8).sin().max(0.0).powf(0.65);
            let env = (t / 0.05).min(1.0) * ((dur - t) / 0.08).clamp(0.0, 1.0);
            let vibrato = 1.0 + (t * 5.2).sin() * 0.06;
            let f0 = base_hz * vibrato;
            let carrier = (t * std::f32::consts::TAU * f0).sin() * 0.45
                + (t * std::f32::consts::TAU * f0 * 2.0).sin() * 0.25
                + (t * std::f32::consts::TAU * f0 * 3.0).sin() * 0.12;
            (carrier * syllable + next_noise() * 0.04) * env * 0.48
        };
        frames.push(Frame::new(sample, sample));
    }

    StaticSoundData {
        sample_rate: SAMPLE_RATE,
        frames: Arc::from(frames),
        settings: StaticSoundSettings::new(),
        slice: None,
    }
}

/// Synthesizes a seamless looping tonal stem for adaptive exploration/combat/climax crossfading.
fn synthesize_music_stem(root_hz: f32, pulse_hz: f32, percussive: bool) -> StaticSoundData {
    let dur = 4.0_f32;
    let total_samples = (dur * SAMPLE_RATE as f32) as usize;
    let mut frames = Vec::with_capacity(total_samples);
    for i in 0..total_samples {
        let t = i as f32 / SAMPLE_RATE as f32;
        let pad = (t * std::f32::consts::TAU * root_hz).sin() * 0.25
            + (t * std::f32::consts::TAU * root_hz * 1.4983).sin() * 0.14;
        let pulse = if percussive {
            let beat = (t * std::f32::consts::TAU * pulse_hz)
                .sin()
                .max(0.0)
                .powf(4.0);
            beat * 0.22
        } else {
            0.08 + 0.04 * (t * std::f32::consts::TAU * 0.25).sin()
        };
        let s = (pad * (0.55 + pulse)
            + if percussive {
                (t * std::f32::consts::TAU * root_hz * 0.5).sin() * pulse * 0.45
            } else {
                0.0
            })
            * 0.35;
        frames.push(Frame::new(s, s));
    }
    StaticSoundData {
        sample_rate: SAMPLE_RATE,
        frames: Arc::from(frames),
        settings: StaticSoundSettings::new()
            .volume(Decibels(-60.0))
            .loop_region(0.0..),
        slice: None,
    }
}
