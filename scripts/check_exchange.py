#!/usr/bin/env python3
"""Verify synthetic exports only. The optional second path is a GitHub
zipball of the pinned upstream TraceGraph revision. It is used read-only.
Requires PyMuPDF, stix2 and stix2-patterns.
"""
import hashlib
import json
import re
from pathlib import Path
import sys
import zipfile
from datetime import datetime

from stix2 import parse
from stix2patterns.validator import run_validator
import fitz

REV = "f725e109be8c495e07106d6be4bcc11f2e386a4c"
folder = Path(sys.argv[1])
dest = next(folder.glob("Argus-Trace-*"))
manifest = json.loads((dest / "manifest.json").read_bytes())
for name, digest in manifest["files"].items():
    assert Path(name).name == name
    assert hashlib.sha256((dest / name).read_bytes()).hexdigest() == digest
raw = (dest / "indicators.json").read_bytes()
assert len(raw) == manifest["bytes"] <= 512 * 1024
data = json.loads(raw)
stix = parse(raw.decode(), version="2.1")
assert len(stix.objects) == 2
assert {r["reason"] for r in manifest["records"]} == {
    "included", "advisory_only", "unsupported_pattern", "withdrawn", "unverified"
}
keys = {"file:name": "file", "file:hashes.'SHA-256'": "sha256"}
expected = []
for obj in data["objects"]:
    assert not run_validator(obj["pattern"], "2.1")
    match = re.fullmatch(r"\[(file:name|file:hashes\.'SHA-256') = '([^'\\\n\r]+)'\]", obj["pattern"])
    kind = keys[match[1]]
    value = match[2]
    if kind == "sha256":
        assert value == hashlib.sha256(b"Argus offline fixture.\n").hexdigest()
    src, local = obj["external_references"]
    assert src["external_id"] in obj["name"] and src["url"].endswith(src["external_id"].lower())
    assert len(local["external_id"]) == 32
    assert local["external_id"] in (dest / "summary.txt").read_text()
    start, end = [int(datetime.fromisoformat(obj[key]).timestamp()*1_000_000)
                  for key in ("valid_from", "valid_until")]
    assert start < end
    expected.append((kind, value, start, end, obj["name"]))
print("STIX 2.1 and restricted reader: 2 indicators with provenance and periods, 4 explicit exclusions")
if len(sys.argv) > 2:
    source = Path(sys.argv[2]).resolve()
    with zipfile.ZipFile(source) as archive:
        assert archive.comment.decode() == REV
        prefix = archive.namelist()[0]
        assert prefix == "FLAMINGOFF-TraceGraph-f725e10/"
    sys.dont_write_bytecode = True
    sys.path.insert(0, str(source)+"/"+prefix.rstrip("/"))
    import tracegraph
    from tracegraph import operations
    assert str(source) in operations.__file__
    assert tracegraph.__version__ == "7.0.0"
    rows = operations.parse(data, "stix")
    assert [(r["kind"], r["value"], r["start"], r["end"], r["title"]) for r in rows] == expected
    print("TraceGraph", tracegraph.__version__, REV, "operations.parse: imported", len(rows), "failed 0")
    for obj, row in zip(data["objects"], rows):
        print(row["title"], row["kind"], obj["external_references"][0]["url"])
else:
    print("TraceGraph upstream reader not run")
cards = list((folder / "Aether").glob("*.pdf"))
assert len(cards) == 1
pdf = cards[0]
index = json.loads(pdf.with_suffix(".json").read_bytes())
assert hashlib.sha256(pdf.read_bytes()).hexdigest() == index["card_sha256"]
with fitz.open(pdf) as pages:
    full = "".join(page.get_text(sort=True) for page in pages)
    assert index["title"] in full and all(s in full for s in index["authors"])
    assert index["pages"] == [{"physical": 1, "printed": "101"}, {"physical": 2, "printed": "102"}]
    assert all(f"印刷页 {p}" in full for p in ["101", "102"])
    print("Aether folder contract: 1 PDF,", len(pages), "pages, 1 sidecar, 8 locators. No PDFKit runtime used.")
    assert len(index["passages"]) == 8
