"""Make literal backend failure codes visible to users in either UI language."""

import json
from pathlib import Path
import re
import unittest


ROOT = Path(__file__).resolve().parents[1]


def unique_entries(pairs):
    labels = dict(pairs)
    if len(labels) != len(pairs):
        raise ValueError("Repeated failure label")
    return labels


class FailureMessages(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.messages = json.loads(
            (ROOT / "apps/desktop/src/failures.json").read_bytes(),
            object_pairs_hook=unique_entries,
        )

    def test_pairs_are_bilingual(self):
        for key, pair in self.messages.items():
            with self.subTest(code=key):
                self.assertRegex(key, r"^[a-z][a-z0-9_]{0,63}$")
                self.assertIsInstance(pair, list)
                self.assertEqual(len(pair), 2)
                self.assertRegex(pair[0], r"[\u4e00-\u9fff]")
                self.assertRegex(pair[1], r"[A-Za-z]")
                for language in pair:
                    self.assertEqual(language, language.strip())

    def test_literal_backend_failures_have_labels(self):
        constructors = re.compile(
            r"(?:\b(?:err|error_detail|conflict|fault)\(\s*(?:\d+,\s*)?"
            r'|\.issue\(\s*row,\s*|\bcode:\s*)"([a-z0-9_]+)"'
        )
        codes = set()
        for tree in (
            "crates/application/src",
            "apps/server/src",
            "apps/desktop/src-tauri/src",
        ):
            files = list((ROOT / tree).rglob("*.rs"))
            self.assertTrue(files, tree)
            for path in files:
                codes.update(constructors.findall(path.read_text(encoding="utf-8")))
        self.assertIn("invalid_component", codes)
        self.assertIn("access_denied", codes)
        self.assertEqual(codes - self.messages.keys(), set())
