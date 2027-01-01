"""Capture the commercial's interactive shots in the running WebAssembly app."""

import argparse
import base64
import gzip
import json
import re
from pathlib import Path
from tempfile import TemporaryDirectory

from PIL import Image, ImageChops

from capture import chromium, interpolate, local_app, open_app
from video_paths import DIST, OUTPUT, ROOT, destination

FOOTAGE = OUTPUT / "promo" / "footage"
SIZE = {"width": 1440, "height": 900}

# Chromium screenshots omit the system pointer. Log what actually reached the
# window so the editor can render the pointer in the correct place after cropping.
EVENTS = """
() => {
    window.filmMouse = null;
    window.filmClick = null;
    window.addEventListener('click', e => {
        if (e.isTrusted && e.button === 0) window.filmClick = [e.clientX, e.clientY];
    }, true);
    for (const kind of ['pointermove','pointerdown','pointerup']) {
        window.addEventListener(kind, e => {
            if (e.isTrusted) window.filmMouse = [e.clientX, e.clientY, e.buttons];
        }, true);
    }
}
"""


def settle(page):
    page.evaluate(
        "() => new Promise(r => requestAnimationFrame(() => requestAnimationFrame(() => r(true))))"
    )


def click(page, x, y):
    page.mouse.move(x, y)
    settle(page)
    page.mouse.click(x, y, delay=140)
    settle(page)
    page.wait_for_timeout(330)


def box_project():
    """Use short blanks matching the six box parts. Dimensions are tenths of a mm."""
    stock = {
        "White oak": [120, 3200, 6000],
        "Birch plywood": [60, 2200, 3300],
        "Black walnut": [170, 2400, 3400],
    }
    with gzip.open(ROOT.parents[1] / "assets/start/box.bup") as file:
        project = json.load(file)
    for material in project["model"]["stock_materials"].values():
        material["dimensions"] = stock[material["name"]]
    return gzip.compress(json.dumps(project).encode())


def open_project(browser, origin, project):
    page, errors = open_app(browser, origin, "en-US")
    page.wait_for_timeout(1100)
    click(page, 966, 186)
    if project == "armchair":
        page.mouse.move(805, 486)
        settle(page)
        page.mouse.wheel(0, 1200)
        page.wait_for_timeout(850)
        click(page, 488, 534)
    elif project == "side-table":
        click(page, 778, 438)
    elif project == "hall":
        click(page, 130, 195)
    elif project == "box":
        with page.expect_file_chooser(timeout=8000) as dialog:
            click(page, 275, 195)
        dialog.value.set_files(
            {
                "name": "Box with lid.bup",
                "mimeType": "application/octet-stream",
                "buffer": box_project(),
            }
        )
    title = {
        "armchair": "Armchair",
        "hall": "Untitled",
        "box": "Box with lid",
        "side-table": "Side table",
    }[project]
    page.wait_for_function("s => document.title.includes(s)", arg=title, timeout=15000)
    page.wait_for_timeout(940)
    if project != "hall":
        click(page, 1127, 261)  # Add project materials to this temporary workshop.
    page.set_viewport_size(SIZE)
    page.wait_for_timeout(800)
    page.evaluate(EVENTS)
    return page, errors


def sample_rates(page):
    """Give the temporary workshop sample stock prices and an hourly labour rate."""
    key = "benchup.inspector.v1"
    prefs = page.evaluate("key => localStorage[key]", key)

    def price(m):
        return m[1] + "price:" + str(1.7 * float(m[2]))

    prefs = re.sub(r"(wood_type:Unspecified,thickness_mm:([0-9.]+),[^)]*\),)price:0\.0", price, prefs)
    prefs = prefs.replace(
        "estimate_pricing:(hourly:None,markup:0.0", "estimate_pricing:(hourly:Some(55.0),markup:15.0"
    )
    page.add_init_script(f"localStorage.setItem({json.dumps(key)}, {json.dumps(prefs)})")
    page.reload(wait_until="domcontentloaded")
    page.locator("#loading").wait_for(state="hidden", timeout=60000)
    page.wait_for_function("document.title.includes('Armchair')", timeout=20000)
    page.wait_for_timeout(1450)
    page.evaluate(EVENTS)


