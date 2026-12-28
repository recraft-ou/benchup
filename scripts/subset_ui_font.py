#!/usr/bin/env python3
"""Regenerate the bundled Inter and Roboto fonts with FontTools 4.59.0.

Inter is the interface font. Pass `InterVariable.ttf` from the official 4.1
release (https://github.com/rsms/inter/releases/tag/v4.1):

    python3 scripts/subset_ui_font.py --inter InterVariable.ttf

The output keeps the weight axis from 400 to 600 and pins the optical size to
text. The default digits are the tabular ones, so numeric columns line up
without asking the text shaper for a font feature.

Roboto is used by PDF exports and as the interface fallback for Greek and
Cyrillic. Pass the upstream variable font to pin it to its default instance,
which is the only one the exports draw:

    python3 scripts/subset_ui_font.py --roboto 'Roboto[wdth,wght].ttf'
"""

import argparse
import json
from io import BytesIO
from pathlib import Path

from fontTools import subset
from fontTools.ttLib import TTFont
from fontTools.varLib import instancer

from subset_cjk_font import message_text

ASSETS = Path(__file__).resolve().parents[1] / "assets"

# Every range is intersected with the characters that Inter draws.
UNICODES = [
    *range(0x0020, 0x007F),  # Basic Latin
    *range(0x00A0, 0x0250),  # Latin-1, Latin Extended-A and Latin Extended-B
    *range(0x02B0, 0x02E0),  # Modifier letters
    *range(0x0300, 0x0329),  # Combining marks, including decomposed Vietnamese
    *range(0x1E00, 0x1F00),  # Latin Extended Additional, including Vietnamese
    *range(0x2000, 0x2070),  # Punctuation
    *range(0x2070, 0x20A0),  # Superscripts and subscripts
    *range(0x20A0, 0x20C1),  # Currency
    0x2113, 0x2116, 0x2122, 0x2126,  # ℓ № ™ Ω
    *range(0x2150, 0x215F),  # Fractions
    *range(0x2190, 0x219A), 0x21A9, 0x21AA, 0x21B5, 0x21BA, 0x21BB,  # Arrows
    0x21E4, 0x21E5, 0x21E7, 0x21EA,  # Tab, Shift and Caps Lock
    *range(0x2200, 0x2300),  # Mathematical operators
    0x2303, 0x2318, 0x2325, 0x2326, 0x232B, 0x238B, 0x23CE,  # Shortcut keys
    0x25A0, 0x25A1, 0x25B2, 0x25B6, 0x25BC, 0x25C0, 0x25CB, 0x25CF,  # Shapes
    0x2605, 0x2606, 0x26A0, 0x2713, 0x2717,  # Stars, warning, check and cross
]


def options():
    value = subset.Options()
    # Leave out contextual alternates, which turn "->" into an arrow and the x
    # in "10x20" into a multiplication sign. Text must show what was typed.
    value.layout_features = ["ccmp", "locl", "kern", "mark", "mkmk"]
    value.hinting = False
    value.notdef_outline = True
    value.name_IDs = [0, 1, 2, 3, 4, 5, 6, 13, 14, 25]
    return value


def instantiate(font, limits):
    # The subsetter needs the glyph tables that a save fills in again.
    buffer = BytesIO()
    instancer.instantiateVariableFont(font, limits).save(buffer)
    buffer.seek(0)
    return TTFont(buffer, recalcTimestamp=False)


def make_digits_tabular(font):
    tabular = {}
    gsub = font["GSUB"].table
    for record in gsub.FeatureList.FeatureRecord:
        if record.FeatureTag == "tnum":
            for index in record.Feature.LookupListIndex:
                for table in gsub.LookupList.Lookup[index].SubTable:
                    tabular.update(getattr(table, "ExtSubTable", table).mapping)
    for table in font["cmap"].tables:
        if table.isUnicode() and hasattr(table, "cmap"):
            for digit in range(ord("0"), ord("9") + 1):
                # Subtables can share one mapping, so a digit may already be done.
                glyph = table.cmap[digit]
                table.cmap[digit] = tabular.get(glyph, glyph)


def build_inter(source):
    glyphs = set(UNICODES)
    for catalog in (ASSETS / "i18n").glob("*.json"):
        for text in message_text(json.loads(catalog.read_text(encoding="utf-8"))):
            glyphs.update(map(ord, text))
    with TTFont(source, recalcTimestamp=False) as font:
        font = instantiate(font, {"opsz": 14, "wght": (400, 400, 600)})
        make_digits_tabular(font)
        subsetter = subset.Subsetter(options())
        subsetter.populate(unicodes=glyphs)
        subsetter.subset(font)
        font.save(ASSETS / "fonts" / "Inter-UI.ttf")


def build_roboto(source):
    with TTFont(source, recalcTimestamp=False) as font:
        font = instantiate(font, {"wght": 400, "wdth": 100})
        subsetter = subset.Subsetter(options())
        subsetter.populate(unicodes=font.getBestCmap())
        subsetter.subset(font)
        font.save(ASSETS / "fonts" / "Roboto-Regular.ttf")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--inter", type=Path)
    parser.add_argument("--roboto", type=Path)
    arguments = parser.parse_args()
    if arguments.inter:
        build_inter(arguments.inter)
    if arguments.roboto:
        build_roboto(arguments.roboto)


if __name__ == "__main__":
    main()
