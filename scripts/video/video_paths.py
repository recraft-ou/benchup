"""Shared defaults and output checks for the two video entry points."""
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parent
ENV = ROOT / ".venv"
DIST = ROOT.parents[1] / "dist"
OUTPUT = ROOT / "output"


def destination(path, dist, *, directory=False):
    """Keep generated files out of the served build and Git's staging area."""
    path = path.expanduser()
    if path.is_symlink() or (not directory and path.suffix.lower() != ".mp4"):
        raise ValueError("Choose a regular .mp4 file or a non-symlink debug directory.")
    path = path.resolve()
    if path.is_relative_to(dist.resolve()) or ".git" in path.parts:
        raise ValueError("Choose a destination outside the web build and Git metadata.")

    folder = path if directory else path.parent
    repo = next((p for p in (folder, *folder.parents) if (p / ".git").exists()), None)
    if repo:
        # The encoder stages its new file beside the MP4. Check both paths
        # because a previously tracked file can live in an ignored directory.
        targets = [str(folder) + "/"]
        if not directory:
            targets.append(str(path))
        for target in targets:
            check = subprocess.run(["git", "check-ignore", "-q", "--", target], cwd=repo)
            if check.returncode:
                raise ValueError(f"Use a Git-ignored output directory such as {OUTPUT}, "
                                 "or choose a location outside the checkout.")
    return path
