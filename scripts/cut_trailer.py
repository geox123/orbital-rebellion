"""Cut a 13-second trailer from the four 720p60 reels and score it at 48 kHz."""

import argparse
import shutil
import subprocess
import tempfile
from math import cos, pi, sin
from pathlib import Path

import clip_sound as cs

# Source reel, first frame, duration in frames, top edge of the 540px crop.
# Keep the Ironwall lower third out of the widescreen picture.
CUTS = (
    ("afterlight", 39, 92, 112),
    ("stormfront", 0, 97, 104),
    ("stormfront", 222, 82, 73),
    ("afterlight", 271, 65, 84),
    ("afterlight", 364, 124, 42),
    ("ironwall", 2, 180, 52),
    ("rainfall", 386, 140, 101),
)


class Trailer(cs.Score):
    def trailer(self):
        # Each chord follows a picture cut. Cue the three rail reports
        # and the hammer from the original simulation frame numbers.
        self.weather(0.98)
        for a, b, key, ch in [
            (0, 92, 49.0, (12, 19, 26, 31)),
            (92, 189, 43.65, (12, 19, 28, 31)),
            (189, 271, 36.71, (12, 19, 27)),
            (271, 336, 41.20, (12, 19, 26, 28)),
            (336, 460, 49.0, (12, 19, 26, 31)),
            (460, 640, 36.71, (12, 19, 24)),
            (640, 780, 49.0, (12, 19, 26, 31)),
        ]:
            t = a / 60
            self.chord(t, (b - a) / 60, key, ch, 0.87)
            self.strike(t, 1.5, key, 0.26, bend=35)
        self.clang(0.04, 293.66, 0.19, -0.38, 1.6)
        self.clang(0.69, 220.0, 0.14, 0.44, 1.65)
        for i, f in enumerate((125, 228, 307)):
            side = (0.24, 0.48, -0.34)[i]
            self.rail_shot(f / 60, side, i)
            self.clang((f + 4) / 60, 196.0, 0.34, -side, 1.03)
        self.latch(343 / 60, -0.32)
        self.hiss(351 / 60, 1.77, (71, 678), 0.19, (-0.39, 0.44), 0.06)
        self.strike(351 / 60, 0.82, 58.0, 0.50, -0.3, 135.0)
        self.drift(356 / 60, 1.72, 89.0, 0.061, (-0.32, 0.44), 160.0)
        self.hiss(376 / 60, 1.4, (1800, 6500), 0.05, 0.22, 0.08)
        offset = (460 - 2) / 60
        hit = self.ram(offset, (40, 62, 83, 105, 129), 48, 51, 0.32)
        self.splinters(hit, 0.16, 1.09)
        self.masonry(hit + 0.19, -0.41, 0.67)
        self.strike(552 / 60, 0.8, 51.0, 0.48, bend=82.0)
        self.splinters(552 / 60, 0.17, 0.85)
        self.masonry(610 / 60, -0.1, 0.97)
        self.hiss(604 / 60, 2.26, (64, 550), 0.15, (-0.22, 0.39), 0.62)
        for i, hz in enumerate([196.0, 293.66, 392.0]):
            self.clang((642 + i * 18) / 60, hz, 0.21 - 0.035 * i, 0.28 * i - 0.35, 2.1)
        self.strike(641 / 60, 2.5, 49.0, 0.38, bend=105.0)


