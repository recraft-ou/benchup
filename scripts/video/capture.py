"""Film BenchUp's French side-table example from a local WebAssembly build."""
import argparse
from contextlib import contextmanager
import io
import json
import math
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import time
from functools import partial
from threading import Thread
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer

from PIL import Image, ImageDraw, ImageFilter
from playwright.sync_api import sync_playwright

from video_paths import DIST, ENV, OUTPUT, ROOT, destination


SIZE = (1280, 720)
FPS = 30
SCENES = ("model", "dimensions", "cutlist")
MM, TABLE, SHELF = (968, 203), (778, 438), (596, 410)


class Assets(SimpleHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def list_directory(self, path):
        self.send_error(404)


def near(im, xy, color, tolerance=9):
    return all(abs(a-b) <= tolerance for a, b in zip(im.getpixel(xy), color))


def cut_button(frame):
    # The list icon has three horizontal rules. Its x position varies with
    # the number of stages in the toolbar.
    gray = frame.convert("L")
    for x in range(710, 980):
        if (all(gray.getpixel((x+dx, y)) < 190 for dx in range(6) for y in (22, 25, 32))
                and all(gray.getpixel((x+dx, 29)) > 215 for dx in range(6))):
            return (x+1, 28)
    raise RuntimeError("Cut list icon missing from the toolbar")


def panel_top(im):
    # A CNC action in newer builds shifts the entire plan down.
    birch = (230, 211, 168)
    for y in range(370, 500):
        if (near(im, (365, y), birch) and near(im, (408, y+77), birch)
                and near(im, (580, y-98), (251, 233, 230), 5)):
            return y
    return None


@contextmanager
def local_app(dist):
    if (ENV / "browsers").is_dir():
        os.environ["PLAYWRIGHT_BROWSERS_PATH"] = str(ENV / "browsers")
    if (ENV / "libs").is_dir():
        current = os.environ.get("LD_LIBRARY_PATH")
        os.environ["LD_LIBRARY_PATH"] = str(ENV / "libs") + (":" + current if current else "")
    handler = partial(Assets, directory=str(dist))
    with ThreadingHTTPServer(("127.0.0.1", 0), handler) as server, sync_playwright() as pw:
        Thread(target=server.serve_forever, daemon=True).start()
        try:
            yield pw, f"http://127.0.0.1:{server.server_port}/"
        finally:
            server.shutdown()


def capture(dist, debug=None):
    with local_app(dist) as (pw, origin):
        return record(pw, origin, debug)


def chromium(pw):
    return pw.chromium.launch(headless=True, args=[
        "--enable-unsafe-swiftshader", "--use-angle=swiftshader",
    ])


def open_app(browser, origin, locale):
    page = browser.new_page(viewport=dict(zip(("width", "height"), SIZE)),
                            locale=locale, color_scheme="light",
                            device_scale_factor=1, service_workers="block")
    page.route("**/*", lambda r: r.continue_() if r.request.url.startswith(origin) else r.abort())
    page.route_web_socket("**/*", lambda ws: ws.close())
    errors = []
    page.on("pageerror", lambda err: errors.append(str(err)))
    page.goto(origin, wait_until="domcontentloaded")
    page.locator("#loading").wait_for(state="hidden", timeout=60000)
    page.locator("#benchup-canvas").wait_for(state="visible")
    return page, errors


def record(pw, origin, debug):
    shots = {}
    browser = chromium(pw)
    page, errors = open_app(browser, origin, "fr-FR")

    def verify(name, check, delay=550):
        # BenchUp draws its controls on a single canvas. Check several
        # independent visual landmarks before accepting each keyframe.
        deadline = time.monotonic() + 15
        page.wait_for_timeout(delay)
        while True:
            if errors:
                raise RuntimeError(errors[-1])
            frame = Image.open(io.BytesIO(page.screenshot())).convert("RGB")
            sample = frame.resize(SIZE)
            if debug:
                sample.save(debug / f"{name}.png")
            if check(sample):
                print(f"OK  {name}  {page.title()}", flush=True)
                shots[name] = frame
                return
            if time.monotonic() > deadline:
                raise RuntimeError(f"Unexpected BenchUp screen: {name} ({page.title()}). "
                                   "Check the build and coordinates using --debug-dir.")
            page.wait_for_timeout(250)

    def click(xy):
        page.mouse.move(*xy)
        page.wait_for_timeout(140)
        page.mouse.click(*xy, delay=130)

    white = (255, 255, 255)
    walnut = (118, 79, 54)
    pink = (251, 233, 230)
    verify("start", lambda im: near(im, (780, 405), walnut)
           and near(im, (80, 198), (182, 60, 45)) and near(im, (945, 200), white, 2), 1200)
    click(MM)
    page.mouse.move(876, 292)
    verify("mm", lambda im: near(im, (945, 200), (245, 244, 241), 4)
           and near(im, (1135, 200), white, 2))
    page.mouse.move(*TABLE)
    verify("over_table", lambda im: near(im, (780, 405), walnut), 280)
    with page.expect_response(re.compile(r"/assets/start/side-table\.bup$")) as project:
        click(TABLE)
    if not project.value.ok:
        raise RuntimeError("Cannot load side-table.bup")
    page.wait_for_function("document.title.includes('Table d’appoint')")
    verify("opened", lambda im: near(im, (1111, 224), (255, 240, 208))
           and near(im, (20, 259), walnut, 15), 1100)

    # Omit loading and setup time from the edit. These preferences and
    # project materials belong only to this disposable browser context.
    click((1130, 262))  # Ajouter les matériaux du projet
    page.wait_for_timeout(700)
    active = (29, 33, 38)
    wood = (730, 126) if near(shots["opened"], (730, 126), active) else (783, 121)
    if not near(shots["opened"], wood, active):
        click((790, 129))  # Bois
    verify("wood", lambda im: near(im, (624, 282), walnut)
           and near(im, (1041, 211), white) and near(im, wood, active, 15))
    page.mouse.move(640, 260)
    # Give the canvas time to register the viewport hover before zooming,
    # even on machines using software rendering.
    next_paint = "() => new Promise(done => requestAnimationFrame(() => requestAnimationFrame(() => done(true))))"
    page.evaluate(next_paint)
    page.mouse.wheel(0, 210)
    page.evaluate(next_paint)
    page.wait_for_timeout(1000)
    page.mouse.move(863, 345)
    verify("model", lambda im: near(im, (620, 267), walnut)
           and near(im, SHELF, (220, 202, 161), 13)
           and not near(im, (455, 290), walnut))

    page.mouse.move(*SHELF)
    verify("over_shelf", lambda im: near(im, (620, 267), walnut), 360)
    click(SHELF)
    verify("dimensions", lambda im: near(im, (70, 235), pink)
           and near(im, (626, 270), white, 3)
           and near(im, (765, 245), white, 4))
    cut = cut_button(shots["dimensions"])
    page.mouse.move(*cut)
    verify("over_cut", lambda im: near(im, (70, 235), pink), 260)
    click(cut)
    page.mouse.move(745, 125)
    verify("cutlist", lambda im: panel_top(im) is not None and near(im, (70, 235), pink))
    browser.close()
    return shots


def cursor(pressed):
    # Supersampling keeps the pointer legible on both light and dark wood.
    sprite = Image.new("RGBA", (144, 168))
    scale = 3.5 if pressed else 4
    shape = [(20+x*scale, 16+y*scale) for x, y in
             [(0, 0), (21, 19), (12, 19), (17, 30), (11, 33), (6, 22), (0, 28), (0, 0)]]
    draw = ImageDraw.Draw(sprite)
    draw.polygon(shape, "#162430")
    draw.line(shape, "white", width=8, joint="curve")
    shadow = Image.new("RGBA", sprite.size, (0, 0, 0, 150))
    shadow.putalpha(sprite.getchannel("A").filter(ImageFilter.GaussianBlur(6)))
    shadow.alpha_composite(sprite, (0, -4))
    return shadow.resize((36, 42), Image.Resampling.LANCZOS)


def interpolate(t, points):
    """Interpolate a path with zero velocity at each stop."""
    start, a = points[0]
    for end, b in points[1:]:
        if t < end:
            u = max(0, (t-start)/(end-start))
            u = u*u*(3-2*u)
            return tuple(x+(y-x)*u for x, y in zip(a, b))
        start, a = end, b
    return a


def timeline(shots):
    cut = cut_button(shots["dimensions"])
    top = panel_top(shots["cutlist"])
    # Key times are fractions of the corresponding scene's spoken duration.
    count = (82, 89)
    thickness = (733, 295)
    return [
        ([(0, "start"), (.24, "mm"), (.44, "over_table"), (.538, "model")],
         [(0, (612, 268)), (.20, MM), (.30, MM), (.48, TABLE), (.62, TABLE), (.85, count)],
         [.24, .51], [(0, (1,))], (640, 360)),
        ([(0, "model"), (.135, "over_shelf"), (.19, "dimensions")],
         [(0, count), (.155, SHELF), (.275, SHELF), (.41, (540, 295)),
          (.49, (540, 295)), (.59, (636, 295)), (.68, (636, 295)), (.79, thickness)],
         [.18], [(0, (1,)), (.22, (1,)), (.39, (1.65,)), (.81, (1.65,)), (.98, (1,))],
         (640, 320)),
        ([(0, "dimensions"), (.095, "over_cut"), (.16, "cutlist")],
         [(0, thickness), (.105, cut), (.22, cut), (.41, (378, top+54)), (.56, (378, top+54)),
          (.715, (594, top+34)), (.78, (594, top+34)), (.925, (674, top+175))],
         [.145], [(0, (1,)), (.22, (1,)), (.44, (1.44,))], (562, top+89)),
    ]


def frames(shots, lengths):
    pointers = (cursor(False), cursor(True))
    previous = None
    for n, scene in zip(lengths, timeline(shots)):
        states, path, clicks, camera, anchor = scene
        for i in range(n):
            t = i/(n-1)
            name = next(name for at, name in reversed(states) if t >= at)
            x, y = interpolate(t, path)
            zoom, = interpolate(t, camera)
            ax, ay = anchor
            if previous != (name, zoom):
                # A subpixel crop avoids jumps while zooming into the measurements.
                box = (ax-ax/zoom, ay-ay/zoom, ax+(SIZE[0]-ax)/zoom, ay+(SIZE[1]-ay)/zoom)
                background = shots[name].resize(SIZE, Image.Resampling.BICUBIC, box=box)
                previous = (name, zoom)
            frame = background.copy()
            x, y = round(ax+(x-ax)*zoom), round(ay+(y-ay)*zoom)
            last_click = max((at for at in clicks if at <= t), default=-1)
            elapsed = (t-last_click)*(n-1)/FPS
            if 0 <= elapsed < .56:
                u = elapsed/.56
                r = 9+28*(1-(1-u)**2)
                ring = ImageDraw.Draw(frame, "RGBA")
                ring.circle((x, y), r+1, outline=(255, 255, 255, int(200*(1-u))), width=6)
                ring.circle((x, y), r, fill=(230, 66, 38, int(58*(1-u))),
                            outline=(230, 66, 38, int(255*(1-u))), width=4)
            pointer = pointers[0 <= elapsed < .12]
            frame.paste(pointer, (x-5, y-3), pointer)
            yield frame


def encode(shots, lengths, out):
    ffmpeg = Path(sys.executable).with_name("ffmpeg")
    if not ffmpeg.is_file():
        ffmpeg = shutil.which("ffmpeg")
    if not ffmpeg:
        raise RuntimeError("FFmpeg is required beside Python or on PATH")
    out.parent.mkdir(parents=True, exist_ok=True)
    cmd = [str(ffmpeg), "-hide_banner", "-loglevel", "error", "-y", "-f", "rawvideo",
           "-pix_fmt", "rgb24", "-s", "1280x720", "-r", str(FPS), "-i", "pipe:0",
           "-an", "-c:v", "libx264", "-preset", "veryfast", "-crf", "15",
           "-threads", "3", "-pix_fmt", "yuv420p", "-movflags", "+faststart", str(out)]
    with subprocess.Popen(cmd, stdin=subprocess.PIPE) as proc:
        for frame in frames(shots, lengths):
            proc.stdin.write(frame.tobytes())
        proc.stdin.close()
        if proc.wait():
            raise RuntimeError("FFmpeg failed")
    print(f"{out}  {sum(lengths)} frames  {sum(lengths)/FPS:.3f} s", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--dist", type=Path, default=DIST)
    parser.add_argument("--storyboard", type=Path, default=ROOT / "storyboard.json")
    parser.add_argument("--out", type=Path, default=OUTPUT / "silent.mp4")
    parser.add_argument("--debug-dir", type=Path, help="Save unedited browser screenshots")
    args = parser.parse_args()
    if not (args.dist / "index.html").is_file():
        parser.error("--dist must point to a built BenchUp web app")
    try:
        args.out = destination(args.out, args.dist)
        if args.debug_dir:
            args.debug_dir = destination(args.debug_dir, args.dist, directory=True)
    except ValueError as error:
        parser.error(str(error))
    scenes = json.loads(args.storyboard.read_text(encoding="utf-8"))["scenes"]
    if tuple(s.get("id") for s in scenes) != SCENES:
        parser.error(f"Expected scene ids in order: {SCENES}")
    lengths = []
    duration = 0
    for scene in scenes:
        seconds = float(scene["duration"])
        if not math.isfinite(seconds) or seconds < 1:
            parser.error("Each scene needs a finite duration of at least one second")
        duration += seconds
        lengths.append(round(duration*FPS)-sum(lengths))
    if args.debug_dir:
        args.debug_dir.mkdir(parents=True, exist_ok=True)
    shots = capture(args.dist.resolve(), args.debug_dir)
    encode(shots, lengths, args.out)


if __name__ == "__main__":
    main()
