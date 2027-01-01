#!/usr/bin/env python3
"""Offline performance suite. Run after the release benchmark and desktop builds."""

import argparse
from datetime import datetime, timezone
import json
from math import ceil, isfinite
import os
from pathlib import Path
import platform
import shutil
from statistics import median
import subprocess
import tempfile
from threading import Event, Thread


ROOT = Path(__file__).resolve().parents[1]
UI = ROOT / "apps" / "desktop"
BIN = (
    ROOT
    / "target"
    / "release"
    / "examples"
    / ("benchmark.exe" if os.name == "nt" else "benchmark")
)
TARGET_MS = dict(cold=5000, search=500, detail=350, graph=2000, bulk=90_000)
SAMPLES = dict(
    cold=20, search=100, detail=100, graph=100, bulk=20, create=20, migrate=20
)


def read(path):
    p = Path(path)
    return p.read_text().strip() if p.is_file() else None


def command(*args):
    return subprocess.check_output(args, cwd=ROOT, text=True).strip()


def environment():
    import psutil

    cpu = platform.processor()
    if platform.system() == "Darwin":
        cpu = command("sysctl", "-n", "machdep.cpu.brand_string")
    elif platform.system() == "Windows":
        cpu = command(
            "powershell.exe",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "(Get-CimInstance Win32_Processor | Select-Object -First 1).Name",
        )
    if info := read("/proc/cpuinfo"):
        cpu = next(
            (
                v.split(":", 1)[-1].strip()
                for v in info.splitlines()
                if v.startswith("model name")
            ),
            cpu,
        )
    browser = (
        os.getenv("CHROME_BIN")
        or shutil.which("chromium")
        or shutil.which("google-chrome")
    )
    return dict(
        platform=platform.platform(),
        cpu=cpu,
        machine=platform.machine(),
        host_logical_cpus=psutil.cpu_count(),
        host_ram=psutil.virtual_memory().total,
        cpu_max=read("/sys/fs/cgroup/cpu.max"),
        memory_max=read("/sys/fs/cgroup/memory.max"),
        rust=command("rustc", "--version"),
        node=command("node", "--version"),
        browser=command(browser, "--version")
        if browser and os.name != "nt"
        else "Playwright",
        commit=command("git", "rev-parse", "HEAD"),
        tracked_changes=bool(
            command("git", "status", "--porcelain", "--untracked-files=no")
        ),
        started=datetime.now(timezone.utc).isoformat(),
        sample_ms=50,
        psutil=psutil.__version__,
    )


def measure(cmd, output, cwd=ROOT):
    import psutil

    # RSS includes the Node test controller and child processes. Sums shared
    # pages for each process and is therefore conservative for Chromium.
    current = {"peak": 0}
    stop = Event()
    with subprocess.Popen(
        cmd, cwd=cwd, stdout=subprocess.PIPE, text=True, encoding="utf-8"
    ) as child:

        def memory():
            while not stop.is_set():
                try:
                    process = psutil.Process(child.pid)
                    rss = 0
                    for item in [process, *process.children(recursive=True)]:
                        try:
                            rss += item.memory_info().rss
                        except psutil.Error:
                            pass
                    current["peak"] = max(current["peak"], rss)
                except psutil.Error:
                    pass
                stop.wait(0.05)

        worker = Thread(target=memory, daemon=True)
        worker.start()
        try:
            for line in child.stdout:
                record = json.loads(line)
                assert record["scenario"] in SAMPLES
                try:
                    current["peak"] = max(
                        current["peak"], psutil.Process(child.pid).memory_info().rss
                    )
                except psutil.Error:
                    pass
                record["peak_tree_rss_bytes"] = current["peak"]
                current["peak"] = 0
                output.write(json.dumps(record, ensure_ascii=False) + "\n")
                output.flush()
                if record["iteration"] in (1, 10, 20) or record["iteration"] % 25 == 0:
                    print(
                        record["scenario"],
                        record["iteration"],
                        round(record["elapsed_ms"], 2),
                        "ms",
                        flush=True,
                    )
            if child.wait():
                raise RuntimeError("benchmark failed")
        finally:
            stop.set()
            worker.join()


def summary(records):
    result = {}
    for name, n in SAMPLES.items():
        rows = [r for r in records if r["scenario"] == name]
        assert [r["iteration"] for r in rows] == list(range(1, n + 1)), name
        parts = ["elapsed_ms"]
        if name == "bulk":
            assert all(r["events"] == 3000 and r["rows"] == 10000 for r in rows)
            parts.extend(["preview_ms", "projection_ms", "excluding_projection_ms"])
        for key in parts:
            times = sorted(r[key] for r in rows)
            target = TARGET_MS.get(name) if key == "elapsed_ms" else None
            p95 = times[ceil(n * 0.95) - 1]
            metric = max(times) if name == "bulk" else p95
            result[name if key == "elapsed_ms" else key] = dict(
                count=n,
                median_ms=round(median(times), 3),
                p95_ms=round(p95, 3),
                max_ms=round(max(times), 3),
                target_ms=target,
                max_rss_bytes=max(r["peak_tree_rss_bytes"] for r in rows),
                passed=metric <= target if target else None,
            )
    return result


