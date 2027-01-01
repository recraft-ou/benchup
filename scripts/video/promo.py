"""Render the 30-second BenchUp commercial from the project's models and UI."""

import ctypes
import gzip
import json
import subprocess
from functools import lru_cache
from html import escape
from math import cos, radians, sin
from pathlib import Path
from tempfile import TemporaryDirectory

import numpy as np
import qrcode
from PIL import Image, ImageDraw, ImageFilter, ImageFont

from capture import cursor, interpolate
from record_promo import FOOTAGE
from storyboard_pdf import print_board
from video_paths import DIST, ENV, OUTPUT, ROOT, destination

ASSETS = ROOT.parents[1] / "assets"
TARGET = OUTPUT / "promo"
FF = ENV / "bin/ffmpeg"
W, H, FPS, AA = 1280, 720, 30, 1.5
CREAM = "#faf7ef"
INK = "#142d27"
RED = "#d94836"
BOARD = json.loads((ROOT / "promo.en.json").read_text(encoding="utf-8"))
SCENES = BOARD["scenes"]
URL = BOARD["url"]


def ease(t):
    t = max(0, min(1, t))
    return t * t * (3 - 2 * t)


def out(t):
    return 1 - (1 - max(0, min(1, t))) ** 3


@lru_cache(None)
def font(size, weight=600):
    f = ImageFont.truetype(ASSETS / "fonts/Inter-UI.ttf", size)
    f.set_variation_by_axes([weight])
    return f


@lru_cache(None)
def background(dark=False, grid=False):
    y, x = np.mgrid[0:H, 0:W]
    light = np.exp(-((x - 830) ** 2 + (y - 260) ** 2) / 420000)[:, :, None]
    values = ([16, 34, 31] + light * [28, 39, 32]) if dark else ([234, 228, 215] + light * [21, 26, 33])
    im = Image.fromarray(values.astype(np.uint8))
    if grid:
        d = ImageDraw.Draw(im, "RGBA")
        for x in range(-1600, 2600, 58):
            for tilt in [-1, 1]:
                d.line(
                    (x, 0, x + tilt * 1440, 720), fill=(255, 255, 255, 19) if dark else (65, 47, 28, 25)
                )
    return im


@lru_cache(None)
def load_model(name):
    with gzip.open(ASSETS / "start" / (name + ".bup")) as file:
        m = json.load(file)["model"]
    boards = []
    for part in m["objects"].values():
        faces = [m["faces"][str(i)] for i in part["entities"] if str(i) in m["faces"]]
        pts = np.array([m["vertices"][str(v)]["position"] for f in faces for v in f["vertices"]])
        lo, hi = pts.min(0), pts.max(0)
        if not np.all((pts == lo) | (pts == hi)):
            raise ValueError("Expected a rectangular board")
        color = m["face_colors"].get(str(faces[0]["id"]), [207, 167, 113])
        boards.append((part["name"], lo, hi, color, int(np.argmax(part["grain_axis"]))))
    return boards, np.max([b[2] for b in boards], axis=0)


@lru_cache(None)
def rasterizer():
    with TemporaryDirectory(dir=TARGET) as tmp:
        path = Path(tmp) / "wood.so"
        subprocess.run(
            ["g++", "-std=c++17", "-O3", "-shared", "-fPIC", ROOT / "wood.cpp", "-o", path], check=True
        )
        render = ctypes.CDLL(str(path)).boards
        render.argtypes = [ctypes.c_void_p, ctypes.c_int, ctypes.c_int, ctypes.c_void_p, ctypes.c_int]
        render.restype = None
        return render