def record(page, errors, folder, name, count, points, clicks=(), orbit=None, *, keys=None):
    """Advance one real input step per output frame, at the pace Chromium can paint."""
    print(f"Recording {name} ({count} frames)", flush=True)
    track = []
    cdp = page.context.new_cdp_session(page)
    page.evaluate("window.filmClick=null")
    with TemporaryDirectory(dir=folder) as work:
        tmp = Path(work)
        # No pointer interpolation or app keyframes in the video editor. All
        # intermediate frames come from the browser, including navigation and hover feedback.
        for i in range(count):
            pos = tuple(round(x) for x in interpolate(i, points))
            if not track or pos != tuple(track[-1][:2]):
                page.mouse.move(*pos)
            if orbit and i == orbit[0]:
                page.mouse.down(button="middle")
            if orbit and i == orbit[1]:
                page.mouse.up(button="middle")
            if i in clicks:
                # Holding down across two paints can become a long press
                # when capturing WebGL on a machine without a hardware GPU.
                page.mouse.click(*pos, delay=100)
                settle(page)
            if keys and i in keys:
                page.keyboard.press(keys[i])
                settle(page)
            event = page.evaluate("""() => {
                const sample=[...window.filmMouse, window.filmClick];
                window.filmClick=null;
                return sample;
            }""")
            track.append(event)
            if errors:
                raise RuntimeError(errors[-1])
            if not track[-1]:
                raise RuntimeError("No browser mouse events received")
            data = cdp.send(
                "Page.captureScreenshot",
                {"format": "jpeg", "quality": 96, "optimizeForSpeed": True},
            )
            (tmp / f"{i:03}.jpg").write_bytes(base64.b64decode(data["data"]))
        cdp.detach()
        for i in clicks:
            if track[i][3] != track[i][:2]:
                raise RuntimeError(f"{name} did not register click {i}")
            a = Image.open(tmp / f"{i - 1:03}.jpg")
            b = Image.open(tmp / f"{min(i + 8, count - 1):03}.jpg")
            diff = ImageChops.difference(a, b).convert("L")
            if sum(diff.histogram()[32:]) < 1500:
                raise RuntimeError(f"{name} did not change after click {i}")
        (tmp / "take.json").write_text(json.dumps(track))
        dest = folder / name
        dest.mkdir(exist_ok=True)
        for i in range(count):
            (tmp / f"{i:03}.jpg").replace(dest / f"{i:03}.jpg")
        (tmp / "take.json").replace(dest / "take.json")
    print(f"Saved {name}", flush=True)


def armchair(page, errors, folder):
    # Orbit into the standard three-quarter view, then select the top back slat.
    page.mouse.move(834, 482)
    page.mouse.down(button="middle")
    settle(page)
    page.mouse.move(788, 465)
    settle(page)
    page.mouse.up(button="middle")
    settle(page)
    record(
        page,
        errors,
        folder,
        "design",
        61,
        [
            (0, (788, 465)),
            (26, (834, 482)),
            (28, (834, 482)),
            (40, (797, 306)),
            (46, (797, 306)),
            (60, (868, 379)),
        ],
        (41,),
        (0, 27),
    )
    edge(page, errors, folder)
    joint(page, errors, folder)


def edge(page, errors, folder):
    click(page, 582, 27)
    click(page, 1291, 131)  # Chamfer tool
    record(
        page,
        errors,
        folder,
        "edge",
        36,
        [(0, (1289, 130)), (14, (831, 462)), (19, (831, 462)), (35, (886, 421))],
        (16,),
    )


def joint(page, errors, folder):
    click(page, 487, 28)
    click(page, 128, 295)
    record(
        page,
        errors,
        folder,
        "joint",
        52,
        [(0, (903, 219)), (11, (1086, 129)), (16, (1086, 129)), (31, (825, 385)), (50, (751, 401))],
        (12,),
        (32, 51),
    )


