#!/usr/bin/env python3
"""Package the tested Linux amd64 service image with its exact build inputs.

Use a trusted local 'docker image save argus-team:<version> | gzip -n' archive.
This checks Docker blob identities and Git content. It cannot attest that an
unknown image came from those sources. Verify its ID in the build log first.
"""

import argparse
from datetime import datetime, timezone
from hashlib import sha256
import json
from pathlib import Path
import subprocess
import tarfile
import tomllib
import zipfile

ROOT = Path(__file__).resolve().parents[1]


def git(*args):
    return subprocess.check_output(["git", "--no-replace-objects", *args], cwd=ROOT)


def verify(image, tag, image_id):
    with tarfile.open(image, "r:gz") as archive:
        assert len(set(archive.getnames())) == len(archive.getnames())
        (manifest,) = json.load(archive.extractfile("manifest.json"))
        assert manifest["RepoTags"] == [tag]
        raw = archive.extractfile(manifest["Config"]).read()
        digest = sha256(raw).hexdigest()
        assert image_id == "sha256:" + digest
        cfg = json.loads(raw)
        assert (cfg["os"], cfg["architecture"]) == ("linux", "amd64")
        assert cfg["config"]["User"] == "10001:10001"
        assert cfg["config"]["Entrypoint"] == ["argus-server"]
        assert all(v.startswith("PATH=") for v in cfg["config"]["Env"])
        for name, expected in zip(
            manifest["Layers"], cfg["rootfs"]["diff_ids"], strict=True
        ):
            with archive.extractfile(name) as layer:
                h = sha256()
                while chunk := layer.read(1024 * 1024):
                    h.update(chunk)
            assert expected == "sha256:" + h.hexdigest()
        return len(manifest["Layers"])


def package(args):
    commit = git("rev-parse", "--verify", args.commit + "^{commit}").decode().strip()
    print("Build commit", commit)
    stamp = int(git("show", "-s", "--format=%ct", commit))
    timestamp = datetime.fromtimestamp(stamp, timezone.utc).timetuple()[:6]

    def blob(path):
        return git("show", commit + ":" + path)

    version = tomllib.loads(blob("Cargo.toml").decode())["workspace"]["package"][
        "version"
    ]
    tag = "argus-team:" + version
    layers = verify(args.image, tag, args.image_id)
    print("Verified", tag, args.image_id, layers, "layers")
    manifest = blob(".dockerignore").decode().splitlines()
    assert manifest[0] == "**" and all(line.startswith("!") for line in manifest[1:])
    # Only the tracked, positive entries required for the Docker build,
    # deployment tools and the API contract. Never include a private directory.
    paths = {
        ".dockerignore",
        "rust-toolchain.toml",
        "contracts/team-v1.openapi.yaml",
        "deploy/Caddyfile",
        "deploy/Dockerfile",
        "deploy/README.md",
        "deploy/compose.yaml",
        "deploy/database.py",
        "deploy/init-db.sh",
        "deploy/init_secrets.py",
        "deploy/team.env.example",
    }
    for line in manifest[1:]:
        pattern = line[1:]
        if "*" in pattern:
            directory, extension = pattern.split("*")
            assert directory.endswith("/") and extension in (".rs", ".sql")
            matches = (
                git("ls-tree", "--name-only", commit, "--", directory)
                .decode()
                .splitlines()
            )
            matches = [p for p in matches if p.endswith(extension)]
            assert matches, pattern
            paths.update(matches)
        else:
            paths.add(pattern)
    data = {path: blob(path) for path in sorted(paths)}
    data["argus-team-" + version + "-linux-amd64.tar.gz"] = args.image.read_bytes()
    data["BUILD.txt"] = (
        f"Argus Team {version} | linux/amd64\n"
        f"Git {commit}\nImage {tag} {args.image_id}\n"
        "Read deploy/README.md before installation. PostgreSQL and Caddy are separate images.\n"
        "Verify this ZIP against the separately supplied release checksum first.\n"
    ).encode()
    data["SHA256SUMS"] = "".join(
        f"{sha256(value).hexdigest()}  {name}\n" for name, value in sorted(data.items())
    ).encode()
    with zipfile.ZipFile(args.output, "x") as archive:
        for name, payload in sorted(data.items()):
            info = zipfile.ZipInfo(name, timestamp)
            info.create_system = 3
            info.external_attr = 0o100644 << 16
            info.compress_type = (
                zipfile.ZIP_STORED if name.endswith(".gz") else zipfile.ZIP_DEFLATED
            )
            archive.writestr(info, payload)
    with zipfile.ZipFile(args.output) as check:
        assert check.testzip() is None
        assert sorted(check.namelist()) == sorted(data)
        assert all(check.read(p) == data[p] for p in data)
    print("Verified", len(data), "deployment files")
    print(
        sha256(args.output.read_bytes()).hexdigest(),
        args.output.name,
        args.output.stat().st_size,
    )


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Assertions required")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("commit", help="full source commit of the tested image")
    parser.add_argument("image_id", help="sha256 ID from docker image inspect")
    parser.add_argument("image", type=Path)
    parser.add_argument("output", type=Path, help="new ZIP path")
    args = parser.parse_args()
    if len(args.commit) != 40 or any(c not in "0123456789abcdef" for c in args.commit):
        parser.error("supply a full Git commit ID")
    package(args)
