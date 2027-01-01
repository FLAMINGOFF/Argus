"""Verify pinned inputs and the 72-case evidence index.

Does not decide whether any product test passed. With --history, a full Git
checkout is required and all indexed commit IDs must be ancestors of HEAD.
"""

import argparse
import csv
import hashlib
from collections import Counter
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


def check_inputs():
    """Paths in the manifest are relative to the repository root."""
    seen = set()
    for line in (ACCEPTANCE / "SHA256SUMS").read_text(encoding="utf-8").splitlines():
        digest, name = line.split("  ", 1)
        path = ROOT / name
        require(
            not Path(name).anchor
            and path.is_relative_to(ROOT)
            and path.resolve() == path
            and path.is_file(),
            f"invalid reference path {name}",
        )
        require(path not in seen, f"duplicate reference {name}")
        require(
            hashlib.sha256(path.read_bytes()).hexdigest() == digest, f"changed {name}"
        )
        seen.add(path)
    require(len(seen) == 10, "incomplete reference manifest")
    print(f"Verified {len(seen)} reference checksums.")


def check(history=False):
    check_inputs()
    matrix, template, results = (
        read(f) for f in ("verification.csv", "results-template.csv", "results.csv")
    )
    ids = [f"V{v}-{i:02d}" for v in range(8) for i in range(1, 10)]
    require([row["id"] for row in matrix] == ids, "invalid case IDs or order")
    columns = "id stage area preconditions action expected evidence".split()
    paths = set()
    for spec, blank, item in zip(matrix, template, results, strict=True):
        case = spec["id"]
        require(list(spec) == columns, f"{case} wrong specification columns")
        require(all(v and v.strip() for v in spec.values()), f"{case} empty criterion")
        require(spec["stage"] == case.split("-")[0], f"{case} wrong stage")
        require(list(blank) == list(item), f"{case} wrong columns")
        require(blank["status"] == "NOT_RUN", f"{case} nonblank template status")
        for field in ("id", "stage", "area"):
            require(
                spec[field] == blank[field] == item[field], f"{case} changed {field}"
            )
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
