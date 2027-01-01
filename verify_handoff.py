"""Validate only the original Argus handoff files. No network calls or product code."""
import csv
import hashlib
import json
from datetime import datetime
from pathlib import Path

from jsonschema import Draft202012Validator, FormatChecker

ROOT = Path(__file__).resolve().parent


def check(ok, message):
    if not ok:
        raise ValueError(message)


def read_json(name):
    return json.loads((ROOT / name).read_text(encoding="utf-8"))


def read_csv(name):
    with (ROOT / "acceptance" / name).open(encoding="utf-8-sig", newline="") as fh:
        return list(csv.DictReader(fh))


def validate_manifest():
    seen = set()
    for row in (ROOT / "SHA256SUMS").read_text(encoding="utf-8").splitlines():
        checksum, name = row.split("  ", 1)
        target = (ROOT / name).resolve()
        check(target.is_relative_to(ROOT) and target.is_file(), "Unexpected path")
        check(target not in seen, "Repeated manifest path")
        seen.add(target)
        check(hashlib.sha256(target.read_bytes()).hexdigest() == checksum, "Changed: " + name)
    return len(seen)


def validate_criteria():
    tests = read_csv("verification.csv")
    results = read_csv("results-template.csv")
    ids = [f"V{v}-{i:02d}" for v in range(8) for i in range(1, 10)]
    check([r["id"] for r in tests] == ids == [r["id"] for r in results], "Case IDs")
    for case, report in zip(tests, results):
        check(set(case) == set("id stage area preconditions action expected evidence".split()), "Columns")
        check(all(v and v.strip() for v in case.values()), case["id"] + " empty field")
        check(case["stage"] == case["id"].split("-")[0] == report["stage"], "Stage")
        check(case["area"] == report["area"] and report["status"] == "NOT_RUN", "Baseline status")
    return len(ids)


def validate_fixtures():
    data = {}
    for name in ["sc-042", "ai-brief"]:
        schema = read_json("contracts/" + name + ".schema.json")
        data[name] = read_json("fixtures/" + name + ".json")
        Draft202012Validator.check_schema(schema)
        Draft202012Validator(schema, format_checker=FormatChecker()).validate(data[name])
    case, brief = data["sc-042"], data["ai-brief"]
    times = datetime.fromisoformat
    events = case["events"]
    checkpoints = case["checkpoints"]
    fork = case["missing_version_case"]
    check([p["id"] for p in checkpoints] == ["C1", "C2", "C3", "C4"], "Order")
    check(fork["fork_after"] == "C3", "Fork")
    cut = times(checkpoints[2]["as_of"])
    branch = [e for e in events if times(e["observed_at"]) <= cut] + [fork["event"]]
    check(len({e["evidence_id"] for e in events + [fork["event"]]}) == 8, "Unique evidence")
    expected = ["unaffected", "unaffected", "reopened", "verified", "needs_review"]
    for i, cp in enumerate(checkpoints + [fork["checkpoint"]]):
        pool = branch if i == 4 else events
        known = [e for e in pool if times(e["observed_at"]) <= times(cp["as_of"])]
        by_id = {e["evidence_id"]: e for e in known}
        adv = by_id[cp["advisory_ref"]]
        inv = by_id[cp["inventory_ref"]]
        for field, kind in [("official_revisions", "advisory"), ("reprint_count", "reprint")]:
            check(sum(e["kind"] == kind for e in known) == cp[field], cp["id"] + " count")
        check(all(e.get("cites") == "adv-v1" for e in known if e["kind"] == "reprint"), "Origin")
        check(cp["event_count"] == cp["independent_origins"] == 1, "Deduplication")
        for platform in ["macos", "windows"]:
            check(cp[platform]["installed"] == inv["versions"][platform], "Installed")
            check(cp[platform]["fixed"] == adv["fixed"][platform], "Required")
        check(cp["macos"]["state"] == expected[i], "macOS projection")
        check(cp["windows"]["state"] == "unaffected", "Windows projection")
        check(cp["new_upgrade_alerts"] == (["macos"] if i == 2 else []), "Notifications")
    check(brief["as_of"] == checkpoints[2]["as_of"], "Brief timestamp")
    check(brief["advisory_id"] == case["advisory_id"] and brief["claims"], "Brief scope")
    allowed = {e["evidence_id"] for e in events if e["kind"] == "advisory" and times(e["observed_at"]) <= cut}
    for item in brief["claims"]:
        refs = item["evidence_refs"]
        check(item["text"].strip() and refs and len(set(refs)) == len(refs), "Empty claim")
        check(set(refs) <= allowed, "Disallowed or unknown reference")
        if item["kind"] == "change":
            check(set(refs) == {"adv-v1", "adv-v2"}, "Change requires both revisions")


if __name__ == "__main__":
    count = validate_manifest()
    cases = validate_criteria()
    validate_fixtures()
    print(f"OK: {count} checksums, {cases} acceptance rows, 2 schemas, 5 replay checkpoints.")
    print("Materials only. No application, API, installer, or GitHub verification was performed.")

