#!/usr/bin/env python3
"""Build the embedded static SC font from the pinned google/fonts variable font.

Usage: python scripts/build_font.py /path/to/NotoSansSC[wght].ttf
Requires fonttools==4.61.1. Source: ofl/notosanssc, git blob
fb0637bafbcd804fe32152370a1225990745b4bc. See licenses/NotoSansSC-OFL.txt.
"""
import hashlib
from pathlib import Path
import sys
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont

original = Path(sys.argv[1])
if hashlib.sha256(original.read_bytes()).hexdigest() != "a3041811a78c361b1de50f953c805e0244951c21c5bd412f7232ef0d899af0da":
    raise SystemExit("Source checksum mismatch")
font = TTFont(original, recalcTimestamp=False)
instantiateVariableFont(font, {"wght": 400}, inplace=True)
font.recalcTimestamp = False
for key in ("GDEF", "GPOS", "GSUB", "BASE", "STAT", "vhea", "vmtx"):
    if key in font:
        del font[key]
for key, label in {
    1: "Argus Sans SC", 2: "Regular", 3: "2.004;Argus;ArgusSansSC-Regular",
    4: "Argus Sans SC Regular", 6: "ArgusSansSC-Regular",
}.items():
    font["name"].setName(label, key, 3, 1, 1033)
out = Path("crates/application/assets/NotoSansSC-Regular.ttf")
out.parent.mkdir(parents=True, exist_ok=True)
font.save(out)
print(hashlib.sha256(out.read_bytes()).hexdigest(), out)
