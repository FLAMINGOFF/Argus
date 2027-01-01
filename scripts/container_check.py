#!/usr/bin/env python3
"""Run release Tauri in a disposable, read-only Debian container without network access."""

from datetime import datetime, timezone
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
IMAGE = "argus-check:trixie"
docker = sys.argv[1:] or ["docker"]
if not __debug__:
    raise SystemExit("Assertions required")


def command(*args):
    return subprocess.check_output(args, cwd=ROOT, text=True).strip()


subprocess.run([*docker, "build", "-t", IMAGE, "tests/native"], cwd=ROOT, check=True)
with tempfile.TemporaryDirectory() as tmp:
    # Bind a dedicated, non-secret staging directory, never the source repository.
    folder = Path(tmp) / "test"
    folder.mkdir()
    folder.chmod(0o755)
    for source, dest in [
        ("target/release/argus-desktop", "原生 验收"),
        (
            "apps/desktop/src-tauri/tauri.conf.json",
            "apps/desktop/src-tauri/tauri.conf.json",
        ),
        ("scripts/verify_package.py", "scripts/verify_package.py"),
        ("tests/native/run.py", "run.py"),
    ]:
        path = folder / dest
        path.parent.mkdir(parents=True, exist_ok=True)
        for item in path.relative_to(folder).parents:
            (folder / item).chmod(0o755)
        shutil.copyfile(ROOT / source, path)
        path.chmod(0o755 if dest == "原生 验收" else 0o644)
    result = command(
        *docker,
        "run",
        "--rm",
        "--read-only",
        "--network",
        "none",
        "--cap-drop=ALL",
        "--security-opt",
        "no-new-privileges",
        "--tmpfs",
        "/tmp:size=512m,mode=1777",
        "--shm-size=256m",
        "--mount",
        f"type=bind,src={folder},dst=/app,ro",
        IMAGE,
        "sh",
        "-ec",
        "mkdir -m 700 /tmp/check && export XDG_RUNTIME_DIR=/tmp/check && "
        "timeout 150s xvfb-run -a -s '-screen 0 1600x1024x24' dbus-run-session -- python3 -B /app/run.py",
    )
    info = json.loads(result.splitlines()[-1])
    info.update(
        timestamp=datetime.now(timezone.utc).isoformat(),
        commit=command("git", "rev-parse", "HEAD"),
        image=command(*docker, "image", "inspect", IMAGE, "--format", "{{.Id}}"),
        tracked_changes=bool(
            command("git", "status", "--porcelain", "--untracked-files=no")
        ),
        rust=command("rustc", "--version"),
        node=command("node", "--version"),
        installation="Linux executable self-check only",
    )
    output = ROOT / "artifacts" / "native-linux-container.json"
    output.parent.mkdir(exist_ok=True)
    output.write_text(json.dumps(info, indent=2) + "\n", encoding="utf-8")
    print(output.read_text(encoding="utf-8"))
