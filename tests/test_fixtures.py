"""Validate the synthetic evidence, independently of the product under test."""

import json
import unittest
from datetime import datetime
from pathlib import Path

from jsonschema import Draft202012Validator, FormatChecker


ROOT = Path(__file__).resolve().parents[1]


def read(name):
    return json.loads((ROOT / name).read_bytes())


def observed(events, cutoff):
    as_of = datetime.fromisoformat(cutoff)

    def timestamp(event):
        return datetime.fromisoformat(event["observed_at"])

    return sorted((e for e in events if timestamp(e) <= as_of), key=timestamp)


class EvidenceFixtures(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.case = read("fixtures/sc-042.json")
        cls.brief = read("fixtures/ai-brief.json")

    def test_schemas(self):
        for name, sample in [("sc-042", self.case), ("ai-brief", self.brief)]:
            with self.subTest(schema=name):
                schema = read(f"contracts/{name}.schema.json")
                Draft202012Validator.check_schema(schema)
                Draft202012Validator(schema, format_checker=FormatChecker()).validate(
                    sample
                )

    def test_replay_checkpoints(self):
        events = self.case["events"]
        checkpoints = self.case["checkpoints"]
        fork = self.case["missing_version_case"]
        self.assertEqual([p["id"] for p in checkpoints], ["C1", "C2", "C3", "C4"])
        self.assertEqual(fork["fork_after"], "C3")
        self.assertEqual(fork["checkpoint"]["id"], "M1")
        ids = [e["evidence_id"] for e in [*events, fork["event"]]]
        self.assertEqual(len(ids), len(set(ids)))
        self.assertEqual(len(ids), 8)

        branch = observed(events, checkpoints[2]["as_of"]) + [fork["event"]]
        states = {
            "C1": "unaffected",
            "C2": "unaffected",
            "C3": "reopened",
            "C4": "verified",
            "M1": "needs_review",
        }
        for point in [*checkpoints, fork["checkpoint"]]:
            key = point["id"]
            with self.subTest(checkpoint=key):
                pool = branch if key == "M1" else events
                known = observed(pool, point["as_of"])
                advisories = [e for e in known if e["kind"] == "advisory"]
                inventories = [e for e in known if e["kind"] == "inventory"]
                reprints = [e for e in known if e["kind"] == "reprint"]
                self.assertEqual(len(advisories), point["official_revisions"])
                self.assertEqual(len(reprints), point["reprint_count"])
                for copy in reprints:
                    self.assertEqual(copy["cites"], "adv-v1")
                self.assertEqual(point["event_count"], 1)
                self.assertEqual(point["independent_origins"], 1)
                self.assertEqual(point["advisory_ref"], advisories[-1]["evidence_id"])
                self.assertEqual(point["inventory_ref"], inventories[-1]["evidence_id"])
                for platform in ("macos", "windows"):
                    self.assertEqual(
                        point[platform]["installed"],
                        inventories[-1]["versions"][platform],
                    )
                    self.assertEqual(
                        point[platform]["fixed"], advisories[-1]["fixed"][platform]
                    )
                self.assertEqual(point["macos"]["state"], states[key])
                self.assertEqual(point["windows"]["state"], "unaffected")
                self.assertEqual(
                    point["new_upgrade_alerts"], ["macos"] if key == "C3" else []
                )

    def test_brief_uses_only_known_public_advisories(self):
        self.assertEqual(self.brief["as_of"], self.case["checkpoints"][2]["as_of"])
        self.assertEqual(self.brief["advisory_id"], self.case["advisory_id"])
        self.assertTrue(self.brief["claims"])
        allowed = {
            e["evidence_id"]
            for e in observed(self.case["events"], self.brief["as_of"])
            if e["kind"] == "advisory"
        }
        self.assertEqual(allowed, {"adv-v1", "adv-v2"})
        for claim in self.brief["claims"]:
            refs = claim["evidence_refs"]
            self.assertTrue(claim["text"].strip())
            self.assertTrue(refs)
            self.assertEqual(len(refs), len(set(refs)))
            self.assertLessEqual(set(refs), allowed)
            if claim["kind"] == "change":
                self.assertEqual(set(refs), allowed)
