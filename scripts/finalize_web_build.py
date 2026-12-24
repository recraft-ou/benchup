#!/usr/bin/env python3
"""Update Trunk's download total and report the finished WASM sizes."""

import argparse
from pathlib import Path
import re
import zlib


# Trunk 0.22.0 emits the wasm-bindgen size into this call before running wasm-opt.
INITIALIZER = re.compile(
    r"__trunkInitializer\(init,\s*['\"](?:\./)?"
    r"(?P<file>benchup-app-[\w-]+_bg\.wasm)['\"],\s*"
    r"(?P<size>\d+)(?=,\s*initializer\(\))"
)


def finalize(dist: Path) -> Path:
    index = dist / "index.html"
    html = index.read_text(encoding="utf-8")
    matches = list(INITIALIZER.finditer(html))
    if len(matches) != 1:
        raise ValueError(f"Expected one BenchUp WASM initializer in {index}")
    match = matches[0]
    wasm = dist / match["file"]
    size = str(wasm.stat().st_size)
    if match["size"] != size:
        start, end = match.span("size")
        index.write_text(html[:start] + size + html[end:], encoding="utf-8")
    return wasm


def gzip_size(path: Path) -> int:
    compressor = zlib.compressobj(level=6, wbits=31)
    with path.open("rb") as source:
        size = sum(
            len(compressor.compress(chunk))
            for chunk in iter(lambda: source.read(1024 * 1024), b"")
        )
    return size + len(compressor.flush())


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("dist", type=Path)
    parser.add_argument("--label", default="Release")
    parser.add_argument("--row", action="store_true", help="Print only the size row")
    args = parser.parse_args()
    artifact = finalize(args.dist)
    if not args.row:
        print("| WebAssembly build | Decoded bytes | Gzip bytes |")
        print("| --- | ---: | ---: |")
    print(f"| {args.label} | {artifact.stat().st_size:,} | {gzip_size(artifact):,} |")
