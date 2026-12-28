"""Check the Pages trust boundary with PyYAML."""
from fnmatch import fnmatchcase
from pathlib import Path
import unittest

import yaml


def jobs(filename):
    path = Path(__file__).resolve().parents[1] / ".github" / "workflows" / filename
    return yaml.safe_load(path.read_text())["jobs"]


class PagesWorkflowTests(unittest.TestCase):
    def test_automatic_pages_only_transfers_static_files(self):
        pages = jobs("pages.yml")
        self.assertEqual(pages["build"]["if"], "github.event_name == 'workflow_dispatch'")
        automatic = pages["release_site"]
        for guard in (
            "github.event.workflow_run.conclusion == 'success'",
            "github.event.workflow_run.event == 'push'",
            "github.event.workflow_run.path == '.github/workflows/build.yml'",
            "github.event.workflow_run.head_repository.full_name == github.repository",
        ):
            self.assertIn(guard, automatic["if"])
        steps = automatic["steps"] + pages["deploy"]["steps"]
        self.assertEqual([step["uses"].split("@")[0] for step in steps], [
            "actions/configure-pages",
            "actions/download-artifact",
            "actions/upload-pages-artifact",
            "actions/deploy-pages",
        ])
        self.assertEqual(steps[1]["with"]["run-id"], "${{ github.event.workflow_run.id }}")

    def test_site_artifact_is_separate_from_release_packages(self):
        release = jobs("build.yml")
        download = next(step["with"] for step in jobs("pages.yml")["release_site"]["steps"]
                        if step["uses"].startswith("actions/download-artifact@"))
        uploads = [step["with"]["name"] for step in release["wasm"]["steps"]
                   if step.get("uses", "").startswith("actions/upload-artifact@")
                   and step["with"]["path"] == "dist/site"]
        self.assertEqual(uploads, [download["name"]])
        packages = next(step["with"] for step in release["release"]["steps"]
                        if step.get("uses", "").startswith("actions/download-artifact@"))
        self.assertFalse(fnmatchcase(download["name"], packages["pattern"]))
