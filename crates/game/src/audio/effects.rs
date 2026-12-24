//! Synthesize the short effects once when opening the device. Playing an
//! effect shares its PCM buffer, even during a burst of broken cover.
use super::{Decibels, Frame, SAMPLE_RATE, StaticSoundData, StaticSoundSettings};
use orbital_rebellion_engine::FrameModelKind;
use std::{f32::consts::TAU, sync::Arc};

pub(super) struct Effects {
    shots: [StaticSoundData; 2],
    breaks: [StaticSoundData; 3],
    melee: [StaticSoundData; 3],
    belt: [[StaticSoundData; 2]; 2],
    last_latch: Option<(u32, FrameModelKind, bool)>,
    variation: Dice,
}

impl Effects {
    pub fn new() -> Self {
        Self {
            shots: [gunshot(false), gunshot(true)],
            breaks: [
                collapse(false, false),
                collapse(false, true),
                collapse(true, false),
            ],
            variation: Dice(534327),
            melee: [hammer(0), hammer(1), hammer(2)],
            belt: [false, true].map(|axe| [latch(axe, false), latch(axe, true)]),
            last_latch: None,
        }
    }

    pub fn shot(&mut self, frame: bool) -> StaticSoundData {
        self.shots[usize::from(frame)]
            .playback_rate(self.variation.range(0.966, 1.034) as f64)
            .volume(Decibels(if frame { -4.5 } else { -6.5 }))
    }

    pub fn contact(&mut self, index: usize, power: f32) -> StaticSoundData {
        self.melee[index]
            .playback_rate((self.variation.range(0.96, 1.04) - (power - 1.) * 0.18) as f64)
            .volume(Decibels(if index == 0 {
                -12.
            } else {
                -7. + (power - 1.) * 5.
            }))
    }

    pub fn belt_tool(
        &mut self,
        pose: Option<(u32, f32)>,
        kind: Option<FrameModelKind>,
    ) -> Option<StaticSoundData> {
        // At 45% the hand meets the retaining saddle. Remember only the
        // side of that threshold so holding a tool through a combo is quiet.
        let current = pose
            .zip(kind)
            .map(|((id, lift), kind)| (id, kind, lift > 0.45));
        let previous = std::mem::replace(&mut self.last_latch, current);
        let (id, kind, free) = current?;
        if previous != Some((id, kind, !free)) {
            return None;
        }
        let index = match kind {
            FrameModelKind::Minuteman => 0,
            FrameModelKind::Vanguard => 1,
            _ => return None,
        };
        Some(
            self.belt[index][usize::from(!free)]
                .playback_rate(self.variation.range(0.98, 1.02) as f64)
                .volume(Decibels(if free { -10. } else { -8. })),
        )
    }

    pub fn collapse(&mut self, bridge: bool, brick: bool, distance: f32) -> StaticSoundData {
        let index = if bridge { 2 } else { usize::from(brick) };
        // A 7 m source is large enough that near-field falloff sounds
        // unnatural. Ease into inverse-distance gain beyond its footprint.
        let gain = -6. - 10. * (1. + (distance.max(0.) / 9.).powi(2)).log10();
        self.breaks[index]
            .playback_rate(self.variation.range(0.925, 1.075) as f64)
            .volume(Decibels(gain))
    }
}

struct Dice(u32);
impl Dice {
    fn range(&mut self, lo: f32, hi: f32) -> f32 {
        self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223);
        lo + (hi - lo) * ((self.0 >> 8) as f32 / 16777216.)
    }
}

const SR: f32 = SAMPLE_RATE as f32;

struct Mix {
    frames: Vec<Frame>,
    seed: Dice,
}

impl Mix {
    fn new(seconds: f32, seed: u32) -> Self {
        Self {
            frames: vec![Frame::new(0., 0.); (seconds * SR) as usize],
            seed: Dice(seed),
        }
    }

    fn layer(
        &mut self,
        start: f32,
        decay: f32,
        gain: f32,
        pan: f32,
        mut sample: impl FnMut(f32, &mut Dice) -> f32,
    ) {
        let attack = 0.0007_f32.min(decay * 0.12);
        let left = (1. - pan).sqrt() * gain;
        let right = (1. + pan).sqrt() * gain;
        let fade = (-1. / (decay * SR)).exp();
        let mut level = 1.;
        for (i, frame) in self
            .frames
            .iter_mut()
            .skip((start * SR) as usize)
            .take((decay * 7. * SR) as usize)
            .enumerate()
        {
            let t = i as f32 / SR;
            let v = sample(t, &mut self.seed) * level * (t / attack).min(1.);
            frame.left += left * v;
            frame.right += right * v;
            level *= fade;
        }
    }

    fn mode(&mut self, start: f32, hz: f32, decay: f32, gain: f32, pan: f32) {
        self.layer(start, decay, gain, pan, |t, _| (TAU * hz * t).sin());
    }

