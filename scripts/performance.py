#!/usr/bin/env python3
"""Offline performance suite. Run after the release benchmark and desktop builds."""

import argparse
from datetime import datetime, timezone
import json
from math import ceil
import os
from pathlib import Path
import platform
import shutil
from statistics import median
import subprocess
import tempfile
from threading import Event, Thread

import psutil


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
    meta["results"] = summary(rows)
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
    cli.add_argument(
        "--fixture",
        type=Path,
        help="generate once and reuse this synthetic test directory",
    )
    opts = cli.parse_args()
    if opts.fixture:
        run(opts.fixture.resolve(), opts.output.resolve())
    else:
        with tempfile.TemporaryDirectory() as temp:
            run(Path(temp).resolve() / "argus-load", opts.output.resolve())
