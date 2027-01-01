"""Print an illustrated storyboard using the local headless browser."""

import os

from playwright.sync_api import sync_playwright

from video_paths import ENV


def print_board(html, pdf, width, height):
    if (ENV / "browsers").is_dir():
        os.environ["PLAYWRIGHT_BROWSERS_PATH"] = str(ENV / "browsers")
    env = dict(os.environ)
    if (ENV / "libs").is_dir():
        env["LD_LIBRARY_PATH"] = os.pathsep.join(
            filter(None, (str(ENV / "libs"), env.get("LD_LIBRARY_PATH")))
        )
    with sync_playwright() as pw:
        browser = pw.chromium.launch(headless=True, env=env)
        page = browser.new_page(viewport={"width": width, "height": height})
        page.goto(html.as_uri())
        page.evaluate("document.fonts.ready")
        if not page.evaluate("Array.from(document.images).every(im => im.naturalWidth > 0)"):
            raise ValueError("Missing storyboard image")
        page.pdf(path=pdf, prefer_css_page_size=True, print_background=True)
        browser.close()
