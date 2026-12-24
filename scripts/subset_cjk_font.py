#!/usr/bin/env python3
"""Regenerate the browser's CJK UI font with FontTools 4.59.0."""

import json
from pathlib import Path

from fontTools import subset
from fontTools.ttLib import TTFont


def message_text(value):
    if isinstance(value, str):
        yield value
    elif isinstance(value, dict):
        for item in value.values():
            yield from message_text(item)


def main():
    assets = Path(__file__).resolve().parents[1] / "assets"
    glyphs = set(range(32, 127))
    for catalog in sorted((assets / "i18n").glob("*.json")):
        for text in message_text(json.loads(catalog.read_text(encoding="utf-8"))):
            glyphs.update(map(ord, text))

    fonts = assets / "fonts"
    with TTFont(fonts / "NotoSansSC-Regular.otf", recalcTimestamp=False) as font:
        subsetter = subset.Subsetter()
        subsetter.populate(unicodes=glyphs)
        subsetter.subset(font)
        font.save(fonts / "NotoSansSC-UI.otf")


if __name__ == "__main__":
    main()
