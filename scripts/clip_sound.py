"""Synthesize the Orbital Rebellion capture scores without source recordings.

Run `python scripts/clip_sound.py combat combat.wav` for a 48 kHz stereo PCM file.
Cues use seconds except the edit list, which uses 60 fps frame numbers.
"""

import argparse
from pathlib import Path

import numpy as np
from scipy import ndimage, signal
from scipy.io import wavfile

RATE = 48_000
FPS = 60
CUTS = {
    "militia": (132, 132, 132, 132),
    "crown": (132, 132, 132, 132),
    "infantry": (132, 132, 132),
    "sectors": (180, 150, 180),
    "combat": (296,),
    "breach": (140, 140, 140),
    "ironwall": (252, 270),
    "shatter": (240, 270),
    "deploy": (240, 228),
    "melee": (218, 124, 84, 102),
    "aftershock": (214, 142, 160),
    "grip": (150, 150, 210),
    "tools": (252, 252),
    "maneuvers": (264, 264),
    "boost": (264, 264),
    "traverse": (116, 140, 138, 134),
    "pauldrons": (66,) * 8,
    "machinery": (132,) * 4,
    "rainfall": (176,) * 3,
    "lightfall": (192, 156, 180),
    "radiance": (156, 108, 114, 150),
    "stormfront": (528,),
    "afterlight": (156, 180, 192),
}
SHOTS = (40, 95, 152, 207, 262)
TAU = 2 * np.pi


def ramp(t):
    """A smooth, finite fade with flat endpoints."""
    u = np.clip(t, 0, 1)
    return u * u * (3 - 2 * u)


def times(duration):
    return np.arange(round(duration * RATE)) / RATE


