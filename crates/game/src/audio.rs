use std::sync::Arc;

use kira::effect::distortion::{DistortionBuilder, DistortionKind};
use kira::effect::filter::{FilterBuilder, FilterMode};
use kira::sound::static_sound::{StaticSoundData, StaticSoundSettings};
use kira::track::{TrackBuilder, TrackHandle};
use kira::{AudioManager, AudioManagerSettings, Decibels, DefaultBackend, Frame};
use orbital_rebellion_engine::KnoxBarkEvent;

const SAMPLE_RATE: u32 = 44_100;

/// Radio-filtered audio bus for Knox's Lantern Core transmissions (`kira 0.12.6`).
/// Falls back silently if no audio output device is available (e.g., headless CI / smoke test).
pub struct KnoxRadioAudio {
    _manager: Option<AudioManager<DefaultBackend>>,
    radio_track: Option<TrackHandle>,
}

impl KnoxRadioAudio {
    pub fn new() -> Self {
        let Ok(mut manager) = AudioManager::<DefaultBackend>::new(AudioManagerSettings::default())
        else {
            eprintln!("[audio] no output device available; Knox radio running muted");
            return Self {
                _manager: None,
                radio_track: None,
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

        Self {
            _manager: Some(manager),
            radio_track,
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
        noise_seed = noise_seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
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
