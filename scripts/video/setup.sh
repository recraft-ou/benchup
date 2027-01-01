#!/bin/sh
# Install local tools and voices in Git-ignored directories.
set -eu
cd "$(dirname "$0")"
python3 -m venv .venv
python=.venv/bin/python
"$python" -m pip install --no-cache-dir -r requirements.txt
ln -sf "$("$python" -c 'import imageio_ffmpeg; print(imageio_ffmpeg.get_ffmpeg_exe())')" .venv/bin/ffmpeg
PLAYWRIGHT_BROWSERS_PATH="$PWD/.venv/browsers" "$python" -m playwright install --only-shell chromium
"$python" - "${1:-}" <<'PY'
from pathlib import Path
from urllib.request import urlopen
import hashlib
import sys

base = "https://huggingface.co/rhasspy/piper-voices/resolve/main/fr/fr_FR/siwis/medium/"
Path("models").mkdir(exist_ok=True)
voices = {
    "fr_FR-siwis-medium.onnx": "b1d946fd68d0347155fa59bce0a018924abbef3c1561181db45ca463d83963ef",
    "fr_FR-siwis-medium.onnx.json": "3b3efdbcdcae930c40d8255527170ec5c87bf05e510b67f53d75fd028df40f43",
    "MODEL_CARD": "f75d76ec577b5e7a49a7462883d31ef65383022387818a9a0b75bdaf90b9010c",
}
if sys.argv[1:] == ["--english"]:
    base = "https://huggingface.co/rhasspy/piper-voices/resolve/main/en/en_US/lessac/medium/"
    voices = {
        "en_US-lessac-medium.onnx": "5efe09e69902187827af646e1a6e9d269dee769f9877d17b16b1b46eeaaf019f",
        "en_US-lessac-medium.onnx.json": "efe19c417bed055f2d69908248c6ba650fa135bc868b0e6abb3da181dab690a0",
        "MODEL_CARD": "ce49eb457742208166d399a40cdec2c7fa9db77960930031564ab56f12882645",
    }
for file, digest in voices.items():
    name = "en_US-lessac-medium.MODEL_CARD" if file == "MODEL_CARD" and sys.argv[1] == "--english" else file
    path = Path("models") / name
    if path.exists() and hashlib.sha256(path.read_bytes()).hexdigest() == digest:
        continue
    print("Downloading", file)
    with urlopen(base + file, timeout=90) as response:
        data = response.read()
    if hashlib.sha256(data).hexdigest() != digest:
        raise RuntimeError(f"Unexpected checksum for {file}")
    path.write_bytes(data)
PY