def verify_resize(folder):
    # At this camera position the wider walnut top covers a patch of the
    # previously empty grid. Check both the live preview and the saved edit.
    for take, frame, expanded in (
        ("constraints", 0, False),
        ("constraints", 32, True),
        ("linked", 24, True),
    ):
        with Image.open(folder / take / f"{frame:03}.jpg") as image:
            patch = image.crop((697, 383, 715, 394)).convert("L")
            covered = sum(patch.histogram()[:160]) > patch.width * patch.height * 0.9
            if covered != expanded:
                raise RuntimeError(f"Unexpected tabletop width in {take} frame {frame}")


def constraints(page, errors, folder):
    """Edit the template's overall width and show its linked frame and shelf."""
    page.mouse.move(355, 392)
    settle(page)
    page.mouse.wheel(0, 350)
    page.wait_for_timeout(900)
    click(page, 455, 374)  # Front edge fx badge
    click(page, 1040, 410)  # First Width relationship
    record(
        page,
        errors,
        folder,
        "constraints",
        48,
        [
            (0, (967, 456)),
            (10, (860, 540)),
            (21, (860, 540)),
            (36, (1000, 653)),
            (41, (1000, 653)),
            (47, (1020, 585)),
        ],
        (11, 38),
        keys={14: "Control+a", 17: "7", 19: "5", 21: "0"},
    )
    # Reopen the resized edge so the dimension annotation and links both
    # refer to the new width. Cut straight from Apply to this close-up.
    page.keyboard.press("Escape")
    settle(page)
    click(page, 497, 393)
    record(
        page,
        errors,
        folder,
        "linked",
        49,
        [(0, (1000, 653)), (13, (976, 476)), (25, (976, 476)), (38, (974, 544)), (48, (974, 544))],
    )
    verify_resize(folder)


def checks(page, errors, folder):
    click(page, 426, 129)
    click(page, 720, 506)
    page.wait_for_function("document.title.includes('Hall bench')")
    page.wait_for_timeout(800)
    record(
        page,
        errors,
        folder,
        "checks",
        114,
        [
            (0, (810, 542)),
            (16, (948, 402)),
            (23, (948, 402)),
            (45, (1285, 585)),
            (53, (1285, 585)),
            (75, (1292, 309)),
            (88, (1349, 327)),
            (113, (1354, 517)),
        ],
        (47,),
    )


def shop(page, errors, folder):
    sample_rates(page)
    record(
        page,
        errors,
        folder,
        "shop",
        174,
        [
            (0, (683, 166)),
            (7, (812, 27)),
            (12, (812, 27)),
            (34, (599, 398)),
            (51, (936, 28)),
            (56, (936, 28)),
            (75, (847, 207)),
            (96, (1048, 27)),
            (101, (1048, 27)),
            (127, (898, 543)),
            (133, (898, 543)),
            (173, (948, 612)),
        ],
        (8, 52, 97, 128),
    )


def cnc(page, errors, folder):
    record(
        page,
        errors,
        folder,
        "cnc",
        54,
        [(0, (760, 230)), (12, (1121, 26)), (17, (1121, 26)), (53, (695, 440))],
        (13,),
    )


SHOTS = {
    "armchair": (armchair, "armchair"),
    "constraints": (constraints, "side-table"),
    "checks": (checks, "hall"),
    "shop": (shop, "armchair"),
    "cnc": (cnc, "box"),
}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--dist", type=Path, default=DIST)
    parser.add_argument("--only", choices=SHOTS)
    args = parser.parse_args()
    if not (args.dist / "index.html").is_file():
        parser.error("--dist must point to a built BenchUp web app")
    folder = destination(FOOTAGE, args.dist, directory=True)
    folder.mkdir(parents=True, exist_ok=True)
    with local_app(args.dist.resolve()) as (pw, origin):
        browser = chromium(pw)
        for name, (run, project) in SHOTS.items():
            if args.only and args.only != name:
                continue
            page, errors = open_project(browser, origin, project)
            try:
                run(page, errors, folder)
            except Exception:
                page.screenshot(path=folder / f"{name}-error.png")
                raise
            finally:
                page.close()
        browser.close()


if __name__ == "__main__":
    main()
