"""Exercise video output rules without Chromium, Piper or a web build."""
import subprocess
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from video_paths import DIST, OUTPUT, ROOT, destination


class OutputTests(unittest.TestCase):
    def test_git_ignores_local_files_but_keeps_inputs(self):
        paths = [".venv/bin/python", "models/fr_FR-siwis-medium.onnx", "__pycache__/capture.pyc",
                 "output/BenchUp.mp4", "output/debug/model.png", "output/tmp/voice.wav",
                 "output/promo/footage/edge/011.jpg", "output/promo/footage/edge/take.json",
                 "output/promo/BenchUp-Promo-EN.pdf", "output/promo/BenchUp-Promo-EN.mp4",
                 "output/tmp/timed.json", "output/silent.mp4"]
        ignored = subprocess.run(["git", "check-ignore", "--no-index", "--", *paths,
                                  "storyboard.json", "audio/atelier.wav", "render.py",
                                  "promo.en.json", "record_promo.py", "promo.py"],
                                 cwd=ROOT, check=True, capture_output=True, text=True)
        self.assertEqual(ignored.stdout.splitlines(), paths)

    def test_in_tree_outputs_require_ignored_directories(self):
        self.assertEqual(destination(OUTPUT / "demo.mp4", DIST), OUTPUT / "demo.mp4")
        self.assertEqual(destination(OUTPUT / "debug", DIST, directory=True), OUTPUT / "debug")
        with self.assertRaises(ValueError):
            destination(ROOT / "demo.mp4", DIST)
        with self.assertRaises(ValueError):
            destination(ROOT / "debug", DIST, directory=True)
        with self.assertRaises(ValueError):
            destination(DIST / "demo.mp4", DIST)

    def test_external_output_and_symlink(self):
        with TemporaryDirectory() as tmp:
            out = Path(tmp).resolve() / "demo.mp4"
            self.assertEqual(destination(out, DIST), out)
            out.symlink_to(ROOT / "storyboard.json")
            with self.assertRaises(ValueError):
                destination(out, DIST)


if __name__ == "__main__":
    unittest.main()