def title_card():
    """Draw the menu's brass star and inclined orbit in subtitle coordinates."""
    header = """[Script Info]
ScriptType: v4.00+
PlayResX: 1280
PlayResY: 720
ScaledBorderAndShadow: yes
[V4+ Styles]
Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding
Style: Main,DejaVu Sans Condensed,96,&H00DEF2F5,&H00FFFFFF,&H00101010,&H80101111,-1,0,0,0,100,100,4,0,1,0,1,5,0,0,0,1
[Events]
Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text
"""

    def overlay(content):
        nonlocal header
        header += "Dialogue: 0,0:00:10.67,0:00:13.00,Main,,0,0,0,," + content + "\n"

    gold = r"\1c&H83BAE6&"
    overlay(r"{\pos(646,342)\fs46\fsp13\fad(225,335)\t(0,2250,\fsp16)" + gold + r"}ORBITAL")
    overlay(r"{\pos(642,409)\fs94\fsp4\fad(290,335)\t(0,2250,\fsp6)}REBELLION")

    def polygon(pts):
        return (
            "m "
            + " ".join(str(round(v)) for v in pts[0])
            + " l "
            + " ".join(str(round(v)) for xy in pts[1:] for v in xy)
        )

    star = polygon(
        [
            (640 + sin(i * pi / 5) * r, 268 - cos(i * pi / 5) * r)
            for i in range(10)
            for r in [12 if i % 2 else 29]
        ]
    )
    ring = [
        (640 + 55 * cos(t * 0.06283), 268 + 10 * sin(t * 0.06283) - 14 * cos(t * 0.06283))
        for t in range(100)
    ]
    orbit = (
        polygon(ring)
        + " "
        + polygon([(640 + 0.99 * (x - 640), 268 + 0.85 * (y - 268)) for x, y in ring[::-1]])
    )
    line = "m 412 267 l 561 267 561 269 412 269 m 719 267 l 868 267 868 269 719 269"
    overlay(r"{\an7\pos(0,0)\p1\shad0\fad(175,335)" + gold + "}" + star + " " + line)
    overlay(r"{\an7\pos(0,0)\p1\shad0\fad(175,335)" + gold + "}" + orbit)
    return header


def render(folder, out):
    inputs = [out / f"Orbital-Rebellion-{name}.mp4" for name, *_ in CUTS]
    for clip in inputs:
        if not clip.is_file():
            raise FileNotFoundError(f"Record the missing source reel first: {clip}")

    cs.CUTS["trailer"] = tuple(c[2] for c in CUTS)
    audio = cs.master(Trailer("trailer").render())
    cs.wavfile.write(folder / "cue.wav", cs.RATE, audio)
    (folder / "mark.ass").write_text(title_card(), encoding="utf-8")
    fonts = folder / "fonts"
    fonts.mkdir()
    shutil.copyfile(
        Path(__file__).resolve().parents[1] / "assets/fonts/DejaVuSansCondensed-Bold.ttf",
        fonts / "DejaVuSansCondensed-Bold.ttf",
    )

    args = ["ffmpeg", "-nostdin", "-loglevel", "error"]
    filters = []
    for n, (_, first, length, y) in enumerate(CUTS):
        args.extend(["-threads", "1", "-ss", str(first / cs.FPS), "-i", str(inputs[n])])
        tone = ""
        if n == len(CUTS) - 1:
            tone = ",eq=brightness=-0.11:saturation=0.6,drawbox=color=0x081019@0.48:t=fill"
        filters.append(
            f"[{n}:v]trim=end_frame={length},setpts=PTS-STARTPTS,crop=1280:540:0:{y},"
            f"pad=1280:720:0:90:black{tone}[v{n}]"
        )
    sequence = "".join(f"[v{n}]" for n in range(len(CUTS)))
    filters.append(
        f"{sequence}concat=n={len(CUTS)}:v=1:a=0,ass=mark.ass:fontsdir=fonts,"
        "fade=in:s=0:n=10,fade=out:s=758:n=22[final]"
    )
    args.extend(
        [
            "-i",
            "cue.wav",
            "-filter_complex_threads",
            "2",
            "-filter_complex",
            ";".join(filters),
            "-map",
            "[final]",
            "-map",
            f"{len(CUTS)}:a",
            "-r",
            str(cs.FPS),
            "-pix_fmt",
            "yuv420p",
            "-c:v",
            "libx264",
            "-threads",
            "4",
            "-preset",
            "fast",
            "-crf",
            "15",
            "-maxrate",
            "5100k",
            "-bufsize",
            "4000k",
            "-c:a",
            "aac",
            "-b:a",
            "160k",
            "-movflags",
            "+faststart",
            "trailer.mp4",
        ]
    )
    subprocess.run(args, cwd=folder, check=True)
    movie = folder / "trailer.mp4"
    if movie.stat().st_size > 9_500_000:
        raise ValueError("Trailer exceeds the clip size budget")
    dest = out / "Orbital-Rebellion-trailer.mp4"
    movie.replace(dest)
    print(f"Saved {dest} ({len(audio) / cs.RATE:.1f} s)")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("clips", type=Path, help="Folder containing the four original MP4s")
    output = parser.parse_args().clips.resolve(strict=True)
    with tempfile.TemporaryDirectory(dir=output) as staging:
        render(Path(staging), output)
