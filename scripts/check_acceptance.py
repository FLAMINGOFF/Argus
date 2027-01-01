"""Check the identity and referential integrity of the 72-case evidence index.

Does not decide whether any product test passed. With --history, a full Git
checkout is required and all indexed commit IDs must be ancestors of HEAD.
"""

import argparse
from collections import Counter
import csv
from datetime import datetime, timezone
from pathlib import Path
import re
import subprocess

ROOT = Path(__file__).resolve().parents[1]
ACCEPTANCE = ROOT / "acceptance"


def read(filename):
    with (ACCEPTANCE / filename).open(encoding="utf-8-sig", newline="") as handle:
        return list(csv.DictReader(handle, strict=True))


def require(condition, description):
    if not condition:
        raise ValueError(description)


def check(history=False):
    matrix, template, results = (
        read(f) for f in ("verification.csv", "results-template.csv", "results.csv")
    )
    require(len(matrix) == len(results) == len(template) == 72, "invalid row count")
    seen = set()
    paths = set()
    for spec, blank, item in zip(matrix, template, results, strict=True):
        case = spec["id"]
        require(list(blank) == list(item), f"{case} wrong columns")
        for field in ("id", "stage", "area"):
            require(
                spec[field] == blank[field] == item[field], f"{case} changed {field}"
            )
        require(case not in seen, f"{case} duplicate")
        seen.add(case)
        status = item["status"]
        require(
            status in {"PASS", "FAIL", "BLOCKED", "NOT_RUN"}, f"{case} unknown status"
        )
        for key, value in item.items():
            require(value is not None, f"{case} missing {key}")
            require(
                not value.lstrip().startswith(("=", "+", "-", "@")),
                f"{case} unsafe {key}",
            )
            if key != "blocker_or_failure":
                require(value.strip(), f"{case} empty {key}")
        reason = item["blocker_or_failure"].strip()
        require(bool(reason) == (status != "PASS"), f"{case} failure description")
        stamp = datetime.fromisoformat(item["checked_at"])
        require(
            stamp.tzinfo is not None and stamp <= datetime.now(timezone.utc),
            f"{case} invalid timestamp",
        )
        require(
            re.fullmatch("[0-9a-f]{40}", item["commit_sha"]), f"{case} invalid commit"
        )
        for name in item["evidence_path"].split("|"):
            relative = Path(name.strip())
            path = ROOT / relative
            require(
                not relative.is_absolute()
                and ".." not in relative.parts
                and path.resolve().is_relative_to(ROOT),
                f"{case} path leaves project",
            )
            require(
                not path.is_symlink() and path.is_file() and path.stat().st_size > 0,
                f"{case} missing {relative}",
            )
            paths.add(relative.as_posix())
    if history:
        for commit in sorted({entry["commit_sha"] for entry in results}):
            subprocess.run(
                ["git", "merge-base", "--is-ancestor", commit, "HEAD"],
                cwd=ROOT,
                check=True,
            )
        subprocess.run(
            ["git", "ls-files", "--error-unmatch", "--", *sorted(paths)],
            cwd=ROOT,
            stdout=subprocess.DEVNULL,
            check=True,
        )
    counts = dict(sorted(Counter(x["status"] for x in results).items()))
    print(
        f"Indexed {len(results)} checks and {len(paths)} evidence files. Recorded statuses {counts}."
    )


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--history", action="store_true")
    check(cli.parse_args().history)
