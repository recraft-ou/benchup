"""Run with Python Playwright and Chromium installed. No server or app build needed."""
from pathlib import Path
import unittest

from stage_site import DEFAULT_URL


class SiteAnalyticsTests(unittest.TestCase):
    def test_footer_consent(self):
        try:
            from playwright.sync_api import sync_playwright
        except ImportError:
            self.skipTest("Requires Python Playwright and Chromium")

        site = Path(__file__).resolve().parents[1] / "site"
        with sync_playwright() as playwright:
            browser = playwright.chromium.launch(headless=True)
            for width, height in [(1440, 900), (390, 844)]:
                with self.subTest(width=width):
                    page = browser.new_page(viewport={"width": width, "height": height},
                                            is_mobile=width < 640)
                    # Serve only the HTML and CSS, and intercept all requests to Google.
                    page.route("**/*", lambda route: route.abort())
                    page.route(DEFAULT_URL, lambda route: route.fulfill(path=site / "index.html"))
                    page.route(DEFAULT_URL + "styles.css", lambda route: route.fulfill(path=site / "styles.css"))
                    tags = []

                    def track_tag(route):
                        tags.append(route.request.url)
                        route.fulfill(content_type="application/javascript", body="")

                    page.route("https://www.googletagmanager.com/**", track_tag)
                    page.goto(DEFAULT_URL)
                    notice = page.locator("footer #analytics-notice")
                    self.assertEqual(page.locator(".analytics-actions").count(), 1)
                    self.assertEqual(notice.locator("button").all_text_contents(), ["Confirm", "Close"])
                    self.assertTrue(notice.evaluate("""el => getComputedStyle(el).position === 'fixed'
                        && el.getBoundingClientRect().bottom === innerHeight && el.scrollWidth === el.clientWidth"""))
                    notice.get_by_role("button", name="Close").click()
                    self.assertTrue(notice.is_hidden())
                    page.reload()
                    self.assertTrue(notice.is_hidden())
                    self.assertEqual(tags, [])

                    page.evaluate("localStorage.clear()")
                    page.reload()
                    with page.expect_request("https://www.googletagmanager.com/**"):
                        notice.get_by_role("button", name="Confirm").click()
                    self.assertTrue(notice.is_hidden())
                    page.reload()
                    self.assertTrue(notice.is_hidden())
                    self.assertEqual(len(tags), 2)

                    page.locator('[rel="privacy-policy"]').click()
                    with page.expect_navigation():
                        page.get_by_role("button", name="Withdraw consent").click()
                    self.assertTrue(notice.is_hidden())
                    self.assertEqual(len(tags), 2)
                    page.close()
            browser.close()


if __name__ == "__main__":
    unittest.main()