    fn noise(&mut self, start: f32, cutoff: f32, decay: f32, gain: f32, pan: f32) {
        let alpha = 1. - (-TAU * cutoff / SR).exp();
        let mut value = 0.;
        let mut dc = 0.;
        self.layer(start, decay, gain, pan, |_, rng| {
            value += alpha * (rng.range(-1., 1.) - value);
            dc += 0.007 * (value - dc);
            value - dc
        });
    }

    fn blow(&mut self, start: f32, base: f32, decay: f32, gain: f32) {
        // A pitch fall over the first 35 ms gives the low pressure wave
        // a sharp front without sustaining a musical bass note.
        self.layer(start, decay, gain, 0., |t, _| {
            (TAU * base * (t + 0.045 * (1. - (-58. * t).exp()))).sin()
        });
        self.noise(start, 550., decay * 1.24, gain * 2.55, 0.);
        self.noise(start, 6800., decay * 0.22, gain * 1.14, 0.);
    }

    fn finish(mut self) -> StaticSoundData {
        // Staggered wall reflections with progressively muffled repeats.
        for (delay, left, right) in [
            (0.072, 0.21, 0.11),
            (0.118, 0.09, 0.17),
            (0.192, 0.071, 0.095),
        ] {
            let delay = (delay * SR) as usize;
            let mut echo = Frame::new(0., 0.);
            for i in delay..self.frames.len() {
                let tapped = self.frames[i - delay];
                echo.left += 0.29 * (tapped.right - echo.left);
                echo.right += 0.29 * (tapped.left - echo.right);
                self.frames[i].left += echo.left * left;
                self.frames[i].right += echo.right * right;
            }
        }
        let n = self.frames.len();
        for (i, f) in self.frames.iter_mut().enumerate() {
            let level = 0.91 * ((n - 1 - i) as f32 / (SR * 0.048)).min(1.);
            f.left = f.left.tanh() * level;
            f.right = f.right.tanh() * level;
        }
        StaticSoundData {
            sample_rate: SAMPLE_RATE,
            frames: Arc::from(self.frames),
            settings: StaticSoundSettings::new(),
            slice: None,
        }
    }
}

fn latch(axe: bool, locking: bool) -> StaticSoundData {
    let mut mix = Mix::new(0.48, if axe { 671 } else { 574 });
    // Pan toward the carrying hip. The pick has a loose metal catch,
    // while the axe has a shorter, higher-pitched powered latch.
    let (pan, hz) = if axe { (-0.30, 1090.) } else { (0.30, 680.) };
    if locking {
        mix.blow(0., 81., 0.046, 0.62);
        mix.mode(0.004, 194., 0.064, 0.32, pan);
    } else {
        mix.noise(0.016, 2350., 0.047, 0.51, pan);
    }
    let click = if locking { 0.038 } else { 0. };
    mix.mode(click, hz, 0.022, 0.67, pan);
    mix.mode(click, hz * 2.46, 0.031, 0.24, pan);
    mix.noise(click, 7200., 0.008, 0.92, pan);
    if axe {
        let slide = if locking { -186. } else { 186. };
        mix.layer(click + 0.006, 0.047, 0.18, pan, |t, _| {
            (TAU * (496. * t + slide * t * t)).sin()
        });
    } else {
        mix.mode(click + 0.027, 472., 0.033, 0.31, pan);
        mix.noise(click + 0.039, 4100., 0.019, 0.52, pan);
    }
    mix.finish()
}

fn hammer(index: usize) -> StaticSoundData {
    let mut track = Mix::new(1.12, 5341 + index as u32);
    if index == 0 {
        for i in 0..12 {
            let u = i as f32 / 11.;
            let gain = (u * std::f32::consts::PI).sin();
            track.noise(0.012 * i as f32, 310. + 2100. * u, 0.056, gain, u - 0.5);
            track.mode(
                0.012 * i as f32,
                90. + 220. * u,
                0.022,
                0.085 * gain,
                0.5 - u,
            );
        }
    } else {
        let pitch = if index == 2 { 1.57 } else { 1. };
        track.blow(0.0, 48. * pitch, 0.092, 0.83);
        for (i, f) in [144., 267., 461., 897., 1143., 2641.].iter().enumerate() {
            let pan = (i as f32 * 3.).cos() * 0.39;
            track.mode(
                0.001 * i as f32,
                f * pitch,
                0.21,
                0.22 / (1. + i as f32 * 0.33),
                pan,
            );
        }
        track.noise(0.009, 4600., 0.09, 0.9, -0.2);
        track.blow(0.077, 61., 0.105, 0.29);
    }
    track.finish()
}