class Score:
    def __init__(self, name):
        self.name = name
        self.duration = sum(CUTS[name]) / FPS
        self.audio = np.zeros((sum(CUTS[name]) * (RATE // FPS), 2))
        self.rng = np.random.default_rng(1776 + tuple(CUTS).index(name))

    def noise(self, size, low, high):
        sos = signal.butter(2, (low, high), btype="bandpass", fs=RATE, output="sos")
        x = signal.sosfilt(sos, self.rng.standard_normal(size))
        return x / max(np.std(x), 1e-6)

    def add(self, start, x, pan=0):
        """Constant-power pan. A pair of values moves the source across the field."""
        if isinstance(pan, tuple):
            pan = np.linspace(*pan, len(x))
        angle = (1 + pan) * np.pi / 4
        i = round(start * RATE)
        lo, hi = max(0, i), min(i + len(x), len(self.audio))
        if hi > lo:
            stereo = np.column_stack((x * np.cos(angle), x * np.sin(angle)))
            self.audio[lo:hi] += stereo[lo - i:hi - i]

    def hiss(self, start, length, band, volume, pan=0, rise=0.006, decay=4):
        t = times(length)
        env = ramp(t / rise) * np.exp(-decay * np.maximum(t - rise, 0) / length)
        env *= ramp((t[-1] - t) / min(length * 0.24, 0.2))
        self.add(start, self.noise(len(t), *band) * env * volume, pan)

    def strike(self, start, length, hz, volume, pan=0, bend=0, rise=0.003):
        """Phase-integrated exponential pitch bend, in Hz above the resting pitch."""
        t = times(length)
        tau = 0.098 * length
        phase = hz * t + bend * tau * (1 - np.exp(-t / tau))
        env = ramp(t / rise) * np.exp(-5.4 * t / length) * ramp((t[-1] - t) / 0.009)
        self.add(start, np.sin(TAU * phase) * env * volume, pan)

    def drift(self, start, length, hz, volume, pan, bend=0):
        # Detuned partials drift independently. A slow bow attack overlaps cuts.
        t = times(length)
        v = t / length
        glide = hz * t + bend * length * (v**3 - 0.5 * v**4)
        vibrato = 0.037 * np.sin(TAU * t * 1.68)
        osc = np.sin(TAU * (glide + vibrato))
        osc += 0.38 * np.sin(TAU * (glide * 2.003 + 0.08))
        osc += 0.23 * np.sin(TAU * (glide * 3.006 - vibrato))
        env = ramp(t / (length * 0.24)) * ramp((t[-1] - t) / (length * 0.42))
        self.add(start, volume * env * osc, pan)

    def chord(self, at, span, bass, intervals, level=1):
        self.drift(at - 0.11, span + 0.48, bass, 0.088 * level, 0)
        for i, semitones in enumerate(intervals):
            hz = bass * 2 ** (semitones / 12)
            for side in (-1, 1):
                detune = 1 + side * (0.0021 + 0.0006 * i)
                self.drift(at + 0.055*i, span + 0.29, hz * detune,
                           level * 0.035 / (1 + 0.24*i), side * 0.59)

    def clang(self, at, note, scale, pan, length=0.6):
        # Inharmonic resonances of the plate outlast the initial impact.
        for partial, gain in ((1, 0.55), (1.51, 0.29), (2.79, 0.2), (4.43, 0.1)):
            self.strike(at, length / partial**0.42, note * partial,
                        gain * scale, pan, note * 0.018)
        self.hiss(at, 0.13, (1250, 5600), scale * 0.33, pan, rise=0.0012)

    def latch(self, at, pan, strength=1):
        self.hiss(at, 0.12, (460, 1950), 0.063 * strength, pan)
        self.clang(at + 0.047, 514, 0.081 * strength, pan, 0.235)
        self.strike(at + 0.061, 0.18, 131, 0.104 * strength, pan, 38)

    def transition(self, at, direction, high=False):
        if at > 0:
            self.hiss(at - 0.42, 0.51, (270, 3900 if high else 1700),
                      0.061, (-direction, direction), 0.39, 15)
            self.drift(at - 0.36, 0.47, 136 if high else 59, 0.032,
                       (-direction, direction), 225 if high else 76)
        self.strike(at, 0.82, 51 if high else 45, 0.49, bend=106)
        self.hiss(at, 0.76, (74, 420), 0.121, direction * 0.14)
        self.hiss(at + 0.017, 0.38, (750, 3870), 0.051, direction * 0.43)

    def weather(self, strength):
        for pan in (-0.78, 0.78):
            t = times(self.duration)
            gusts = 0.73 + 0.22*np.sin(TAU * (t*0.36 + pan))
            self.add(0, self.noise(len(t), 94, 492) * gusts * 0.027 * strength, pan)
            self.add(0, self.noise(len(t), 1600, 6350) * 0.005 * strength, pan)
        for _ in range(round(29 * strength * self.duration)):
            self.hiss(self.rng.uniform(0, self.duration), 0.039, (1500, 8300),
                      self.rng.uniform(0.003, 0.017), self.rng.uniform(-1, 1), 0.001)

    def showroom(self):
        crown = self.name == "crown"
        roots = (55, 65.406, 43.654, 48.999) if crown else (49, 58.27, 38.891, 43.654)
        self.weather(0.24 if crown else 0.56)
        for i, bass in enumerate(roots):
            at = i * 132 / FPS
            side = 0.74 if i % 2 else -0.74
            self.chord(at, 2.2, bass, (12, 19, 26, 31) if crown else (7, 12, 19, 27))
            # Keep a common upper voice over the changing bass. The last
            # phrase descends into the low end of the final mechanical lock.
            lead = ((330, 392, 440, 293.66) if crown else (196, 233.08, 196, 174.61))[i]
            self.drift(at + 0.14, 1.94, lead, 0.047, -side * 0.5, -1.8)
            self.drift(at + 1.14, 1.21, lead * 0.75, 0.034, side * 0.47, -0.9)
            self.transition(at, side, crown)
            self.latch(at + 0.118, -side * 0.6, 0.79)
            # Secondary piston, synchronized to the midpoint of each reveal.
            self.strike(at + 1.095, 0.54, bass, 0.22, bend=67)
            self.hiss(at + 1.11, 0.32, (100, 710), 0.065, -side)
            if crown:
                self.drift(at + 0.08, 1.87, 196 + i * 6, 0.027, (side, -side), 63)
                self.hiss(at + 0.27, 1.55, (1100, 7400), 0.009, (side, -side), 0.61)
                sequence = ((6, 8, 9, 12), (9, 8, 6), (6, 8, 12), (12, 9, 8, 6))[i]
                for j, mult in enumerate(sequence):
                    self.strike(at + 0.42 + 0.184*j, 1.16, mult*bass,
                                0.065, (-1)**j*0.44, rise=0.008)
            else:
                self.clang(at + 0.012, bass * 3, 0.164, side * 0.23, 1.23)
                self.drift(at + 0.33, 1.22, bass*1.48, 0.079, side * 0.27, 3)
                self.hiss(at + 0.74, 0.82, (412, 2300), 0.014, (side, -side), 0.215)
                self.latch(at + 1.46, side, 0.68)
            if i == 0:
                self.clang(at + 1.65, 385 if crown else 182, 0.104, side)
            elif i == 1:
                self.hiss(at + 1.27, 0.73, (210, 3600), 0.037, (-side, side), 0.34)
                self.drift(at + 1.39, 0.7, 187, 0.028, side, -97)
            elif i == 2:
                self.strike(at + 1.65, 0.7, 41, 0.36, bend=65)
                self.clang(at + 1.65, 109, 0.16, -side, 0.84)
            else:
                self.latch(at + 1.6, -side, 1.35)
                self.strike(at + 1.66, 0.56, 53, 0.4, bend=62)

    def pauldrons(self):
        """A two-beat mechanical pulse beneath each shoulder close-up."""
        span = CUTS[self.name][0] / FPS
        self.weather(0.17)
        for i, bass in enumerate((49., 43.654, 55., 36.71)):
            self.chord(2*i*span, span*2, bass, (12, 19, 26), 0.76)
        for i, note in enumerate((196., 220., 174.61, 196., 293.66, 330., 220., 293.66)):
            at = i*span
            crown = i >= 4
            side = 0.35 if i in (1, 4, 7) else -0.35
            self.strike(at, 0.59, 58 if crown else 49, 0.29, bend=61)
            self.hiss(at, 0.23, (114, 624), 0.046, side, 0.016)
            self.clang(at + 0.033, note, 0.089, -side, 0.68)
            self.drift(at + 0.042, span, note, 0.029, (side, -side), 2 if crown else -2)
            self.strike(at + span/2, 0.41, note/2, 0.12, side, 33)
            self.hiss(at + span/2, 0.14, (740, 3210), 0.026, -side)

    def machinery(self):
        """A sustained bow, vented hydraulics and alternating steel footplates."""
        span = CUTS[self.name][0] / FPS
        self.weather(0.14)
        for i, (root, steps) in enumerate(((36.71, (39, 92)), (43.65, (35, 86)),
                                           (55., (28, 69)), (36.71, (36, 87)))):
            at = i * span
            side = 0.52 if i == 1 else -0.52
            self.chord(at, span, root, (7, 19, 26), 0.72)
            self.drift(at, span, 220., 0.042, (side, -side), -2.)
            self.clang(at + 0.012, 3*root, 0.14, side, 1.44)
            self.strike(at, 0.74, 49, 0.31, bend=65)
            for j, frame in enumerate(steps):
                t = at + frame/FPS
                pan = side * (-1)**j
                self.drift(t - 0.38, 0.43, 146 + 31*i, 0.044, (-pan, pan), 81)
                self.hiss(t - 0.32, 0.4, (460, 2880), 0.052, pan, 0.25)
                self.strike(t, 0.53, 54 + 4*j, 0.37, pan, 109)
                self.hiss(t, 0.28, (74, 427), 0.095, pan)
                self.clang(t + 0.018, 157 + 12*i, 0.137, -pan, 0.42)
            self.latch(at + 1.77, -side, 0.77)
        self.clang(self.duration - 0.78, 293.66, 0.13, 0.05, 1.18)

    def infantry(self):
        self.weather(0.76)
        for i, bass in enumerate((49, 58.27, 43.654)):
            at = i * 132 / FPS
            self.chord(at, 2.2, bass, (12, 19, 27), 0.61)
            self.transition(at, 0.59 if i == 1 else -0.59, i == 1)
            # The animated full stride covers 2.86 m at 5.4 m/s.
            for j in range(8):
                foot = at + 0.095 + j * 2.86 / (5.4 * 2)
                side = (-1)**j
                pan = side * 0.24
                strength = self.rng.uniform(0.91, 1.1)
                self.hiss(foot - 0.11, 0.25, (570, 2200), 0.037, -pan, 0.085)
                self.strike(foot, 0.19, self.rng.uniform(83, 101),
                            0.212 * strength, pan, 74)
                self.hiss(foot, 0.165, (152, 675), 0.117 * strength, pan, 0.002)
                self.hiss(foot + 0.037, 0.18, (890, 3700), 0.057, pan, 0.012)
                if i == 1:
                    self.clang(foot + 0.03, 409, 0.039, pan, 0.125)
                else:
                    for _ in range(7):
                        self.hiss(foot + self.rng.uniform(0.01, 0.104), 0.025,
                                  (1200, 4900), 0.021, pan, 0.0014)
                if j in (1, 5):
                    self.latch(foot + 0.089, side * 0.47, 0.49)
            if i == 2:
                self.strike(at + 0.71, 1.5, 42, 0.35, bend=47)
                self.hiss(at + 0.71, 1.35, (80, 600), 0.094, -0.63)

    def rainfall(self):
        """A distant bell over bowed strings, from paving to open water."""
        span = CUTS[self.name][0] / FPS
        self.weather(1.13)
        self.water(span - 0.24, span + 0.51)
        self.water(2*span - 0.22, span + 0.22, surf=True)
        for side in (-0.78, 0.78):
            self.hiss(-0.23, span + 0.62, (850, 7220), 0.018, side, 0.25, 1.42)
        # A single thunder roll carries over the first cut. Each echo loses
        # high frequencies as the sound spreads out along the valley.
        for delay, pan, high, level in ((0., -0.42, 425, 0.068), (0.19, -0.2, 168, 0.11),
                                        (0.76, 0.32, 112, 0.089), (1.28, 0.58, 84, 0.067)):
            self.hiss(1.79 + delay, 2.68, (31, high), level, pan, 0.13 + delay*0.32)
        self.clang(0.49, 293.66, 0.145, -0.18, 5.28)
        self.strike(0.55, 5.71, 146.83, 0.081, 0.29, rise=0.14)
        for i, (root, steps) in enumerate(((73.42, (7, 15, 19)), (43.65, (12, 19, 28)),
                                            (58.27, (7, 16, 23)))):
            self.chord(i*span, span, root, steps, 0.74)
        self.drift(span, span*2, 293.66, 0.033, (-0.44, 0.36), -0.6)
        self.strike(2*span + 0.13, 3.05, 220., 0.097, -0.27, rise=0.038)

    def lightfall(self):
        """Footfalls on soaked paving give way to a creek and the open sea."""
        street, creek, coast = (frames / FPS for frames in CUTS[self.name])
        sea = street + creek
        self.weather(0.94)
        self.water(street - 0.26, creek + 0.47)
        self.water(sea - 0.24, coast + 0.24, surf=True)
        self.chord(0., street, 55., (12, 15, 19), 0.77)
        self.chord(street, creek, 43.65, (12, 16, 19, 26), 0.92)
        self.chord(sea, coast, 65.41, (7, 14, 16, 24), 0.86)
        self.drift(0.15, sea + 0.71, 329.63, 0.023, (0.42, -0.27), -0.85)
        # At three-quarter speed the Minuteman plants every ~35 video frames.
        for i, frame in enumerate((33, 68, 103, 138, 173)):
            at = frame / FPS
            side = 0.31 - 0.14*i + 0.073*(-1)**i
            gain = (0.39, 0.58, 0.84, 1., 0.72)[i]
            self.hiss(at - 0.21, 0.27, (255, 1770), 0.063*gain, side, 0.16)
            self.strike(at, 0.66, 48 + 2*(i % 2), 0.41*gain, side, 78)
            self.clang(at + 0.01, 147 + 11*(i % 2), 0.117*gain, side, 0.39)
            self.hiss(at, 0.52, (72, 422), 0.115*gain, side)
            self.hiss(at + 0.03, 0.47, (760, 5080), 0.069*gain, (side, 2*side), 0.043)
        self.clang(street + 0.07, 261.63, 0.17, -0.45, 3.73)
        self.strike(street + 0.13, 2.94, 130.81, 0.087, 0.24, rise=0.12)
        # Low tones rise over the wash as the lantern turns toward the lens.
        self.drift(sea - 0.14, coast, 97.99, 0.075, -0.19, -0.87)
        self.drift(sea + 0.11, coast, 146.83, 0.059, 0.22, -0.52)
        self.hiss(sea + 0.19, coast, (31, 152), 0.103, (-0.53, 0.39), 0.86)

    def radiance(self):
        """A three-note bell call passes from steel to timber to open water."""
        street, armor, crossing, coast = (n / FPS for n in CUTS[self.name])
        bridge = street + armor
        sea = bridge + crossing
        self.weather(0.79)
        # The roof muffles the rain. The river starts under the cut, then
        # broadens into stereo surf around the stern.
        t = times(self.duration)
        cover = ramp((t - bridge + 0.15) / 0.27) * ramp((sea - t) / 0.28)
        self.audio *= (1. - 0.72 * cover)[:, None]
        self.water(bridge - 0.16, crossing + 0.32)
        self.water(sea - 0.21, coast + 0.21, surf=True)
        self.chord(0., street, 49., (12, 19, 26), 0.84)
        self.chord(street, armor, 58.27, (7, 16, 24), 0.87)
        self.chord(bridge, crossing, 43.65, (12, 19, 28), 0.61)
        self.chord(sea, coast, 65.41, (7, 14, 16, 24), 0.94)
        # At half speed each plant spans about 52 output frames. The first
        # two land heavily in the puddle, the last rings into the next shot.
        for i, frame in enumerate((49, 101, 153)):
            at = frame / FPS
            side = (0.18, -0.23, 0.26)[i]
            self.drift(at - 0.39, 0.41, 117, 0.036, (-side, side), 64)
            self.strike(at, 0.79, 49, 0.43, side, 102)
            self.hiss(at, 0.56, (68, 460), 0.127, side)
            self.clang(at + 0.017, (196., 293.66, 349.23)[i], 0.148, -side, 1.49)
            for ear in (-1, 1):
                self.hiss(at + 0.022, 0.45, (730, 6230), 0.044 - 0.01*i,
                          (side, 0.82*ear), 0.042)
        self.latch(street + 0.27, -0.37, 0.74)
        self.drift(street + 0.16, 1.56, 293.66, 0.037, (-0.52, 0.43), 8.)
        self.hiss(street + 0.22, 1.44, (323, 3450), 0.03, (-0.6, 0.47), 0.68)
        # Hollow echoes on the oak braces answer with a softened fifth.
        for i in range(3):
            at = bridge + 0.13 + i * 0.61
            self.strike(at, 0.62, 87.3, 0.183, -0.37, 18.)
            self.strike(at + 0.09, 0.51, 130.81, 0.098, 0.53, 9.)
        self.hiss(sea - 0.66, 1.38, (36, 190), 0.13, (-0.41, 0.35), 0.72)
        self.drift(sea - 0.24, coast + 0.33, 97.99, 0.055, 0.13, 0.4)
        for i, note in enumerate((196., 293.66, 392.)):
            at = sea + 0.09 + i * 0.46
            self.clang(at, note, 0.138 - 0.017*i, 0.24*i - 0.43, 3.39)
            self.strike(at + 0.06, 2.27, note * 1.002, 0.045, 0.49, rise=0.11)

    def stormfront(self):
        # Five rail reports against a descending bass line. Reverse the
        # metallic ricochets across the stereo field on the reaction shot.
        self.weather(1.17)
        for at, span, bass in ((0, 3., 55.), (3., 2.06, 49.),
                               (5.06, 1.47, 43.65), (6.53, 2.27, 41.2)):
            self.chord(at, span, bass, (12, 19, 26, 31), 0.91)
            self.strike(at, 1.6, bass, 0.19, bend=34.)
        for i, frame in enumerate((33, 151, 261, 369, 475)):
            at = frame / FPS
            side = (-0.26, -0.21, 0.52, -0.48, -0.26)[i]
            self.rail_shot(at, side, i)
            hit = at + (0.112, 0.089, 0.069, 0.053, 0.047)[i]
            self.clang(hit, 196., 0.46 if i == 2 else 0.23, -side, 0.93)
            for chip in range(8):
                self.strike(hit + 0.005*chip**2, 0.25, 1900 - 118*chip, 0.056,
                            (-side, (-1)**chip*0.91), 275.)
        for frame, pan in ((37, 0.46), (207, -0.22), (377, 0.54)):
            at = frame / FPS
            self.strike(at, 0.33, 119., 0.32, pan, 408.)
            self.hiss(at, 0.48, (215, 3600), 0.13, (pan, -pan))
            self.clang(at + 0.056, 383., 0.15, -pan)
        # Servo shove and the lingering low-frequency exhaust wake.
        self.latch(5.06, -0.28)
        self.hiss(311/FPS, 1.31, (69, 635), 0.24, (-0.64, 0.51), 0.03)
        self.drift(5.08, 1.16, 149., 0.092, (-0.35, 0.41), -91.)

    def afterlight(self):
        # A suspended bell figure in the opening rain returns over the jump.
        lamps, gun, flight = (n / FPS for n in CUTS[self.name])
        launch = lamps + gun
        self.weather(0.97)
        self.chord(0., lamps, 48.999, (19, 24, 27, 34))
        self.chord(lamps, gun, 43.65, (7, 19, 24, 31))
        self.chord(launch, flight, 65.41, (12, 19, 26, 28))
        for start, ratio in ((0.06, 1.), (launch + 0.11, 4/3)):
            for i, hz in enumerate((293.66, 392., 440., 587.33)):
                at = start + 0.42*i
                self.clang(at, hz*ratio, 0.11, 0.37*(-1)**i, 2.76)
                self.drift(at, 1.42, hz*ratio, 0.019, (-0.3, 0.48), -2.)
        for i in range(4):
            at = 0.29 + i*0.637
            self.strike(at, 0.48, 51., 0.31, 0.16, 69.)
            self.hiss(at + 0.02, 0.44, (632, 4700), 0.062, (0.19, -0.52))
        for i, frame in enumerate((33, 151)):
            at = lamps + frame / FPS
            self.rail_shot(at, -0.32, i)
            self.hiss(at + 0.015, 0.19, (1960, 8890), 0.1, (-0.41, 0.83))
            self.clang(at + 0.097, 213., 0.24, 0.57)
        lift = launch + 43/FPS
        burn = launch + 65/FPS
        self.latch(lift - 0.147, -0.38)
        self.strike(lift, 0.77, 62., 0.44, -0.23, 151.)
        self.drift(lift - 0.24, 1.14, 85., 0.069, (-0.32, 0.34), 162.)
        for ear in (-1, 1):
            self.hiss(burn, 1.64, (65, 620), 0.17, ear*0.44, 0.021)
            self.hiss(burn, 1.24, (1100, 6170), 0.047, (0., ear*0.87), 0.051)
        self.strike(launch + 2.42, 0.84, 49., 0.48, bend=96.)
        self.clang(launch + 2.45, 130.81, 0.26, 0.24, 1.2)

    def sectors(self):
        self.weather(1)
        for at, span, bass, side in ((0, 3, 55, -0.73), (3, 2.5, 48.999, 0.73),
                                     (5.5, 3, 41.203, -0.73)):
            self.chord(at, span, bass, (7, 14, 19, 24), 0.84)
            self.transition(at, side)
        # Bell resonance on the square, creaking bridge timbers and sea wash.
        self.clang(0.32, 220, 0.173, -0.39, 4.93)
        self.strike(0.34, 3.5, 222.1, 0.057, -0.27)
        self.latch(1.55, 0.54, 0.53)
        self.hiss(2.87, 2.75, (230, 2600), 0.054, (-0.78, 0.75), 0.76)
        for i in range(4):
            at = 3.33 + 0.38*i
            self.strike(at, 0.4, 108 + i*3, 0.125, 0.58, 76)
            self.hiss(at, 0.19, (330, 1680), 0.049, 0.55)
            self.drift(at, 0.28, 360 - i*19, 0.018, 0.44, -60)
        for side in (-0.88, 0.88):
            self.hiss(5.38, 3.52, (125, 1420), 0.066, side, 0.68, 2.15)
            self.hiss(5.83, 2.42, (870, 5620), 0.022, side, 0.7)
        self.strike(6.98, 1.9, 41, 0.42, bend=32)
        self.hiss(6.98, 1.79, (60, 529), 0.13, 0.32)

    def combat(self):
        self.weather(0.84)
        self.chord(0, 2.48, 49, (7, 12, 26), 0.75)
        self.chord(2.48, 2.54, 43.654, (7, 12, 24), 0.83)
        self.transition(0, -0.6)
        for i in range(10):
            step = 0.18 + 0.49 * i
            self.strike(step, 0.36, 54, 0.19, bend=73)
            self.latch(step, 0.3 * (-1)**i, 0.72)
        for i, frame in enumerate(SHOTS):
            at = frame / FPS
            pan = 0.121 + 0.025 * (-1)**i
            self.rail_shot(at, pan, i)

    def rail_shot(self, at, pan, i):
        # Charge before the muzzle, then a supersonic snap and pressure wave.
        self.drift(at - 0.188, 0.218, 292 + i*7, 0.017, pan, 237)
        self.hiss(at - 0.152, 0.172, (1500, 5400), 0.029, pan, 0.141)
        self.clang(at - 0.087, 451 + i*3, 0.078, pan, 0.138)
        self.hiss(at, 0.087, (1580, 9300), 0.275, pan, 0.0008)
        self.hiss(at, 0.277, (181, 2100), 0.282, pan, 0.0016)
        self.strike(at, 0.269, 92, 0.51, pan, 397, 0.001)
        self.strike(at + 0.006, 0.65, 48 + i % 2, 0.61, bend=103)
        self.strike(at + 0.009, 0.283, 360, 0.163, pan, 1173)
        side = 1 if pan > 0 else -1
        self.strike(at + 0.031, 0.512, 517 + i*9, 0.084, (pan, -0.41*side), 321)
        self.clang(at + 0.028, 287, 0.201, 0.22*side, 0.74)
        self.hiss(at + 0.092, 0.504, (430, 3700), 0.087, (pan, -0.84*side))
        self.hiss(at + 0.158, 0.63, (148, 900), 0.087, -0.65*side)
        self.latch(at + 0.325, 0.39*side, 1.23)

    def splinters(self, at, pan, scale):
        # Pine splits in a quick cascade, followed by longer hollow knocks as
        # the boards settle. Small chips travel farther across the stereo field.
        self.hiss(at, 0.18, (260, 4800), scale * 0.18, pan, 0.001)
        for i in range(8):
            tap = at + 0.004 * i**1.55
            pitch = self.rng.uniform(197, 642)
            volume = scale * (1 - 0.064*i)
            self.strike(tap, 0.11, pitch, volume * 0.15, pan, 173, 0.0009)
            self.hiss(tap, 0.044, (920, 8700), volume * 0.074, pan, 0.0007)
        for _ in range(24):
            landing = at + self.rng.uniform(0.112, 0.874)
            side = self.rng.uniform(-0.85, 0.85)
            level = scale * self.rng.uniform(0.021, 0.081) * (1 - 0.63*(landing-at))
            tone = self.rng.uniform(146, 490)
            self.strike(landing, 0.13, tone, level, side, 49, 0.001)
            self.hiss(landing, 0.077, (725, 6100), level * 0.68, side, 0.001)
            self.strike(landing + 0.054, 0.102, tone, level * 0.45, side, 28)

    def breach(self):
        self.weather(0.67)
        span = CUTS["breach"][0] / FPS
        for i, root in enumerate((49, 43.654, 36.708)):
            at = i * span
            self.chord(at, span, root, (12, 19, 26), 0.83)
            self.transition(at, 0.54 if i == 1 else -0.54)
            self.drift(at + 0.14, span, (293.66, 261.63, 220)[i], 0.039, -0.42, -2.)
        # Stagger the squad's footsteps and let the ruined carrier resonate.
        self.clang(0.157, 147, 0.14, -0.68, 2.41)
        for i in range(9):
            foot = 0.094 + i * 2.86 / (5.4 * 2)
            side = (-1)**i * 0.19
            self.strike(foot, 0.235, 86 + i, 0.18, side, 62)
            self.hiss(foot, 0.242, (148, 1260), 0.105, side, 0.003)
            self.hiss(foot + 0.094, 0.207, (430, 2870), 0.051, 0.63)
            self.clang(foot + 0.04, 460, 0.045, side, 0.172)
        # Minuteman boots travel 2.15 metres per step. The third footfall
        # coincides with the first crate and the fourth plants at the wall.
        for i in range(1, 5):
            foot = span + i * 2.15 / 6.8
            side = -0.54 + i * 0.19
            self.hiss(foot - 0.179, 0.23, (370, 1730), 0.061, side, 0.142)
            self.strike(foot, 0.59, 51, 0.41, side, 127)
            self.hiss(foot, 0.45, (68, 530), 0.145, side, 0.002)
            self.clang(foot, 174, 0.16, side, 0.53)
        self.splinters(span + 57/FPS, 0.28, 1.12)
        self.hiss(span + 1.33, 0.78, (510, 3550), 0.051, 0.17, 0.13)
        self.latch(span + 1.61, -0.27)
        shot = span*2 + 55/FPS
        self.drift(shot - 0.88, 0.9, 79, 0.063, (-0.25, -0.39), 168)
        self.rail_shot(shot, -0.36, 0)
        self.splinters(shot + 0.023, 0.31, 1.35)
        self.clang(shot + 0.41, 146.83, 0.092, -0.42, 1.56)

    def ram(self, cut, feet, boost, contact, pan, wet=False):
        """Shoulder brace, servo tension, jet ignition and first structural contact."""
        dash = cut + boost / FPS
        hit = cut + contact / FPS
        for i, frame in enumerate(feet):
            t = cut + frame / FPS
            side = pan * (1 - frame/125) + 0.17 * (-1)**i
            level = 1 if frame < boost else 0.72
            self.hiss(t - 0.151, 0.205, (285, 1850), 0.051*level, side, 0.137)
            self.strike(t, 0.46, 53 + 3*(i % 2), 0.32*level, side, 78)
            self.hiss(t, 0.31, (74, 448), 0.115*level, side, 0.002)
            self.clang(t + 0.013, 159 + 8*(i % 2), 0.114*level, side, 0.39)
            if wet and frame > contact:
                self.hiss(t + 0.02, 0.48, (480, 4100), 0.067, (side, side*2), 0.05)
        self.latch(dash - 0.42, pan, 1.43)
        self.drift(dash - 0.48, 0.58, 83, 0.067, (pan, 0.), 142)
        self.hiss(dash - 0.33, 0.39, (590, 5400), 0.074, pan, 0.31, 11)
        # The two nozzles fire a few milliseconds apart and vent outwards.
        for side in (-1, 1):
            start = dash + side * 0.005
            self.hiss(start, 0.49, (76, 960), 0.156, (pan, side*0.77), 0.008, 3)
            self.hiss(start, 0.35, (975, 7200), 0.056, side*0.63)
        self.strike(dash, 0.34, 78, 0.26, pan, 118)
        self.strike(hit, 0.72, 43, 0.81, bend=136, rise=0.001)
        self.strike(hit + 0.012, 0.39, 96, 0.39, pan, 304)
        self.hiss(hit, 0.66, (63, 550), 0.234, pan, 0.001)
        self.clang(hit + 0.02, 183, 0.21, -pan, 0.83)
        self.hiss(hit + 0.147, 0.63, (143, 1210), 0.081, -pan)
        self.latch(cut + feet[-1] / FPS + 0.18, -pan, 0.9)
        return hit

    def masonry(self, at, pan, scale):
        # A low rolling fracture carries the weight. Individual bricks tumble
        # and skip along the paving, each with its own pitch and rebound time.
        self.strike(at, 0.83, 48, 0.51*scale, pan, 69)
        self.hiss(at, 1.23, (45, 290), 0.22*scale, (pan, -pan), 0.041, 3.1)
        self.hiss(at, 0.75, (260, 1930), 0.169*scale, pan, 0.012)
        for _ in range(58):
            delay = self.rng.random()**1.9
            side = self.rng.uniform(-0.91, 0.91)
            when = at + 0.012 + 1.19 * delay
            gain = scale * self.rng.uniform(0.034, 0.112) * (1 - 0.68 * delay)
            pitch = self.rng.uniform(109, 450)
            self.hiss(when, 0.094, (462, 6350), gain, side, 0.0007)
            self.strike(when, 0.126, pitch, gain, side, 41, 0.001)
            self.hiss(when + 0.047 + 26/pitch, 0.06, (1050, 6210), gain*0.38, side)
        self.hiss(at + 0.21, 1.28, (510, 4680), 0.048*scale, (pan, -pan), 0.23)

    def timber_strain(self, at, span, pitch, pan):
        # Loaded joints slip in increasingly short pulses before the beam snaps.
        t = times(span)
        u = t / span
        pulses = np.maximum(0., np.sin(TAU * (5*u + 9*u*u)))**2
        pitch_curve = pitch * (1. - 0.35*u + 0.027*pulses + 0.06*np.sin(19.*u))
        phase = TAU * np.cumsum(pitch_curve) / RATE
        beam = np.sin(phase) + 0.54*np.sin(2.06*phase) + 0.36*np.sin(3.16*phase)
        beam += self.noise(len(t), 335, 1810) * (0.14 + 0.32*pulses)
        env = ramp(u/0.43) * ramp((1.-u)/0.1) * (0.36 + 0.64*pulses)
        self.add(at, beam * env * 0.085, (pan, -0.47*pan))
        self.hiss(at + span - 0.06, 0.11, (420, 5890), 0.135, -0.5*pan, 0.001)

    def water(self, at, span, surf=False):
        """Independent banks, current eddies and a wider swell at the harbor."""
        t = times(span)
        for side in (-1, 1):
            env = ramp(t/0.37) * ramp((span-t)/0.39)
            swell = np.sin(TAU * (t * (0.43 if surf else 0.89) + side * 0.099))
            rush = self.noise(len(t), 102 if surf else 318, 1520)
            foam = self.noise(len(t), 1800, 7610)
            bed = (0.034 + 0.013*swell) * rush + (0.017 + 0.011*swell) * foam
            self.add(at, env * bed, side*0.79)
        if surf:
            self.hiss(at + 0.64, 1.96, (65, 427), 0.082, (-0.81, 0.46), 0.57)
            self.hiss(at + 1.08, 1.64, (390, 3970), 0.043, (0.39, -0.74), 0.29)
        else:
            for _ in range(round(span*16)):
                drip = at + self.rng.uniform(0.15, span - 0.13)
                hz = self.rng.uniform(465, 1830)
                self.strike(drip, 0.082, hz, self.rng.uniform(0.008, 0.033),
                            self.rng.uniform(-0.87, 0.87), -hz*0.31, 0.0008)

    def charged(self, at):
        self.drift(at+0.11, 1.03, 97, 0.062, (-0.59, 0.32), 219.)
        for i in range(6):
            self.latch(at+0.2+i*0.137, -0.36+i*0.12, 0.7)
        for frame, pan in ((74,0.16), (139,-0.33)):
            hit=at+frame/FPS
            self.sweep(hit, pan, 1.0)
            self.splinters(hit+0.02, pan, 1.06)
            self.masonry(hit+0.11, -pan, 0.65)
            self.timber_strain(hit+0.08,0.67,146.,0.61)
        self.hiss(at+2.06,0.63,(130,1830),0.244,(-0.5,0.43),0.08)
        self.masonry(at+2.76,0.58,1.08)
        self.splinters(at+2.78,-0.68,0.91)

    def sweep(self, at, pan, power):
        self.hiss(at-0.16,0.24,(93,2310),0.29*power,(-pan,pan),0.146)
        self.strike(at,0.65,44.,0.71*power,bend=106)
        self.clang(at+0.013,147,0.33*power,pan,0.99)
        self.hiss(at,0.21,(1210,5760),0.19*power,pan)

    def deploy(self):
        self.weather(0.31)
        for i, bass in enumerate((41.2, 49., 55., 65.4)):
            self.transition(float(i), (-1)**i, i%2)
            self.latch(i+0.016, 0.55*(-1)**i)
            self.chord(float(i),1.13,bass,(12, 19, 26),0.78)
        self.transition(4., 1)
        self.chord(4.,2.13,41.2,(12,19,24),0.64)
        self.chord(6.1,1.7,32.7,(12,19,28),0.61)
        self.charged(4.)

    def grip(self):
        """A low Ironwall ratchet, a higher Aegis chime, then the breach."""
        self.weather(0.31)
        at = 0.
        for i, bass in enumerate((41.2, 55.)):
            span = CUTS[self.name][i] / FPS
            thumb = at + span / 2
            pan = 0.44 if i else -0.44
            self.chord(at, span, bass, (12, 19, 26), 0.77)
            self.transition(at, pan, high=bool(i))
            self.drift(at + 0.07, span - 0.18, bass * 4, 0.046, (pan, -pan), 1.3)
            # Four staggered contacts resolve on the reverse angle.
            for finger, delay in enumerate((0.71, 0.59, 0.48, 0.39)):
                self.clang(thumb - delay, bass * (4 + finger), 0.09,
                           pan * (1 - 0.4 * finger), 0.52 if i else 0.23)
            self.hiss(thumb - 0.3, 0.41, (390, 2180), 0.042, (pan, -pan), 0.29)
            self.latch(thumb - 0.047, -pan, 1.1)
            self.strike(thumb, 0.57, bass, 0.31, bend=85)
            self.clang(thumb + 0.09, bass * (8 if i else 3), 0.13, -pan, 1.18)
            at += span
        self.transition(at, -0.67)
        self.chord(at, 1.27, 41.2, (12, 19, 24), 0.66)
        self.chord(at + 74 / FPS, 2.2, 32.7, (12, 19, 28), 0.7)
        self.charged(at)

    def tools(self):
        """Match the belt catch, three contacts and re-grip to each courtyard take."""
        self.weather(0.46)
        cut = 0
        for crown, frames in enumerate(CUTS[self.name]):
            root = 55. if crown else 41.2
            side = 0.47 if crown else -0.47
            at = cut / FPS
            impacts = (73, 104, 140)
            finish = impacts[-1]
            self.chord(at, finish/FPS, root, (12, 19, 26), 0.72)
            self.chord(at + finish/FPS, (frames-finish)/FPS, root*0.75, (12, 19, 28), 0.85)
            self.transition(at, side, high=bool(crown))

            # Pawl lift, handle leaving the saddle, then the arm swinging clear.
            grab = at + 35/FPS
            self.hiss(at + 12/FPS, 0.23, (210, 1450), 0.097, (0., side), 0.16)
            self.latch(grab - 0.047, side, 1.65)
            if crown:
                self.drift(grab, 0.33, 216, 0.081, (side, -0.17), 290)
                self.clang(grab + 0.057, 784, 0.12, side, 0.55)
            else:
                for i, delay in enumerate((0.019, 0.055, 0.082, 0.103)):
                    self.clang(grab + delay, 233 + 53*i, 0.126, side, 0.103)
                self.drift(grab, 0.29, 102, 0.081, (side, 0.), 109)
            self.hiss(grab + 0.03, 0.26, (290, 2510), 0.098, (side, -side), 0.093)

            # The return cuts in the opposite direction. The overhead stroke
            # lands in the center with a longer tail of rattling armor.
            for i, frame in enumerate(impacts):
                hit = at + frame/FPS
                pan = (-side, side, 0.)[i]
                gain = (0.78, 0.85, 1.12)[i]
                self.sweep(hit, pan, gain)
                self.hiss(hit - 0.116, 0.152, (820, 4630 if crown else 2720),
                          0.103*gain, (-pan, pan), 0.092)
                self.clang(hit, (541 if crown else 298)*(1 + i*0.063),
                           0.22*gain, pan, 0.69 if crown else 0.36)
                self.hiss(hit + 0.019, 0.32, (110, 870), 0.127*gain, pan)
                for j in range(3 + i):
                    self.clang(hit + 0.07 + j*0.041, self.rng.uniform(381, 1130),
                               0.079*gain/(1 + j*0.34), self.rng.uniform(-0.8, 0.8), 0.16)

            # The servo winds down before the belt locks. The other side
            # answers as the hand returns to the rifle.
            seat = at + 211/FPS
            self.drift(seat - 0.33, 0.36, 351 if crown else 214,
                       0.072, (0., side), -171 if crown else -120)
            self.hiss(seat - 0.22, 0.27, (330, 2950), 0.08, side, 0.19)
            self.latch(seat - 0.047, side, 1.78)
            self.strike(seat, 0.38, 71, 0.29, side, 87)
            self.clang(seat + 0.076, 659 if crown else 201, 0.13, side, 0.49)
            self.latch(at + 231/FPS - 0.047, -side, 1.18)
            self.strike(at + 211/FPS, 0.65, root, 0.33, bend=79)
            self.drift(at + 201/FPS, 0.82, root*5, 0.049, (-side, side), -1.7)
            cut += frames

    def boost(self):
        """Keep the footfalls synchronized. Bring the engine into the foreground."""
        self.maneuvers()
        for i, at in enumerate((0., CUTS[self.name][0] / FPS)):
            self.drift(at, 3.6, 74 + i*42, 0.054, (0.32, -0.32), 39)
            self.hiss(at, 4.32, (126, 780), 0.054, (-0.28, 0.2), 0.37, 2)
            for frame in ((166, 179) if i == 0 else (31, 75, 112)):
                t = at + frame / FPS
                self.hiss(t, 0.64, (232, 2440), 0.13, (-0.48, 0.42), 0.04)
                self.strike(t, 0.45, 43 + i*12, 0.18, 0., 60)

    def maneuvers(self):
        """Match the Sapper's launch off the balcony and the Spectre's turning hop."""
        self.weather(0.68)
        cut = CUTS[self.name][0] / FPS
        # A low fifth on the ramp gives way to a faster, answering figure
        # above the terrace. Both four-beat phrases end on a landing.
        for start, bass, notes in ((0., 36.71, (7, 12, 22)), (2.2, 43.65, (7, 16, 21)),
                                   (cut, 55., (7, 14, 19)), (cut+2.2, 36.71, (12, 19, 26))):
            self.chord(start, 2.2, bass, notes, 0.81)
            for i, key in enumerate((12, 19, 24, 19)):
                at = start + i * 0.55
                self.strike(at, 0.57, bass * 2**(key/12), 0.123, 0.23*(-1)**i, 6)
                if start >= cut:
                    self.strike(at + 0.275, 0.41, bass * 6, 0.067, -0.37*(-1)**i, 3)

        for start, light, feet, launch, boosts, land in (
            (0., False, (19, 49, 80, 111, 140, 155), 166, (179,), 226),
            (cut, True, (17, 56, 71, 151, 172, 187, 202), 75, (31, 112), 133),
        ):
            self.transition(start, 0.37 if light else -0.32, light)
            for i, frame in enumerate(feet):
                at = start + frame/FPS
                pan = 0.22*(-1)**i
                self.hiss(at - 0.133, 0.154, (240, 1800), 0.06, pan, 0.111)
                self.strike(at, 0.35, 78 if light else 52, 0.29 if light else 0.4, pan, 79)
                self.clang(at + 0.014, 315 if light else 146, 0.11, pan, 0.36)
                if not light:
                    self.strike(at + 0.037, 0.19, 104, 0.13, -pan, 23)
                    self.hiss(at, 0.17, (163, 643), 0.117, pan)
            up = start + launch/FPS
            down = start + land/FPS
            self.latch(up - 0.228, -0.3, 1.31)
            self.strike(up, 0.34, 71, 0.31, 0.25, 132)
            self.hiss(up, down-up, (65, 1360), 0.131, (-0.36, 0.53), 0.026, 2)
            self.drift(up - 0.063, down-up, 223 if light else 93, 0.061,
                       (0.45, -0.35), -134 if light else -38)
            for boost in boosts:
                at = start + boost/FPS
                self.drift(at - 0.21, 0.37, 91 if light else 69, 0.064, (-0.44, 0.08), 222)
                self.strike(at, 0.48, 58, 0.44, bend=131)
                for side in (-1, 1):
                    self.hiss(at + side*0.006, 0.52, (82, 990), 0.158, (0., 0.76*side))
                    self.hiss(at + 0.016, 0.39, (970, 5730), 0.064, 0.61*side)
            self.strike(down, 0.86, 52 if light else 39, 0.76, bend=148)
            self.hiss(down, 0.49, (89, 498), 0.21, 0., 0.001)
            self.clang(down + 0.029, 226 if light else 127, 0.211, 0.14, 0.71)
            self.latch(down + 0.11, -0.13, 1.16)
        for i, frame in enumerate((218, 231)):
            self.rail_shot(cut + frame/FPS, -0.26, i)

    def traverse(self):
        """Close-miked boots and sleeve foley follow the slowed Pilot contacts."""
        self.weather(0.43)
        offsets = np.cumsum((0,) + CUTS[self.name]) / FPS
        slide, walls, ledge, chimney, _ = offsets
        for i, root in enumerate((49., 43.654, 55., 36.71)):
            start = offsets[i]
            span = offsets[i+1] - start
            self.chord(start, span, root, (12, 19, 26), 0.68)
            for j, degree in enumerate((0, 7, 12, 14, 19, 14, 12, 7)):
                self.strike(start + span*j/8, 0.33, 2*root*2**(degree/12),
                            0.126, 0.24*(-1)**j, 4)

        # Heel, leather and grit. Track the kick from one wall to the other.
        for start, steps in ((slide, (3, 17, 93, 108)), (walls, (0, 12, 35, 51, 113, 132)),
                             (ledge, (0, 25, 69, 96, 118))):
            for i, frame in enumerate(steps):
                t = start + frame/FPS
                side = (0.49 if frame > 51 else -0.49) if start == walls else 0.18*(-1)**i
                self.strike(t, 0.21, 93 - 7*(i % 2), 0.32, side, 71)
                self.hiss(t, 0.119, (290, 1630), 0.096, side, 0.001)
                self.hiss(t + 0.021, 0.112, (1900, 8500), 0.052, side)
        self.hiss(slide + 20/FPS, 1.15, (104, 1120), 0.14, (-0.26, 0.39), 0.119, 1.6)
        for _ in range(46):
            self.hiss(self.rng.uniform(0.39, 1.43), 0.038, (1400, 6530), 0.043,
                      self.rng.uniform(-0.56, 0.56), 0.001)
        self.latch(slide + 86/FPS, 0.22, 0.77)
        self.sweep(walls + 51/FPS, -0.54, 0.56)
        self.hiss(walls + 53/FPS, 0.97, (179, 1450), 0.078, (-0.6, 0.6), 0.43)
        self.hiss(ledge + 19/FPS, 0.42, (195, 2680), 0.093, (0.23, -0.33), 0.159)
        self.strike(ledge + 38/FPS, 0.24, 156, 0.16, -0.36, 46)
        self.hiss(ledge + 41/FPS, 0.53, (271, 1870), 0.087, -0.24, 0.19)
        self.latch(ledge + 75/FPS, -0.21, 0.8)

        # Cuff release, hook ringing against the flue, accelerating ratchet.
        fire = chimney + 13/FPS
        self.latch(fire - 0.052, -0.33, 1.51)
        self.hiss(fire, 0.26, (810, 5830), 0.176, (-0.43, 0.1), 0.002)
        self.clang(fire + 0.14, 661, 0.173, 0.08)
        self.drift(fire + 0.04, 1.28, 156, 0.051, (-0.36, 0.28), 271)
        self.hiss(fire, 1.52, (145, 1060), 0.11, (-0.44, 0.46), 0.79)
        for i in range(37):
            t = fire + 0.14 + (i/36)**0.77
            self.hiss(t, 0.017, (1700, 4900), 0.05, -0.21, 0.001)
        self.latch(chimney + 89/FPS, -0.34, 1.46)
        self.clang(chimney + 92/FPS, 293.66, 0.18, 0.11, 1.05)

    def melee(self):
        self.weather(0.46)
        for i, bass in enumerate((41.2, 49., 36.71, 32.7)):
            self.chord(i*2.17,2.36,bass,(12, 19, 26),0.72)
        self.charged(0.)
        cut=0
        for n,frames in enumerate(((),(26,57,93),(39,80),(57,))):
            if n:
                self.transition(cut/FPS, (-1)**n)
            for i,frame in enumerate(frames):
                self.sweep((cut+frame)/FPS,0.54*(-1)**i,0.81+i*0.13)
            cut+=CUTS[self.name][n]
        self.hiss(7.3,0.6,(270,2530),0.172,(-0.5,0.62),0.19)
        self.masonry(8.09,0.3,1.22)

    def shatter(self):
        """Separate the sharp crack, low body blow and rain of trailing chips."""
        cut = CUTS[self.name][0] / FPS
        self.weather(0.51)
        self.chord(0., 2.23, 41.2, (12, 19, 24), 0.69)
        self.chord(2.04, 1.99, 55., (12, 19, 26), 0.78)
        self.chord(cut, 2.42, 43.65, (12, 19, 28), 0.71)
        self.chord(cut+2.37, 2.12, 32.7, (12, 19, 26), 0.87)
        self.drift(0.12, 1.15, 169., 0.044, (-0.45,0.64), 58.)
        self.clang(0.11, 154, 0.29, -0.26, 0.84)
        hit=self.ram(0., (40,62,83,105,129), 48,51,0.25)
        self.splinters(hit,0.44,0.89)
        self.timber_strain(hit+0.11,0.64,172.,0.5)
        self.strike(94/FPS,0.57,47.,0.62,bend=84)
        self.splinters(94/FPS,-0.31,1.19)
        self.masonry(1.89,0.32,0.67)
        self.splinters(2.38,0.53,0.77)
        self.clang(3.34,83.,0.26,0.36,1.1)
        hit=self.ram(cut,(17,39,61,94,118,140,163),76,82,-0.25)
        self.masonry(hit,-0.31,1.17)
        self.splinters(hit+0.091,0.59,0.44)
        self.hiss(hit+0.05, 1.41, (74,725), 0.158, (0.13,-0.79), 0.15)
        self.masonry(hit+1.02,0.41,0.89)
        for _ in range(44):
            t=self.rng.uniform(0.4,2.7)
            self.strike(hit+t,0.085,self.rng.uniform(470,1780),0.094/(0.94+t),
                        self.rng.uniform(-0.91,0.91),-96.,0.0006)
        self.clang(7.94,228.,0.18,-0.29,0.39)

    def ironwall(self):
        # The two runs share a rising fifth. Keep the upper strings thin
        # through each impact so the cracks and trailing debris stay distinct.
        crossing = CUTS[self.name][0] / FPS
        self.weather(0.57)
        for at, root, span in ((0., 43.654, crossing), (crossing, 49., self.duration-crossing)):
            self.chord(at, span*0.52, root, (12, 19, 26), 0.75)
            self.chord(at + span*0.51, span*0.49, root*0.75, (12, 19, 28), 0.84)
            self.drift(at + 1.17, 2.83, root * 6, 0.039, (-0.49, 0.51), -1.2)
        self.clang(0.018, 109, 0.2, -0.2, 1.3)
        hit = self.ram(0., (40, 62, 83, 105, 129), 48, 51, 0.32)
        self.splinters(hit, 0.16, 1.08)
        self.masonry(hit + 0.16, -0.43, 0.61)
        self.strike(94/FPS,0.67,53,0.45,bend=91)
        self.splinters(94/FPS,0.13,0.81)
        roof = 152 / FPS
        self.timber_strain(hit + 0.27, roof-hit-0.43, 168., 0.62)
        self.splinters(roof - 0.19, -0.44, 0.72)
        self.masonry(roof, 0.27, 1.13)
        self.clang(roof + 0.34, 324, 0.092, 0.58, 1.42)
        self.hiss(crossing - 0.59, 0.71, (145, 1840), 0.064, (-0.8, 0.65), 0.47)
        hit = self.ram(crossing, (19, 41, 61, 81, 103, 125, 147, 170), 65, 69, -0.36, True)
        self.splinters(hit, -0.21, 1.16)
        self.splinters(hit + 0.31, 0.52, 0.53)
        self.water(hit + 0.17, self.duration-hit-0.17)
        # Beams strike the creek, followed by a wider curtain of spray.
        splash = crossing + 136 / FPS
        self.timber_strain(hit + 0.08, splash-hit-0.1, 113., -0.63)
        self.strike(splash, 0.81, 47, 0.52, bend=96)
        self.hiss(splash, 1.2, (51, 321), 0.221, 0, 0.022)
        for side in (-1, 1):
            self.hiss(splash + side*0.021, 1.26, (258, 2390), 0.129,
                      (side*0.1, side*0.87), 0.09)
            self.hiss(splash + 0.13, 1.51, (1900, 8510), 0.067, side*0.62, 0.28)
        self.clang(splash + 0.78, 196, 0.083, -0.47, 1.39)

    def aftershock(self):
        mill, brook, ocean = (frames / FPS for frames in CUTS[self.name])
        self.weather(0.58)
        self.chord(0., mill, 49., (12, 19, 26), 0.78)
        self.drift(0., 1.48, 146.83, 0.042, (-0.56, 0.16), 4.)
        hit = self.ram(0., (17, 39, 61, 94, 118, 140, 163), 76, 82, -0.29)
        self.masonry(hit, -0.34, 1.01)
        self.splinters(hit + 0.09, 0.51, 0.58)
        self.drift(hit + 0.16, 1.24, 133, 0.066, (0.62, -0.26), -72)
        self.masonry(hit + 1.21, 0.51, 1.17)
        # Let the last stone impacts spill over the cut to the low river view.
        self.water(mill - 0.32, brook + 0.61)
        self.chord(mill - 0.09, brook, 58.27, (12, 19, 24, 28), 0.79)
        self.drift(mill + 0.11, brook + 0.4, 293.66, 0.049, -0.27, -0.65)
        harbor = mill + brook
        self.water(harbor - 0.28, ocean + 0.28, True)
        self.chord(harbor, ocean, 43.654, (12, 19, 28, 31), 0.93)
        self.drift(harbor, ocean, 261.63, 0.055, 0.33, -0.82)
        self.drift(harbor + 0.73, ocean - 0.53, 174.61, 0.037, -0.28, 0.73)
        self.clang(harbor + 0.31, 349.23, 0.088, -0.58, 2.53)
        self.clang(harbor + 0.83, 348.31, 0.041, 0.35, 1.97)

    def render(self):
        if self.name in ("militia", "crown"):
            self.showroom()
        else:
            getattr(self, self.name)()
        # Predelayed diffuse reflections. Filter the return to keep bass focused.
        dry = self.audio
        mix = dry.copy()
        mono = dry.mean(axis=1)
        t = times(1.1)
        for channel, delay in enumerate((0.028, 0.036)):
            ir = self.noise(len(t), 245, 4870) * np.exp(-t*6.3) * ramp((t-delay) / 0.02)
            ir *= 0.14 / np.linalg.norm(ir)
            ir[round(delay * RATE)] += 0.13
            ir[round((delay + 0.041) * RATE)] += 0.073
            mix[:, channel] += signal.fftconvolve(mono, ir)[:len(dry)]
        sos = signal.butter(2, 29, fs=RATE, btype="highpass", output="sos")
        mix = signal.sosfilt(sos, mix, axis=0)
        t = times(self.duration)
        mix *= (ramp(t / 0.012) * ramp((t[-1] - t) / 0.19))[:, None]
        return mix


def loudness(x):
    """Integrated LUFS with 48 kHz K-weighting and 400 ms overlapping gates."""
    weighted = signal.sosfilt([
        [1.53512486, -2.69169619, 1.19839281, 1, -1.69065929, 0.73248077],
        [1, -2, 1, 1, -1.99004745, 0.99007225],
    ], x, axis=0)
    power = np.sum(weighted**2, axis=1)
    hop = RATE // 10
    blocks = np.lib.stride_tricks.sliding_window_view(power, 4 * hop)[::hop].mean(axis=1)
    audible = blocks[blocks > 10**((-70 + 0.691) / 10)]
    gated = audible[audible > 0.1 * audible.mean()]
    return -0.691 + 10 * np.log10(gated.mean())


def peak(x):
    return np.abs(signal.resample_poly(x, 4, 1, axis=0)).max()


def master(mix):
    # Linked stereo gain and a short lookahead limiter protect transients.
    mix *= 10**((-16.2 - loudness(mix)) / 20)
    env = ndimage.maximum_filter1d(np.abs(mix).max(axis=1), size=577)
    gain = np.minimum(1, 0.867 / np.maximum(env, 1e-8))
    gain = ndimage.uniform_filter1d(gain, 288)
    mix *= gain[:, None]
    mix *= min(1, 0.86 / peak(mix))
    return np.rint(mix * 32767).astype(np.int16)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("name", choices=CUTS)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    score = Score(args.name)
    pcm = master(score.render())
    wavfile.write(args.output, RATE, pcm)
    print(f"{args.name}  {len(pcm)} samples/channel  {len(pcm)/RATE:.3f}s  "
          f"{loudness(pcm / 32768):.1f} LUFS  {20*np.log10(peak(pcm / 32768)):.1f} dBTP")


if __name__ == "__main__":
    main()
