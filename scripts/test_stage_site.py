import json
import os
import re
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
import xml.etree.ElementTree as ET

from stage_site import DEFAULT_URL, FILES, stage


class StageSiteTests(unittest.TestCase):
    def test_staging_preserves_links_regardless_of_repository_and_pages_configuration(self):
        source = Path(__file__).resolve().parents[1] / 'site'
        with tempfile.TemporaryDirectory() as directory, patch.dict(os.environ, {
            'GITHUB_REPOSITORY': 'someone/wood-editor',
            'PAGES_BASE_URL': 'https://fork.example.org/',
        }):
            target = Path(directory)
            (target / 'play').mkdir()
            (target / 'play/index.html').write_text('existing editor')
            stage(source, target)
            for name in FILES:
                self.assertEqual((target / name).read_bytes(), (source / name).read_bytes())
            page = (target / 'index.html').read_text()
            data = json.loads(page.split('<script type="application/ld+json">')[1].split('</script>')[0])
            self.assertEqual(data['url'], DEFAULT_URL)
            self.assertIn(f'href="{DEFAULT_URL}"', page)
            self.assertIn('https://github.com/zerobuck3d/benchup/releases/latest', page)
            locations = ET.parse(target / 'sitemap.xml').findall('{*}url/{*}loc')
            self.assertEqual([node.text for node in locations], [DEFAULT_URL])
            self.assertIn(DEFAULT_URL + 'sitemap.xml', (target / 'robots.txt').read_text())
            self.assertIn(f'({DEFAULT_URL})', (target / 'llms.txt').read_text())
            self.assertTrue((target / 'assets/screenshots/benchup.jpg').is_file())
            self.assertEqual((target / 'play/index.html').read_text(), 'existing editor')

    def test_demo_player_uses_staged_media(self):
        source = Path(__file__).resolve().parents[1] / 'site'
        with tempfile.TemporaryDirectory() as directory:
            target = Path(directory)
            stage(source, target)
            page = (target / 'index.html').read_text()
            hero = page.split('<section class="hero wrap"', 1)[1].split('</section>', 1)[0]
            self.assertNotIn('screenshots/benchup.jpg', hero)
            self.assertIn('<video controls playsinline', hero)
            for suffix in ('jpg', 'mp4', 'en.vtt'):
                path = f'media/benchup-demo.{suffix}'
                self.assertIn(f'"{path}"', hero)
                self.assertEqual((target / path).read_bytes(), (source / path).read_bytes())

    def test_readme_embeds_the_demo_with_a_linked_poster_for_mobile(self):
        readme = (Path(__file__).resolve().parents[1] / 'README.md').read_text()
        demo = f'{DEFAULT_URL}media/benchup-demo.mp4'
        # Blank lines keep the poster outside raw HTML blocks in Markdown readers.
        self.assertRegex(
            readme,
            r'<video controls src="https://github\.com/user-attachments/assets/[0-9a-f-]{36}">\n\n'
            r'\[!\[[^\]]+\]\(site/media/benchup-demo\.jpg\)\]'
            rf'\({re.escape(demo)}\)\n\n</video>',
        )
        self.assertNotRegex(readme, r'(?m)^https://github\.com/user-attachments/')
        self.assertEqual(readme.count(demo), 1)
        self.assertNotIn('![BenchUp editor screenshot]', readme)


if __name__ == '__main__':
    unittest.main()
