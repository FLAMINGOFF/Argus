#!/usr/bin/env python3
"""Generate independent, file-based PostgreSQL passwords, once per deployment."""
import argparse
import os
from pathlib import Path
import base64

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("directory", type=Path)
path = parser.parse_args().directory.absolute()
if any(p.is_symlink() for p in [path, *path.parents]):
    parser.error("choose a private directory without symbolic links")
path.mkdir(mode=0o700, parents=True, exist_ok=False)
os.chmod(path,0o700)
for name in ("pg_owner", "pg_app"):
    target = path / name
    with target.open("x") as handle:
        handle.write(base64.urlsafe_b64encode(os.urandom(48)).decode("ascii") + "\n")
    # Compose bind mounts these into two non-root containers. The containing
    # directory remains 0700. No host account outside its owner can traverse it.
    target.chmod(0o444)
print("Two fresh secrets created. Back them up outside version control.")
