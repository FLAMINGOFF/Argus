"""Check that offline measurements cannot lose samples or soften a threshold."""

import contextlib
from copy import deepcopy
import io
import json
from pathlib import Path
import tempfile
import unittest

from scripts import performance


class Measurements(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        base = Path(__file__).parents[1] / "docs/evidence/performance/initial.json"
        cls.meta = json.loads(base.read_bytes())
        cls.rows = [
            json.loads(line)
            for line in base.with_suffix(".jsonl").read_bytes().splitlines()
        ]

    def test_archived_summary_is_reproducible_without_playwright(self):
        performance.check_samples(self.meta, self.rows)
        with self.assertRaises(AssertionError):
            performance.check_samples(self.meta, self.rows[:-1])
        edited = deepcopy(self.meta)
        edited["results"]["search"]["target_ms"] += 1
        with self.assertRaises(AssertionError):
            performance.check_samples(edited, self.rows)

    def test_wrong_search_mix_and_graph_size_are_rejected(self):
        for op, key, value in [
            ("search", "input", "other"),
            ("graph", "rows", 239),
            ("bulk", "rows", 9999),
            ("detail", "elapsed_ms", float("nan")),
            ("cold", "iteration", 2),
        ]:
            with self.subTest(scenario=op):
                changed = deepcopy(self.rows)
                next(row for row in changed if row["scenario"] == op)[key] = value
                with self.assertRaises(AssertionError):
                    performance.check_samples(self.meta, changed)

    def test_detail_timings_must_be_complete_and_consistent(self):
        changed = deepcopy(self.rows)
        meta = dict(self.meta, detail_trace="pointerdown-ipc-paint-v1")
        details = [r for r in changed if r["scenario"] == "detail"]
        for row in details:
            quarter = row["elapsed_ms"] / 4
            row["timings"] = dict(
                before_ipc_ms=quarter,
                ipc_ms=quarter,
                after_ipc_ms=quarter,
                pointer_to_paint_ms=3 * quarter,
                driver_click_ms=quarter,
            )
        performance.check_samples(meta, changed)
        details[0]["timings"]["ipc_ms"] += 1
        with self.assertRaises(AssertionError):
            performance.check_samples(meta, changed)
        del details[0]["timings"]
        with self.assertRaises(AssertionError):
            performance.check_samples(meta, changed)

    def test_one_slow_import_fails_even_if_the_median_and_p95_pass(self):
        changed = deepcopy(self.rows)
        batch = next(row for row in changed if row["scenario"] == "bulk")
        batch["elapsed_ms"] = performance.TARGET_MS["bulk"] + 1
        batch["excluding_projection_ms"] = batch["elapsed_ms"] - batch["projection_ms"]
        meta = dict(self.meta, results=performance.summary(changed))
        result = meta["results"]["bulk"]
        self.assertLess(result["p95_ms"], result["target_ms"])
        self.assertFalse(result["passed"])
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "summary.json").write_text(json.dumps(meta), encoding="utf-8")
            (root / "raw.jsonl").write_text(
                "\n".join(map(json.dumps, changed)), encoding="utf-8"
            )
            with (
                contextlib.redirect_stdout(io.StringIO()),
                self.assertRaisesRegex(SystemExit, "Over target: bulk"),
            ):
                performance.verify(root)
