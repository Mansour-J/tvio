"""Puts the scenes `cargo xtask film` played on a television, with a caption under each.

Arguments: the folder of scenes, the folder to write into, the folder of fonts, pictures a
second, and lines of "name|pictures|title|detail". Writes video/tvio.mp4, and the still
shown before it plays, img/film.webp. The film has no sound.
"""
import subprocess
import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

raw, out, fonts, fps, listing = Path(sys.argv[1]), Path(sys.argv[2]), Path(sys.argv[3]), int(sys.argv[4]), sys.argv[5]
SIZE, TV, AT = (1920, 1080), (1600, 900), (160, 26)
BG, TEXT, MUTED, LAMP = "#0F0E0E", "#F5F0EA", "#ABA39B", "#FFB454"
FADE = 0.4
CREDITS = [
    "Big Buck Bunny, Sintel, Tears of Steel, Cosmos Laundromat and Spring: © Blender Foundation, www.blender.org",
    "Artwork by David Revoy, Michael Williamson and Andy Goralczyk. Used under CC BY 3.0 and 4.0, creativecommons.org/licenses/by; cropped.",
    "App artwork belongs to each app's makers; Jellyfin's is under CC BY-SA 4.0. Every source and licence: tvio.mansour.co.nz/#film",
    "Tvio isn't connected with, or endorsed by, any app or film shown. Names and logos are their owners' trademarks.",
]


def font(px, bold=False):
    return ImageFont.truetype(fonts / ("semibold.ttf" if bold else "regular.ttf"), px)


def middle(draw, y, text, px, colour, bold=False):
    f = font(px, bold)
    width = draw.textlength(text, font=f)
    assert width <= SIZE[0] - 120, f"too long for the film: {text}"
    draw.text(((SIZE[0] - width) / 2, y), text, font=f, fill=colour)


def mark(picture, x, y, size):
    """Tvio's icon, as in site/favicon.svg, drawn large and made smaller for smooth edges."""
    k = 8 * size / 64
    big = Image.new("RGBA", (8 * size, 8 * size))
    d = ImageDraw.Draw(big)
    d.rounded_rectangle((0, 0, 64 * k, 64 * k), 14 * k, fill="#211E1C")
    for left, top, right, bottom in [(36, 33, 55, 43), (36, 49, 73, 59), (36, 65, 55, 75)]:
        box = [(32 + 0.9 * (v - c)) * k for v, c in [(left, 54.5), (top, 54), (right, 54.5), (bottom, 54)]]
        d.rounded_rectangle(box, 4.5 * k, fill=LAMP)
    small = big.resize((size, size), Image.LANCZOS)
    picture.paste(small, (x, y), small)


def card(title, *lines):
    picture = Image.new("RGB", SIZE, BG)
    d = ImageDraw.Draw(picture)
    mark(picture, 880, 270, 160)
    middle(d, 480, title, 92, TEXT, bold=True)
    for i, (text, colour) in enumerate(lines):
        middle(d, 620 + 66 * i, text, 44, colour)
    return picture


def television(title, detail):
    picture = Image.new("RGB", SIZE, BG)
    d = ImageDraw.Draw(picture)
    x, y = AT
    d.rounded_rectangle((x - 10, y - 10, x + TV[0] + 9, y + TV[1] + 9), 14, fill="#1D1A19", outline="#2C2826", width=2)
    middle(d, 946, title, 48, TEXT, bold=True)
    middle(d, 1010, detail, 32, MUTED)
    return picture


def credited(picture):
    """The credit the open films' licence asks for; every picture's is in film/CREDITS.md."""
    d = ImageDraw.Draw(picture)
    for i, line in enumerate(CREDITS):
        middle(d, 850 + 36 * i, line, 24, MUTED)
    return picture


work = raw / "parts"
work.mkdir(parents=True, exist_ok=True)
parts = []  # (inputs, filter, seconds)
stills = [
    ("first", 2.6, card("Tvio", ("Your TV's home screen, without the ads", MUTED))),
    ("last", 5.0, credited(card("Try it on your TV", ("Free for Android TV and Google TV", MUTED), ("tvio.mansour.co.nz", LAMP)))),
]


def still(name, seconds, picture):
    picture.save(work / f"{name}.png")
    parts.append((["-loop", "1", "-r", str(fps), "-t", str(seconds), "-i", work / f"{name}.png"], None, seconds))


still(*stills[0])
start = 0.0
poster = None
for line in listing.splitlines():
    name, pictures, title, detail = line.split("|")
    seconds = int(pictures) / fps
    television(title, detail).save(work / f"{name}.png")
    start = sum(p[2] - FADE for p in parts)
    if name == "halo":
        poster = start + 1.0
    frame = ["-loop", "1", "-r", str(fps), "-t", str(seconds), "-i", work / f"{name}.png"]
    parts.append((frame + ["-i", raw / f"{name}.mkv"], f"scale={TV[0]}:{TV[1]}", seconds))
still(*stills[1])

inputs, graph, n = [], [], 0
for i, (args, scale, _) in enumerate(parts):
    inputs += args
    if scale:
        graph.append(f"[{n + 1}]{scale}[s{i}];[{n}][s{i}]overlay={AT[0]}:{AT[1]}:format=gbrp,fps={fps},format=gbrp,settb=AVTB[p{i}]")
        n += 2
    else:
        graph.append(f"[{n}]fps={fps},format=gbrp,settb=AVTB[p{i}]")
        n += 1
last, at = "p0", 0.0
for i in range(1, len(parts)):
    at += parts[i - 1][2] - FADE
    graph.append(f"[{last}][p{i}]xfade=duration={FADE}:offset={at:.4f}[x{i}]")
    last = f"x{i}"
graph.append(f"[{last}]scale=out_color_matrix=bt709:out_range=tv,format=yuv420p[film]")

film = out / "video/tvio.mp4"
film.parent.mkdir(parents=True, exist_ok=True)
(out / "img").mkdir(parents=True, exist_ok=True)
subprocess.run(
    ["ffmpeg", "-v", "error", "-y", *inputs, "-filter_complex", ";".join(graph), "-map", "[film]", "-an",
     "-c:v", "libx264", "-preset", "slow", "-crf", "21", "-colorspace", "bt709", "-color_primaries", "bt709",
     "-color_trc", "bt709", "-movflags", "+faststart", film],
    check=True,
)
shot = work / "poster.png"
subprocess.run(["ffmpeg", "-v", "error", "-y", "-ss", f"{poster:.3f}", "-i", film, "-frames:v", "1", shot], check=True)
Image.open(shot).convert("RGB").resize((1280, 720), Image.LANCZOS).save(out / "img/film.webp", "WEBP", quality=82, method=6)
print(f"wrote {film}, {at + parts[-1][2]:.1f} seconds, {film.stat().st_size / 1e6:.1f} MB")
