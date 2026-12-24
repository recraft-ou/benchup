from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from finalize_web_build import finalize, gzip_size


class FinalizeWebBuildTest(unittest.TestCase):
    def test_progress_uses_the_finished_wasm_size(self):
        with TemporaryDirectory() as tmp:
            dist = Path(tmp)
            index = dist / "index.html"
            wasm = dist / "benchup-app-deadbeef_bg.wasm"
            wasm.write_bytes(b"x" * 1000)
            index.write_text(
                "<script>await __trunkInitializer(init, './benchup-app-deadbeef_bg.wasm', "
                "1750, initializer(), true);</script>",
                encoding="utf-8",
            )

            self.assertEqual(finalize(dist), wasm)
            fixed = index.read_text(encoding="utf-8")
            self.assertIn("1000, initializer()", fixed)
            self.assertEqual(finalize(dist), wasm)
            self.assertEqual(index.read_text(encoding="utf-8"), fixed)
            self.assertLess(gzip_size(wasm), wasm.stat().st_size)

    def test_an_unrecognized_loader_fails_the_build(self):
        with TemporaryDirectory() as tmp:
            dist = Path(tmp)
            (dist / "index.html").write_text("<script></script>", encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "Expected one BenchUp WASM initializer"):
                finalize(dist)