def verify(path):
    """Recompute the recorded statistics from the complete offline sample set."""
    if path.is_dir():
        summary_path, raw_path = path / "summary.json", path / "raw.jsonl"
    else:
        summary_path, raw_path = path, path.with_suffix(".jsonl")
    meta = json.loads(summary_path.read_text(encoding="utf-8"))
    rows = [
        json.loads(line) for line in raw_path.read_text(encoding="utf-8").splitlines()
    ]
    check_samples(meta, rows)
    print(f"{meta['commit']} | {meta['platform']} | {len(rows)} samples verified.")
    failed = [k for k, r in meta["results"].items() if r["passed"] is False]
    if failed:
        raise SystemExit("Over target: " + ", ".join(failed))


def check_samples(meta, rows):
    fixture = meta["fixture"]
    assert fixture["seed"] == 764203 and fixture["online"] is False
    assert fixture["counts"] == dict(
        component=20000,
        edge=300000,
        event_view=20000,
        revision=100000,
        search=100000,
        task=3000,
    )
    assert fixture["graph"] == [120, 240]
    assert meta["tracked_changes"] is False
    assert len(rows) == sum(SAMPLES.values())
    assert all(
        isfinite(r["elapsed_ms"])
        and r["elapsed_ms"] > 0
        and r["peak_tree_rss_bytes"] > 0
        for r in rows
    )
    samples = {k: [r for r in rows if r["scenario"] == k] for k in SAMPLES}
    assert all(r["rows"] for r in samples["cold"])
    assert all(r["rows"] == 240 for r in samples["graph"])
    assert (
        len({r["input"] for r in samples["detail"] if r["rows"] == 1})
        == SAMPLES["detail"]
    )
    # The initial archives predate the browser-side trace. On newer runs all
    # 100 observations must account for the entire trusted pointer-to-paint span.
    if "detail_trace" in meta or any("timings" in r for r in samples["detail"]):
        assert meta.get("detail_trace") == "pointerdown-ipc-paint-v1"
        for row in samples["detail"]:
            times = row.get("timings", {})
            parts = ("before_ipc_ms", "ipc_ms", "after_ipc_ms")
            assert set(times) == {*parts, "pointer_to_paint_ms", "driver_click_ms"}
            assert all(isfinite(v) and v >= 0 for v in times.values())
            assert (
                abs(sum(times[k] for k in parts) - times["pointer_to_paint_ms"])
                <= 0.003
            )
            assert 0 < times["pointer_to_paint_ms"] <= row["elapsed_ms"] + 1
            assert 0 < times["driver_click_ms"] <= row["elapsed_ms"]
    for group, prefix in enumerate(("维护", "通告组", "Release notes ", "LAB-")):
        assert all(
            row["input"].startswith(prefix) and row["rows"] == (1 if group == 3 else 50)
            for row in samples["search"][group::4]
        )
    if "chromium_version" in meta:
        assert {r["browser"] for r in samples["cold"]} == {meta["chromium_version"]}
    assert all(
        0 < r["preview_ms"] <= r["excluding_projection_ms"] < r["elapsed_ms"]
        and abs(r["projection_ms"] + r["excluding_projection_ms"] - r["elapsed_ms"])
        < 1e-6
        for r in samples["bulk"]
    )
    assert summary(rows) == meta["results"], "statistics differ from raw data"


def run(fixture, out):
    meta = environment()
    if not fixture.exists():
        subprocess.run([BIN, "prepare", fixture], cwd=ROOT, check=True)
    meta["fixture"] = json.loads(command(BIN, "check", fixture))
    out.mkdir(mode=0o700, parents=True, exist_ok=False)
    raw = out / "raw.jsonl"
    with raw.open("x", encoding="utf-8") as data:
        measure(["node", "tests/performance.mjs", fixture], data, UI)
        measure([BIN, "setup", fixture], data)
        measure([BIN, "bulk", fixture], data)
    rows = [json.loads(line) for line in raw.read_text(encoding="utf-8").splitlines()]
    versions = {r["browser"] for r in rows if r["scenario"] == "cold"}
    assert len(versions) == 1
    meta["chromium_version"] = versions.pop()
    meta["detail_trace"] = "pointerdown-ipc-paint-v1"
    meta["results"] = summary(rows)
    check_samples(meta, rows)
    meta["finished"] = datetime.now(timezone.utc).isoformat()
    assert meta["fixture"] == json.loads(command(BIN, "check", fixture))
    summary_path = out / "summary.json"
    summary_path.write_text(
        json.dumps(meta, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )
    print(json.dumps(meta["results"], indent=2))
    if any(v["passed"] is False for v in meta["results"].values()):
        raise SystemExit("Target exceeded, inspect the recorded samples.")


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Run without -O")
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("output", type=Path)
    mode = cli.add_mutually_exclusive_group()
    mode.add_argument(
        "--verify",
        action="store_true",
        help="verify an existing run directory or archived JSON and adjacent JSONL, with no builds or network",
    )
    mode.add_argument(
        "--fixture",
        type=Path,
        help="generate once and reuse this synthetic test directory",
    )
    opts = cli.parse_args()
    if opts.verify:
        verify(opts.output.resolve())
    elif opts.fixture:
        run(opts.fixture.resolve(), opts.output.resolve())
    else:
        with tempfile.TemporaryDirectory() as temp:
            run(Path(temp).resolve() / "argus-load", opts.output.resolve())