def furniture(
    name, center, zoom, yaw, elevation=23, explode=0, extra=0, lid=0, stain=None, dark=False, grid=False
):
    """Project planar parts from a .bup template. Separations are for display only."""
    parts, bounds = load_model(name)
    a, b = radians(yaw), radians(elevation)
    view = np.array(
        [
            [cos(a), sin(a), 0],
            [sin(a) * sin(b), -cos(a) * sin(b), -cos(b)],
            [sin(a) * cos(b), -cos(a) * cos(b), sin(b)],
        ]
    )
    origin = bounds / 2 + np.array([extra / 2, 0, 0])

    def project(pt):
        return (pt - origin) @ view.T * zoom + [*center, 0]

    faces = []
    shadow = Image.new("L", (W // 2, H // 2))
    d = ImageDraw.Draw(shadow)
    for index, (part, start, end, color, grain) in enumerate(parts):
        lo, hi = start.copy(), end.copy()
        if extra:
            if lo[0] > 0.25:
                lo[0] += extra
            if hi[0] > 0.25:
                hi[0] += extra
        mid = (lo + hi) / 2
        dims = hi - lo
        if explode:
            push = (mid - origin) * np.array([0.84, 1.04, 0.97])
            if "slat" in part.lower():
                push[2] += 0.17
            if "Armrest" == part:
                push[2] += 0.12
            mid += push * explode
        basis = np.eye(3)
        if part == "Lid" and lid:
            c, s = cos(lid), sin(lid)
            basis = np.array([[1, 0, 0], [0, c, s], [0, -s, c]])
            pivot = np.array([0.15, 0.2, 0.1215])
            mid = pivot + basis @ (mid - pivot)
        axes = view @ basis
        if part == "Lid" or not stain:
            base = np.array(color, dtype=float)
        else:
            base = np.array(stain, dtype=float)
        base *= 1 + 0.034 * sin(index * 7)
        # Align texture to each piece's grain and shade in world space.
        for i in range(3):
            sign = 1 if axes[2, i] > 0 else -1
            normal = basis[:, i] * sign
            light = 0.83 + 0.32 * np.dot(normal, [-0.50, -0.71, 0.82])
            u, v = [j for j in range(3) if j != i]
            if v == grain:
                u, v = v, u
            p = project(mid + normal * dims[i] / 2)
            du, dv = axes[:, u] * dims[u] * zoom, axes[:, v] * dims[v] * zoom
            faces.append(
                [*((p - (du + dv) / 2) * AA), *(du * AA), *(dv * AA), *(base * light), index + 1]
            )
        if lo[2] < 0.02:
            poly = [
                tuple(project([mid[0] + sx * dims[0] / 2, mid[1] + sy * dims[1] / 2, 0])[:2] / 2)
                for sx, sy in [(-1, -1), (-1, 1), (1, 1), (1, -1)]
            ]
            d.polygon(poly, fill=180)
    im = background(dark, grid).copy()
    footprint = project([*origin[:2], 0])
    fx, fy = footprint[:2] / 2
    w, h = zoom * bounds[:2] * [0.285, 0.123]
    broad = Image.new("L", shadow.size)
    ImageDraw.Draw(broad).ellipse((fx - w, fy - h, fx + w, fy + h), fill=68)
    for mask, r in [(broad, 26), (shadow, 7)]:
        im.paste(
            (9, 10, 8) if dark else (67, 41, 26),
            mask=mask.filter(ImageFilter.GaussianBlur(r)).resize(im.size),
        )
    pixels = np.array(im.resize((int(W * AA), int(H * AA)), Image.Resampling.BILINEAR))
    faces = np.ascontiguousarray(faces, dtype=np.float32)
    rasterizer()(pixels.ctypes.data, pixels.shape[1], pixels.shape[0], faces.ctypes.data, len(faces))
    image = Image.fromarray(pixels).resize((W, H), Image.Resampling.BILINEAR)
    return image, project


@lru_cache(None)
def brand(size):
    return (
        Image.open(ASSETS / "branding/icon-192.png")
        .convert("RGBA")
        .resize((size, size), Image.Resampling.LANCZOS)
    )


def logo(im, x, y, size=49, dark=True):
    icon = brand(size)
    im.paste(icon, (x, y), icon)
    ImageDraw.Draw(im).text(
        (x + size * 1.28, y + size * 0.46),
        "BenchUp",
        anchor="lm",
        font=font(round(size * 0.76)),
        fill=CREAM if dark else INK,
    )


def headline(im, words, t, x=67, y=204, size=88, dark=False, step=0.1):
    d = ImageDraw.Draw(im)
    for i, word in enumerate(words):
        p = out((t - i * step) / 0.23)
        if p > 0:
            color = ("#ff967f" if dark else RED) if word.startswith("*") else (CREAM if dark else INK)
            d.text(
                (x - 46 * (1 - p), y + i * size * 1.075),
                word.strip("*"),
                fill=color,
                font=font(size),
                anchor="lt",
            )


def zoom(im, cx, cy, width):
    width = min(width, im.width, im.height * 16 / 9)
    height = width * 9 / 16
    x = max(0, min(cx - width / 2, im.width - width))
    y = max(0, min(cy - height / 2, im.height - height))
    return im.resize((W, H), Image.Resampling.BICUBIC, box=(x, y, x + width, y + height)), lambda a, b: (
        (a - x) * W / width,
        (b - y) * W / width,
    )


def pulse(im, pt, elapsed):
    x, y = map(round, pt)
    if 0 <= elapsed < 0.48:
        d = ImageDraw.Draw(im, "RGBA")
        f = elapsed / 0.48
        d.circle(
            (x, y),
            10 + 29 * out(f),
            fill=(217, 72, 54, round(60 * (1 - f))),
            outline=(217, 72, 54, round(255 * (1 - f))),
            width=4,
        )


def pointer(im, pt, pressed):
    x, y = map(round, pt)
    arrow = cursor(pressed)
    im.paste(arrow, (x - 5, y - 3), arrow)


def tag(im, text, t, right=False):
    label = font(36)
    w = round(label.getlength(text)) + 58
    x = W - w - 52 if right else 52
    y = 590 + round(150 * (1 - out(t / 0.26)))
    d = ImageDraw.Draw(im)
    d.rounded_rectangle((x, y, x + w, y + 77), 12, fill=INK)
    d.rounded_rectangle((x + 16, y + 18, x + 21, y + 59), 2, fill="#ff846c")
    d.text((x + 35, y + 36), text, font=label, fill=CREAM, anchor="lm")


@lru_cache(None)
def events(name):
    return json.loads((FOOTAGE / name / "take.json").read_text())


def live(name, frame, camera):
    """Frame-accurate cut from browser footage, with the captured OS pointer restored."""
    path = FOOTAGE / name / f"{frame:03}.jpg"
    track = events(name)
    x, y, buttons, _ = track[frame]
    with Image.open(path) as source:
        im, xy = zoom(source, *interpolate(frame, camera))
    # The click happens between frames. Show the press on the original control
    # before its panel changes, then keep the pulse at the recorded position.
    click = next(
        (
            i
            for i in range(min(frame + 1, len(track) - 1), max(frame - 15, -1), -1)
            if track[i][3] is not None
        ),
        None,
    )
    if click is not None:
        pulse(im, xy(*track[click][3]), (frame - click + 1) / FPS)
    pointer(im, xy(x, y), buttons or (click is not None and frame - click < 3))
    return im


def hook(t):
    opening = 1 - ease((t - 0.12) / 1.28)
    im, _ = furniture(
        "armchair",
        (904, 354 + 26 * opening),
        558 - 171 * opening,
        11 + 37 * out(t / 2.95),
        21 + 5 * sin(t * 1.3),
        0.66 * opening,
    )
    logo(im, 68, 58, dark=False)
    headline(im, ["What will", "you build", "*next?"], t + 0.1, y=205, size=98, step=0.36)
    return im


def design(t):
    if t < 2.03:
        im = live(
            "design",
            round(t * FPS),
            [(0, (720, 405, 1440)), (36, (735, 450, 1080)), (60, (757, 394, 803))],
        )
        tag(im, "Design in 3D", t)
        return im
    p = ease((t - 2.43) / 1.37)
    extra = round(250 * p) / 1000
    im, project = furniture(
        "side-table", (661, 407), 691, 34 - 12 * p, 23, extra=extra, dark=True, grid=True
    )
    d = ImageDraw.Draw(im)
    a = project([0, 0, 0.55])[:2]
    b = project([0.5 + extra, 0, 0.55])[:2]
    u = (b - a) / np.linalg.norm(b - a)
    v = np.array([u[1], -u[0]])
    for pt in (a, b):
        d.line((tuple(pt), tuple(pt + 49 * v)), fill=CREAM, width=2)
        d.circle(tuple(pt), 6, fill="#ff735c")
        d.line(
            (tuple(pt + 34 * v - 7 * u - 7 * v), tuple(pt + 34 * v + 7 * u + 7 * v)), fill=CREAM, width=3
        )
    d.line((tuple(a + 34 * v), tuple(b + 34 * v)), fill=CREAM, width=2)
    x, y = (a + b) / 2 + 34 * v
    d.rounded_rectangle((x - 87, y - 31, x + 87, y + 31), 9, fill=INK)
    d.text((x, y - 1), f"{round(500 + extra * 1000)} mm", font=font(34), anchor="mm", fill=CREAM)
    logo(im, 50, 44)
    return im


def constraints(t):
    # Continue from the animation with 750 mm already entered. Cut on Apply.
    f = round(t * FPS)
    if f < 20:
        im = live("constraints", max(21, f + 18), [(21, (720, 470, 840)), (37, (725, 471, 825))])
    else:
        im = live("linked", f - 20, [(0, (725, 471, 825)), (48, (730, 470, 811))])
    tag(im, "Constraints", t)
    return im


def detail(t):
    if t < 1.46:
        colors = [(215, 179, 122), (155, 82, 40), (109, 63, 39)]
        label = ["White oak", "Cherry", "Black walnut"]
        selected = min(2, int(t / 0.47))
        im, _ = furniture("armchair", (885, 373), 581, 52 - t * 23, 26, stain=colors[selected])
        logo(im, 65, 58, dark=False)
        headline(im, ["Choose", "your wood."], t, size=81, y=193)
        d = ImageDraw.Draw(im)
        for i, color in enumerate(colors):
            x = 115 + i * 107
            d.circle((x, 452), 39, fill=color)
            if selected == i:
                d.circle((x, 452), 46, outline=INK, width=3)
        d.text((67, 531), label[selected], font=font(38), fill=RED)
    elif t < 2.65:
        f = round(t * FPS) - 44
        im = live("edge", f, [(0, (866, 369, 1130)), (15, (843, 428, 704)), (35, (821, 459, 476))])
        tag(im, "Shape the edges", f / FPS)
    else:
        f = round(t * FPS) - 80
        im = live("joint", f, [(0, (774, 358, 1240)), (15, (761, 363, 1160)), (51, (688, 458, 937))])
        tag(im, "Precision joinery", f / FPS, True)
    return im


def checks(t):
    f = round(t * FPS)
    im = live(
        "checks",
        f,
        [
            (0, (720, 405, 1440)),
            (36, (935, 407, 1080)),
            (47, (962, 408, 1010)),
            (48, (1060, 336, 752)),
            (88, (1075, 371, 715)),
            (113, (1097, 380, 688)),
        ],
    )
    if f < 50:
        tag(im, "Catch clashes early", t)
    else:
        tag(im, "Preview the fix", (f - 50) / FPS)
    return im


def shop(t):
    f = round(t * FPS)
    im = live(
        "shop",
        f,
        [
            (0, (720, 363, 1324)),
            (11, (720, 351, 1280)),
            (34, (702, 336, 872)),
            (51, (734, 326, 1170)),
            (55, (734, 326, 1170)),
            (76, (740, 276, 881)),
            (96, (735, 344, 1236)),
            (101, (735, 360, 1312)),
            (129, (731, 434, 1103)),
            (173, (836, 530, 770)),
        ],
    )
    if f < 54:
        tag(im, "Cut lists", t)
    elif f < 99:
        tag(im, "Cost estimates", (f - 54) / FPS)
    else:
        tag(im, "Workshop plans", (f - 99) / FPS)
    return im


def assembly(t):
    p = ease((t - 0.1) / 1.32)
    yaw = 39 - 16 * ease(t / 2.5)
    im, _ = furniture("box", (871, 357 + p * 118), 1530 - 185 * p, yaw, 26, lid=1.5 * p)
    logo(im, 65, 58, dark=False)
    headline(im, ["Test your", "*assembly."], t, size=80, y=263)
    return im


def cnc(t):
    f = round(t * FPS)
    im = live("cnc", f, [(0, (720, 398, 1440)), (15, (720, 388, 1420)), (53, (720, 443, 1080))])
    tag(im, "CNC export  ·  DXF / SVG", t, True)
    return im


@lru_cache(None)
def code():
    qr = qrcode.QRCode(box_size=7, border=4)
    qr.add_data(URL)
    return qr.make_image(fill_color=INK, back_color="white").convert("RGB")


def cta(t):
    if round(t * FPS) < 39:
        key, scale = [("workbench", 439), ("bookshelf", 341), ("bed-frame", 281), ("armchair", 539)][
            round(t * FPS) // 10
        ]
        im, _ = furniture(key, (880, 364), scale, 22 + t * 13, 24)
        logo(im, 67, 60, dark=False)
        headline(im, ["What will", "you build", "*next?"], t + 0.2, size=93)
    else:
        r = t - 1.3
        im = background(True).copy()
        logo(im, 82, 93, 78)
        headline(im, ["Try BenchUp", "*free today."], r, x=77, y=241, size=95, dark=True)
        d = ImageDraw.Draw(im)
        d.text((82, 501), "Open in your browser or download the app.", font=font(31, 450), fill=CREAM)
        d.text((82, 604), URL, font=font(42), fill="#ffad96")
        q = code()
        pos = (943, round(235 + 30 * (1 - out(r / 0.3))))
        im.paste(q, pos)
        d.text(
            (pos[0] + q.width / 2, pos[1] + q.height + 36),
            "Scan to explore",
            font=font(23),
            anchor="mm",
            fill=CREAM,
        )
    return im


def shot(t):
    index = max(i for i, s in enumerate(SCENES) if s["at"] <= t)
    scene = SCENES[index]
    elapsed = t - scene["at"]
    # Fit the original camera and mouse paths to their new voice-over cues.
    source_frames = {"detail": 132, "checks": 114, "shop": 174}
    if scene["id"] in source_frames:
        duration = SCENES[index + 1]["at"] - scene["at"]
        elapsed = round(elapsed / duration * source_frames[scene["id"]]) / FPS
    return {
        "hook": hook,
        "design": design,
        "constraints": constraints,
        "detail": detail,
        "checks": checks,
        "shop": shop,
        "assembly": assembly,
        "cnc": cnc,
        "cta": cta,
    }[scene["id"]](elapsed)


def encode(path):
    args = [
        FF,
        "-nostdin",
        "-v",
        "error",
        "-f",
        "rawvideo",
        "-pix_fmt",
        "rgb24",
        "-s",
        f"{W}x{H}",
        "-r",
        str(FPS),
        "-i",
        "pipe:0",
        "-an",
        "-c:v",
        "libx264",
        "-preset",
        "veryfast",
        "-crf",
        "15",
        "-threads",
        "3",
        "-pix_fmt",
        "yuv420p",
        path,
    ]
    with subprocess.Popen(args, stdin=subprocess.PIPE) as process:
        for frame in range(FPS * BOARD["duration"]):
            process.stdin.write(shot(frame / FPS).tobytes())
    if process.returncode:
        raise subprocess.CalledProcessError(process.returncode, args)


def mix(visuals, voice, music, constraints_voice, assembly_voice, output):
    # Source trims fall in pauses. Match the quieter pickups to the original
    # narrator before normalizing, keeping the 30-second music bed intact.
    cue = {scene["id"]: scene["at"] for scene in SCENES}

    def line(source, name, start, end, duration, gain=0):
        tempo = (end - start) / duration
        return (
            f"[{source}]atrim=start={start}:end={end},asetpts=PTS-STARTPTS,"
            f"volume={gain}dB,atempo={tempo:.6f},apad,atrim=duration={duration:.3f}[{name}];"
        )

    filters = (
        "[1:a]asplit=3[original][features][close];"
        "[original]atrim=end=6.9[opening];"
        + line("3:a", "width", 0.15, 2.69, cue["detail"] - 6.9, gain=2)
        + line("features", "planning", 6.99, 19.26, cue["assembly"] - cue["detail"])
        + line("4:a", "box", 0.09, 4.7, cue["cta"] - cue["assembly"], gain=2)
        + line("close", "cta", 24.1, 29.7, BOARD["duration"] - cue["cta"])
        + "[opening][width][planning][box][cta]concat=n=5:v=0:a=1,"
        "highpass=f=75,loudnorm=I=-16:TP=-2:LRA=7,aresample=48000[voice];"
        "[2:a]loudnorm=I=-24:TP=-4:LRA=8,aresample=48000,afade=t=out:st=29.72:d=0.28[bed];"
        "[voice][bed]amix=inputs=2:duration=first:normalize=0,"
        "alimiter=limit=0.90:level=0:latency=1[audio]"
    )
    subprocess.run(
        [
            FF,
            "-nostdin",
            "-v",
            "error",
            "-i",
            visuals,
            "-i",
            voice,
            "-i",
            music,
            "-i",
            constraints_voice,
            "-i",
            assembly_voice,
            "-filter_complex",
            filters,
            "-map",
            "0:v:0",
            "-map",
            "[audio]",
            "-c:v",
            "copy",
            "-c:a",
            "aac",
            "-b:a",
            "192k",
            "-ac",
            "2",
            "-metadata:s:a:0",
            "language=eng",
            "-metadata",
            "title=" + BOARD["title"],
            "-t",
            str(BOARD["duration"]),
            "-movflags",
            "+faststart",
            output,
        ],
        check=True,
    )


def storyboard(tmp, pdf):
    rows = []
    for n, scene in enumerate(SCENES, 1):
        still = scene["still"]
        end = SCENES[n]["at"] if n < len(SCENES) else BOARD["duration"]
        if not scene["at"] <= still < end:
            raise ValueError(f"Preview outside scene {n}")
        shot(still).save(tmp / f"{n}.jpg", quality=94)
        rows.append(f"""<article>
          <img src="{n}.jpg">
          <section><header>{escape(scene["section"])}
          <time>00:{scene["at"]:04.1f} – 00:{end:04.1f}</time></header>
          <p>“{escape(scene["text"])}”</p><aside>{escape(scene["visual"])}</aside></section>
        </article>""")
    css = """
    @page {size:940px 1330px; margin:0}
    @font-face {font-family:Inter;src:url('FONT');font-weight:400 600}
    * {box-sizing:border-box}
    body {margin:0; color:#142d27; font:17px Inter; padding:39px 48px}
    main, article, header, footer {display:flex; align-items:center; gap:12px}
    main {font-size:24px; font-weight:600} main img {width:39px}
    span,footer,header {font:600 13px Inter; letter-spacing:1px; text-transform:uppercase}
    span,time,a {margin-left:auto} a {text-transform:none; letter-spacing:0; color:#142d27}
    h1 {font-size:43px; letter-spacing:-1.5px; margin:15px 0 24px}
    article {height:121px; border-top:1px solid #c3d1ce; gap:26px}
    article img {width:190px; border-radius:7px} section {flex:1}
    header {color:#ba412c} time {font-variant-numeric:tabular-nums; color:#52605b}
    p {font-size:18px; font-weight:600; margin:5px 0; line-height:1.2}
    aside {color:#485d57; line-height:1.3; font-size:15px}
    footer {border-top:1px solid #c3d1ce; padding-top:15px}
    """.replace("FONT", (ASSETS / "fonts/Inter-UI.ttf").as_uri())
    html = tmp / "promo.html"
    icon = (ASSETS / "branding/icon-192.png").as_uri()
    html.write_text(
        f"""<!doctype html><html lang="en"><meta charset="utf-8">
        <title>{escape(BOARD["title"])}</title><style>{css}</style>
        <main><img src="{icon}">BenchUp<span>Campaign storyboard &nbsp; / &nbsp; 30 seconds &nbsp; / &nbsp; EN</span></main>
        <h1>{escape(SCENES[0]["text"])}</h1>{"".join(rows)}
        <footer>Voice-over &amp; shot direction <a href="{escape(URL)}">{escape(URL)}</a></footer>
        </html>""",
        encoding="utf-8",
    )
    print_board(html, pdf, 940, 1330)


def main():
    target = destination(TARGET / "BenchUp-Promo-EN.mp4", DIST)
    target.parent.mkdir(parents=True, exist_ok=True)
    audio = [TARGET / "audio" / f"{name}.wav" for name in ("advoice", "music", "constraints", "assembly")]
    takes = ("design", "constraints", "linked", "edge", "joint", "checks", "shop", "cnc")
    for path in (*audio, *(FOOTAGE / clip / "take.json" for clip in takes)):
        if not path.is_file():
            raise FileNotFoundError(f"Missing local source {path}. See scripts/video/README.md")
    if BOARD["duration"] != 30:
        raise ValueError("The music, voice and motion are timed to exactly 30 seconds.")
    with TemporaryDirectory(dir=target.parent) as tmp:
        visuals = Path(tmp) / "frames.mp4"
        board = Path(tmp) / target.with_suffix(".pdf").name
        storyboard(Path(tmp), board)
        encode(visuals)
        ready = Path(tmp) / target.name
        mix(visuals, *audio, ready)
        ready.replace(target)
        board.replace(target.with_suffix(".pdf"))
    print(target)


if __name__ == "__main__":
    main()
