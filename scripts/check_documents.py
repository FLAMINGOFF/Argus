#!/usr/bin/env python3
"""Read the three public exports independently of Argus.

Requires PyMuPDF, python-docx, markdown-it-py. Pass the output directory of
the documents example. Optional second argument is the LibreOffice-rendered PDF.
"""
from pathlib import Path
import re
import sys
import json
import zipfile
import fitz
from docx import Document
from markdown_it import MarkdownIt

folder = Path(sys.argv[1])
stem = folder / "Argus-2026-12"
model = json.loads((folder / "expected.json").read_text())
expected = [x["text"] for x in model["blocks"]]
links = [x["text"] for x in model["blocks"] if x["style"] == "link"]
assert (model["included"], model["excluded"]) == (9, 1)
assert len(links) == 9 and len(max(expected, key=len)) > 80
assert not any(s in "".join(expected) for s in ["NeverPublishMarker", "private-marker", "LOCAL-ONLY"])


def compact(text):
    return re.sub(r"\s+", "", text)


def verify_pdf(file, source):
    with fitz.open(file) as pdf:
        urls = set()
        parts = []
        assert len(pdf) >= 2 and not pdf.is_encrypted
        for page in pdf:
            urls.update(link.get("uri") for link in page.get_links())
            for word in page.get_text("words"):
                x0, y0, x1, y1, *_ = word
                assert x0 >= 15 and x1 < page.rect.width - 15 and y0 >= 8 and y1 < page.rect.height - 8, word
            parts.append(page.get_text(sort=True))
        actual = compact("".join(parts))
        assert "\ufffd" not in actual
        assert set(links) == urls, urls
        assert all(compact(t) in actual for t in expected), [s for s in expected if compact(s) not in actual]
        assert "NeverPublishMarker" not in actual
        print(source, len(pdf), "pages,", len(links), "active HTTPS links, all blocks, in bounds")


verify_pdf(stem.with_suffix(".pdf"), "PDF")
with zipfile.ZipFile(stem.with_suffix(".docx")) as z:
    assert z.testzip() is None and not any("vba" in path.lower() for path in z.namelist())
document = Document(stem.with_suffix(".docx"))
assert document.paragraphs[0].style.name == "Title"
assert [p.text for p in document.paragraphs] == expected
print("DOCX", len(document.paragraphs), "editable paragraphs")
tokens = MarkdownIt().parse(stem.with_suffix(".md").read_text())
blocks = ["".join(c.content for c in t.children if c.type == "text") for t in tokens if t.type == "inline"]
assert blocks == expected
print("Markdown", len(blocks), "blocks")
if len(sys.argv) > 2:
    verify_pdf(sys.argv[2], "DOCX rendered by LibreOffice")