fn gunshot(frame: bool) -> StaticSoundData {
    let mut mix = Mix::new(
        if frame { 1.35 } else { 0.87 },
        if frame { 7714 } else { 94100 },
    );
    let scale = if frame { 1. } else { 1.58 };
    mix.noise(0., 9500., 0.005, 1.4, 0.);
    mix.blow(0.002, 47. * scale, 0.125 / scale, 1.06);
    mix.mode(0.005, 139. * scale, 0.052, 0.49, 0.);
    mix.mode(0.01, 547. * scale, 0.026, 0.183, 0.08);
    // Falling coil whine, two short metallic action clicks and a diffuse
    // wash on either side of the listener.
    mix.layer(0.001, 0.038, 0.21, 0., |t, _| {
        (TAU * scale * (380. * t + 41. * (1. - (-44. * t).exp()))).sin()
    });
    for (t, hz) in [(0.055, 1680.), (0.102, 870.)] {
        mix.noise(t / scale, 5200., 0.007, 0.48, 0.21);
        mix.mode(t / scale, hz * scale, 0.019, 0.12, 0.21);
    }
    for side in [-1., 1.] {
        mix.noise(
            0.032 + 0.012 * side,
            1160.,
            0.207 / scale,
            0.53,
            side * 0.84,
        );
    }
    mix.finish()
}

fn collapse(bridge: bool, brick: bool) -> StaticSoundData {
    let mut mix = Mix::new(
        if bridge { 3.18 } else { 2.15 },
        if brick { 1510 } else { 5543 },
    );
    mix.blow(0., 37., 0.173, 0.85);
    mix.blow(0.19, 64., 0.111, 0.58);
    for side in [-1., 1.] {
        mix.noise(0.081 + side * 0.026, 342., 0.46, 1.34, side * 0.77);
    }
    // A few beams fracture in quick succession. Bricks tumble in shorter,
    // brighter clusters with inharmonic collisions against the paving.
    let count = if brick { 86 } else { 47 };
    for i in 0..count {
        let t = 0.014 + 1.35 * (i as f32 / count as f32).powf(1.58);
        let start = t + mix.seed.range(0., 0.069);
        let pan = mix.seed.range(-0.79, 0.79);
        let pitch = mix.seed.range(0.61, 1.54) * (if brick { 610. } else { 178. });
        let amplitude = mix.seed.range(0.28, 0.78) * (-1.08 * t).exp();
        let ring = if brick { 0.024 } else { 0.048 };
        mix.noise(
            start,
            if brick { 7200. } else { 3220. },
            0.014,
            amplitude,
            pan,
        );
        mix.mode(start, pitch, ring, amplitude * 0.35, pan);
        mix.mode(start, pitch * 2.76, ring * 0.57, amplitude * 0.19, pan);
        mix.noise(start + 0.027, 2460., 0.015, amplitude * 0.64, pan);
    }
    if bridge {
        // The larger beams reach the water first. High, small splashes
        // follow with increasingly wide stereo dispersion.
        for side in [-1., 1.] {
            for n in 0..10 {
                let t = 0.34 + 0.084 * n as f32 + 0.044 * side;
                let gain = 0.81 * (-0.21 * n as f32).exp();
                mix.noise(t, 435., 0.29, gain, side * 0.51);
                mix.noise(t + 0.071, 3650., 0.41, gain * 0.48, side * 0.89);
            }
        }
        for _ in 0..62 {
            let t = mix.seed.range(0.62, 2.36);
            let pan = mix.seed.range(-0.94, 0.94);
            let hz = mix.seed.range(386., 2450.);
            mix.layer(t, 0.014, 0.048, pan, |t, _| {
                (TAU * hz * t * (1. + t * 16.)).sin()
            });
        }
    }
    mix.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn belt_clicks_once_each_way_and_stays_quiet_on_reset_or_frame_change() {
        let mut bank = Effects::new();
        for (index, kind) in [FrameModelKind::Minuteman, FrameModelKind::Vanguard]
            .into_iter()
            .enumerate()
        {
            for (lift, cue) in [
                (0.1, None),
                (0.45, None),
                (0.48, Some(0usize)),
                (1., None),
                (1., None),
                (0.58, None),
                (1., None),
                (0.44, Some(1)),
                (0.2, None),
            ] {
                let sound = bank.belt_tool(Some((1, lift)), Some(kind));
                match cue {
                    Some(i) => assert!(Arc::ptr_eq(
                        &sound.unwrap().frames,
                        &bank.belt[index][i].frames
                    )),
                    None => assert!(sound.is_none()),
                }
            }
            assert!(bank.belt_tool(Some((2, 1.)), Some(kind)).is_none());
            assert!(bank.belt_tool(None, None).is_none());
            assert!(bank.belt_tool(Some((2, 0.2)), Some(kind)).is_none());
        }
    }

    #[test]
    fn effects_have_stereo_detail_headroom_and_silent_ends() {
        let bank = Effects::new();
        for sound in bank
            .shots
            .iter()
            .chain(&bank.breaks)
            .chain(&bank.melee)
            .chain(bank.belt.iter().flatten())
        {
            let frames = &sound.frames;
            assert!(
                frames
                    .iter()
                    .all(|f| f.left.abs() <= 0.92 && f.right.abs() <= 0.92)
            );
            assert!(frames.iter().any(|f| (f.left - f.right).abs() > 0.03));
            assert!(frames.iter().any(|f| f.left.abs() > 0.52));
            for f in [frames.first().unwrap(), frames.last().unwrap()] {
                assert_eq!((f.left, f.right), (0., 0.));
            }
        }
    }
}
