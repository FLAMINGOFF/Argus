#!/usr/bin/env python3
"""Collect locked package notices and check that none silently disappear.

Run from a checkout with npm ci in apps/desktop and cargo fetch --locked.
The check reads registry packages, never user settings or network credentials.
"""

import argparse
from collections import defaultdict
import hashlib
import json
from pathlib import Path
import re
import subprocess
import tomllib

ROOT = Path(__file__).resolve().parents[1]
LICENSES = ROOT / "licenses"
FRONT = ROOT / "apps/desktop"
FILE = re.compile(r"^(?:licen[cs]e|notice|copying|copyright|unlicense)", re.I)
INFO = """Argus | Third-party notices

The lock files cover the entire workspace, including optional targets and
build tools. Not every package is linked into each artifact. Package licenses
retain their own terms. Alternative licenses are alternatives. See the
accompanying dependencies.tsv for versions, source links, license
expressions, archive integrity values and references to the texts below.
Rust registry source archives are available at each listed crates.io URL.
No local changes were made to the libraries distributed under MPL-2.0.
npm tooling is indexed separately from the runtime modules in the WebView.
The Noto Sans SC font notice is included with the application.

The Microsoft Edge WebView2 loader used on Windows is a Microsoft
component. Microsoft terms apply independently of its Rust bindings.
https://www.nuget.org/packages/Microsoft.Web.WebView2
https://developer.microsoft.com/microsoft-edge/webview2/
Apple system frameworks and WebKit are supplied by the operating system.
See THIRD_PARTY.md in the source distribution for scope and build notes.
"""


def digest(data):
    return hashlib.sha256(data).hexdigest()


def files(folder):
    return [
        (f.name, f.read_text(encoding="utf-8-sig"))
        for f in sorted(folder.iterdir())
        if f.is_file() and FILE.match(f.name)
    ]


def generate():
    texts = {}
    links = defaultdict(list)
    notices = defaultdict(list)
    for checksum, n in json.loads(
        (LICENSES / "supplements.json").read_text(encoding="utf-8")
    ).items():
        if digest(n["text"].encode()) != checksum:
            raise ValueError("Bad supplemental license checksum")
        for name in n["packages"]:
            notices[name].append((" | ".join(n["sources"]), n["text"]))
    rows = [("scope", "name", "version", "license", "registry", "integrity", "texts")]

    def record(scope, name, version, license_id, source, checksum, contents):
        if not contents and scope != "npm-tooling":
            raise ValueError(f"License text missing for {name}@{version}")
        ids = set()
        for label, body in contents:
            # Keep wording and attribution. Normalize whitespace at end of line.
            body = "\n".join(x.rstrip() for x in body.strip().splitlines())
            if not body:
                raise ValueError((name, label))
            key = digest(body.encode())[:16]
            assert texts.setdefault(key, body) == body
            links[key].append(f"{name} {version} | {label}")
            ids.add(key)
        fields = (
            scope,
            name,
            version,
            license_id,
            source,
            checksum,
            ",".join(sorted(ids)) or "-",
        )
        if not license_id or any("\t" in f or "\n" in f for f in fields):
            raise ValueError((name, version, "invalid metadata"))
        rows.append(fields)

    locked = tomllib.loads((ROOT / "Cargo.lock").read_text(encoding="utf-8"))
    crates = {
        (p["name"], p["version"]): p["checksum"]
        for p in locked["package"]
        if p.get("source")
    }
    metadata = json.loads(
        subprocess.check_output(
            ["cargo", "metadata", "--locked", "--format-version=1"], cwd=ROOT
        )
    )
    packages = {
        (p["name"], p["version"]): p for p in metadata["packages"] if p["source"]
    }
    if set(crates) != set(packages):
        raise ValueError("Unexpected Cargo resolution")

    def folder(name, version):
        return Path(packages[name, version]["manifest_path"]).parent

    for (name, version), p in sorted(packages.items()):
        source = folder(name, version)
        included = files(source)
        if not included:
            if name == "bech32":
                pre = (source / "src/lib.rs").read_text().split("\n\n", 1)[0]
                assert pre.startswith("// Copyright") and "SOFTWARE IS PROVIDED" in pre
                included = [
                    (
                        "src/lib.rs notice",
                        "\n".join(
                            s.removeprefix("//").lstrip() for s in pre.splitlines()
                        ),
                    )
                ]
            elif name == "libappindicator-sys":
                included = files(folder("libappindicator", version))
            elif name.startswith("winapi-") and name.endswith("-pc-windows-gnu"):
                included = files(folder("winapi", "0.3.9"))
            else:
                included = notices[name]
        record(
            "cargo",
            name,
            version,
            p["license"],
            f"https://crates.io/crates/{name}/{version}",
            "sha256-" + crates[name, version],
            included,
        )
    node = json.loads((FRONT / "package-lock.json").read_text(encoding="utf-8"))
    for package, p in sorted(node["packages"].items()):
        if not package:
            continue
        name = package.rsplit("node_modules/", 1)[-1]
        dev = p.get("dev", False)
        if not dev:
            actual = json.loads(
                (FRONT / package / "package.json").read_text(encoding="utf-8")
            )
            assert actual["version"] == p["version"] and actual["name"] == name
        record(
            "npm-tooling" if dev else "npm-runtime",
            name,
            p["version"],
            p["license"],
            p["resolved"],
            p["integrity"],
            [] if dev else files(FRONT / package),
        )
    full = [INFO.strip()]
    for code, body in sorted(texts.items()):
        full.append("\n".join([f"=== {code} ===", *sorted(set(links[code])), "", body]))
    outputs = {
        "dependencies.tsv": "\n".join("\t".join(r) for r in rows) + "\n",
        "THIRD-PARTY-NOTICES.txt": "\n\n".join(full) + "\n",
    }
    print(
        f"{len(crates)} Rust + {len(node['packages']) - 1} npm packages, {len(texts)} distinct notices"
    )
    return outputs


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Enable assertions")
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--check", action="store_true")
    args = cli.parse_args()
    for file, data in generate().items():
        path = LICENSES / file
        if args.check:
            if path.read_text(encoding="utf-8") != data:
                raise SystemExit(f"Rebuild {file}")
        else:
            path.write_bytes(data.encode())
        print(file, digest(data.encode()))
