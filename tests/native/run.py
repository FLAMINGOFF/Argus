"""Run inside the isolated test image. The working volume has only the test inputs."""

import json
import os
from pathlib import Path
import sys

sys.path.append("/app/scripts")
import verify_package as verify

local = Path("/app/原生 验收")
assert set(os.listdir("/sys/class/net")) == {"lo"}
report = dict(
    bundle="linux",
    network="none",
    sha256=verify.sha(local),
    bytes=local.stat().st_size,
    webkit=verify.text("dpkg-query", "-W", "-f=${Version}", "libwebkit2gtk-4.1-0"),
)
database = verify.exercise(local, report)
print(json.dumps(report))
