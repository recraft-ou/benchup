"""Produce an illustrated English storyboard and a timed, narrated animatic."""
from html import escape
import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory
import wave

from PIL import Image, ImageDraw, ImageFont, ImageOps
from piper_tts import PiperVoice, SynthesisConfig
from playwright.sync_api import sync_playwright

from render import FFMPEG, FPS, mix
from video_paths import DIST, ENV, OUTPUT, ROOT, destination

ASSETS = ROOT.parents[1] / "assets"
REFS = OUTPUT / "references"
INK = "#182f2b"
PAPER = "#faf8f2"
SIZE = (1280, 720)


def font(size, weight=400):
    face = ImageFont.truetype(ASSETS / "fonts/Inter-UI.ttf", size)
    face.set_variation_by_axes([weight])
    return face


def lines(text, face, width):
    rows = [""]
    for word in text.split():
        candidate = (rows[-1] + " " + word).strip()
        if face.getlength(candidate) > width:
            rows.append(word)
        else:
            rows[-1] = candidate
    return "\n".join(rows)


def pictures(key):
    """Frame English details from BenchUp images. Extra stills are optional."""
    def shot(name, box=None):
        path = REFS / name
        if not path.is_file():
            path = ASSETS / "screenshots" / name
        with Image.open(path) as image:
            return image.convert("RGB").crop(box) if box else image.convert("RGB")

    def model(name, column=0):
        base = Image.new("RGB", (242, 214), PAPER)
        with Image.open(ASSETS / "start" / (name + ".webp")) as image:
            # BenchUp stores nine camera angles in a 3 x 3 sprite sheet.
            w, h = image.width//3, image.height//3
            tile = image.crop((column*w, 0, (column+1)*w, h))
            base.paste(tile, ((base.width-w)//2, (base.height-h)//2), tile)
        return base

    if key == "design":
        return [model("armchair"), shot("benchup.jpg", (310, 161, 1080, 759))]
    if key == "constraints":
        wood = shot("procedural-wood.jpg", (137, 159, 842, 810))
        return [wood, shot("rail.png", (0, 0, 456, 361))] if (REFS / "rail.png").exists() else [wood]
    if key == "checks":
        if (REFS / "bench.png").exists() and (REFS / "miter.png").exists():
            return [shot("bench.png", (310, 140, 1130, 790)), shot("miter.png", (330, 160, 1110, 780))]
        return [shot("joinery.jpg", (672, 249, 1010, 621))]
    if key == "assembly":
        box = model("box")
        return [box, shot("hinges.png", (320, 152, 1120, 770))] if (REFS / "hinges.png").exists() else [box]
    if key == "cnc" and (REFS / "sheets.png").exists():
        layout = Image.new("RGB", (970, 692), "#f5f4f1")
        for x, area in [(20, (312, 152, 655, 791)), (386, (675, 275, 953, 667)),
                        (688, (973, 289, 1223, 655))]:
            sheet = shot("sheets.png", area)
            layout.paste(sheet, (x, (layout.height-sheet.height)//2))
        return [layout]
    if key == "close":
        return [model("armchair", 2)]
    name, area = {
        "joinery": ("joinery.jpg", (301, 155, 1082, 781)),
        "shaping": ("shaping.jpg", (300, 157, 1137, 780)),
        "cutlist": ("cut-list.png", (301, 142, 1138, 887)),
        "cnc": ("pdf-exports.jpg", (654, 312, 1285, 790)),
        "estimate": ("estimate.png", (301, 149, 1137, 794)),
        "drawings": ("drawings.png", (316, 226, 1124, 797)),
        "agent": ("ai-agent-loft-bed.jpg", (8, 145, 1138, 805)),
    }[key]
    still = shot(name, area)
    if key == "agent":
        # Use the project prompt, leaving the terminal title and account out.
        still.paste((33, 33, 33), (0, 360, 578, 407))
        ImageDraw.Draw(still).text((22, 366), "Connected to BenchUp", font=font(23, 600), fill=PAPER)
    return [still]


def frame(scene, number, still):
    dark = scene["id"] in ("design", "checks", "assembly", "agent", "close")
    fg, bg = (PAPER, INK) if dark else (INK, PAPER)
    image = Image.new("RGB", SIZE, bg)
    draw = ImageDraw.Draw(image)
    logo = Image.open(ASSETS / "branding/icon-192.png")
    logo = logo.convert("RGBA").resize((48, 48), Image.Resampling.LANCZOS)
    image.paste(logo, (54, 49), logo)
    draw.text((115, 51), "BenchUp", fill=fg, font=font(32, 600))
    accent = "#ff9279" if dark else "#b73c2d"
    draw.line((57, 222, 92, 222), fill=accent, width=3)
    draw.text((104, 222), scene["section"].upper(), font=font(20, 600), anchor="lm", fill=accent)
    title = font(62, 600)
    y = draw.multiline_textbbox((53, 253), lines(scene["headline"], title, 442),
                                font=title, spacing=1)[3]
    draw.multiline_text((53, 253), lines(scene["headline"], title, 442), font=title, fill=fg, spacing=1)
    small = font(27)
    draw.multiline_text((56, y+25), lines(scene["caption"], small, 414), font=small, spacing=8,
                        fill="#cfddd8" if dark else "#465c56")
    for i in range(12):
        x = 57 + i*34
        draw.rectangle((x, 654, x+26, 658), fill=accent if i < number else ("#45605a" if dark else "#d9dcd5"))
    # Keep the diagram legible at its own aspect ratio and avoid masking controls.
    panel = Image.new("RGB", (724, 638), still.getpixel((2, 2)))
    scaled = ImageOps.contain(still, panel.size, Image.Resampling.LANCZOS)
    panel.paste(scaled, ((panel.width-scaled.width)//2, (panel.height-scaled.height)//2))
    mask = Image.new("L", panel.size)
    ImageDraw.Draw(mask).rounded_rectangle((0, 0, 723, 637), 22, fill=255)
    image.paste(panel, (515, 41), mask)
    return image


def voiceover(scenes, voice, tmp):
    model = PiperVoice.load(ROOT / "models" / (voice + ".onnx"))
    rate = model.config.sample_rate
    with wave.open(str(tmp / "voice.wav"), "wb") as out:
        out.setparams((1, 2, rate, 0, "NONE", ""))
        for scene in scenes:
            samples = round(scene["frames"] * rate / FPS)
            for pace in (1.01, 0.95, 0.9):
                config = SynthesisConfig(length_scale=pace, sentence_silence=0.14)
                speech = b"".join(c.audio_int16_bytes for c in model.synthesize(scene["text"], config))
                if speech and len(speech)//2 + round(rate*.42) <= samples:
                    break
            else:
                raise ValueError(f"Shorten the voice-over for {scene['id']}")
            lead = round(rate*.2)
            out.writeframes(bytes(lead*2) + speech + bytes(2*(samples-lead)-len(speech)))
            print(f"{scene['id']}  {len(speech)/(2*rate):.2f} s / {scene['duration']} s", flush=True)


def movie(board, tmp, seconds):
    playlist = []
    for number, scene in enumerate(board["scenes"], 1):
        images = pictures(scene["id"])
        for index, image in enumerate(images):
            name = f"{number}-{index}.png"
            frame(scene, number, image).save(tmp / name)
            scene["preview"] = name
            count = scene["frames"]
            n = round((index+1)*count/len(images))-round(index*count/len(images))
            playlist.extend([f"file {name}", f"option framerate {FPS}", f"duration {n/FPS:.9f}"])
    # concat needs a final timestamp to hold the last image for its entire shot.
    playlist.extend([f"file {name}", f"option framerate {FPS}"])
    (tmp / "frames.txt").write_text("\n".join(playlist)+"\n")
    subprocess.run([FFMPEG, "-v", "error", "-f", "concat", "-safe", "0", "-i", "frames.txt",
                    "-vf", f"fps={FPS}", "-t", str(seconds), "-c:v", "libx264", "-threads", "3",
                    "-preset", "veryfast", "-crf", "15", "-pix_fmt", "yuv420p", "silent.mp4"],
                   cwd=tmp, check=True)
    mix(tmp, ROOT / "audio/atelier.wav", -3, seconds, tmp / "overview.mp4",
        title=board["title"], language="eng")


def storyboard(board, tmp, seconds):
    """Print the shot list with the actual frames and narration used in the edit."""
    headings = ["Before you cut", "From edges to sheets", "From quote to workshop"]
    sections = []
    offset = 0
    for n, scene in enumerate(board["scenes"]):
        if n % 4 == 0:
            sections.append(f"""<section><header><img src="{ASSETS.as_uri()}/branding/icon-192.png">
                BenchUp <span>ENGLISH &nbsp; / &nbsp; {seconds:g} SEC &nbsp; / &nbsp; 16:9</span></header>
                <h1>{headings[n//4]}</h1>""")
        end = offset + scene["frames"] / FPS
        sections.append(f"""<article>
            <img src="{scene['preview']}">
            <div><b>{n+1:02} &nbsp; {escape(scene['section'])}</b>
            <time>00:{offset:04.1f} – 00:{end:04.1f}</time>
            <p>“{escape(scene['text'])}”</p>
            <aside>{escape(scene['visual'])}</aside></div>
            </article>""")
        offset = end
        if n % 4 == 3:
            sections.append(f"""<footer>STORYBOARD &nbsp; / &nbsp; VOICE-OVER &amp; SHOT DIRECTION
                             <span>0{n//4+1} &nbsp; / &nbsp; 03</span></footer></section>""")
    style = """
    @page {size: 840px 1120px; margin:0}
    @font-face {font-family:Inter;src:url('FONT');font-weight:400 600}
    * {box-sizing:border-box} body {margin:0; color:#182f2b; font:16px Inter}
    section {padding:42px 44px; break-after:page} section:last-child {break-after:auto}
    header {display:flex; align-items:center; gap:10px; font-size:23px; font-weight:600}
    header img {width:36px} span, footer {font-size:12px; letter-spacing:1.25px; color:#556761}
    span {margin-left:auto; float:right} h1 {font-size:38px; margin:22px 0 24px; letter-spacing:-1.2px}
    article {height:219px; border-top:1px solid #d0d7d3; display:flex; align-items:center; gap:25px}
    article img {width:314px; border-radius:8px} article div {flex:1}
    b {color:#b83b2c; text-transform:uppercase; font-size:14px; letter-spacing:.6px}
    time {float:right; font-size:13px; font-variant-numeric:tabular-nums}
    p {font-size:18px; font-weight:600; line-height:1.27; margin:10px 0}
    aside {color:#465c56; font-size:14px; line-height:1.4}
    footer {border-top:1px solid #d0d7d3; padding-top:15px}
    """.replace("FONT", (ASSETS / "fonts/Inter-UI.ttf").as_uri())
    html = tmp / "board.html"
    html.write_text(f'<!DOCTYPE html><html lang="en"><meta charset="utf-8"><title>BenchUp storyboard</title>'
                    f'<style>{style}</style>{"".join(sections)}</html>', encoding="utf-8")
    if (ENV / "browsers").is_dir():
        os.environ["PLAYWRIGHT_BROWSERS_PATH"] = str(ENV / "browsers")
    env = dict(os.environ)
    if (ENV / "libs").is_dir():
        env["LD_LIBRARY_PATH"] = os.pathsep.join(filter(None, (str(ENV / "libs"), env.get("LD_LIBRARY_PATH"))))
    with sync_playwright() as pw:
        browser = pw.chromium.launch(headless=True, env=env)
        page = browser.new_page(viewport={"width": 840, "height": 1120})
        page.goto(html.as_uri())
        page.evaluate("document.fonts.ready")
        if not page.evaluate("Array.from(document.images).every(im => im.naturalWidth > 0)"):
            raise ValueError("Missing storyboard image")
        page.pdf(path=tmp / "storyboard.pdf", prefer_css_page_size=True, print_background=True)
        browser.close()


def timing(board):
    if len(board["scenes"]) != 12:
        raise ValueError("The three-page storyboard needs twelve shots")
    for scene in board["scenes"]:
        scene["frames"] = round(scene["duration"] * FPS)
        if scene["frames"] < FPS:
            raise ValueError("Each shot needs at least one second")
    seconds = sum(scene["frames"] for scene in board["scenes"]) / FPS
    if seconds > 60:
        raise ValueError(f"The overview runs {seconds:g} seconds. Shorten it to one minute or less.")
    return seconds


def main():
    board = json.loads((ROOT / "overview.en.json").read_text(encoding="utf-8"))
    seconds = timing(board)
    target = destination(OUTPUT / "overview", DIST, directory=True)
    target.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(dir=target) as work:
        tmp = Path(work)
        voiceover(board["scenes"], board["voice"], tmp)
        movie(board, tmp, seconds)
        storyboard(board, tmp, seconds)
        for name in ("overview.mp4", "storyboard.pdf", "voice.wav"):
            (tmp / name).replace(target / name)
    print(f"{target}  ({seconds:g} s)")


if __name__ == "__main__":
    main()
