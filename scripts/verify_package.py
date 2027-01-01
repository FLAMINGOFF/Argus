#!/usr/bin/env python3
"""Inspect Argus packages and optionally test an installation on a clean runner."""

import argparse
import datetime
import hashlib
import json
import os
from pathlib import Path
import platform
import plistlib
import shutil
import sqlite3
import struct
import subprocess
import sys
import tempfile
import time
import uuid


ROOT = Path(__file__).resolve().parents[1]
CONF = json.loads(
    (ROOT / "apps/desktop/src-tauri/tauri.conf.json").read_text(encoding="utf-8")
)
VERSION, IDENTIFIER = CONF["version"], CONF["identifier"]
ARCH = {"nsis": "x86_64", "dmg": "aarch64", "linux": "x86_64"}


def sha(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def run(*cmd, check=True):
    result = subprocess.run(cmd, capture_output=True, check=False, timeout=180)
    if result.returncode != 0 and check:
        raise RuntimeError(f"{Path(cmd[0]).name} exited with {result.returncode}")
    return result


def text(*cmd):
    return run(*cmd).stdout.decode("utf-8", "replace").strip()


def pe(path):
    """Read PE headers without running the supplied installer."""
    with path.open("rb") as f:
        assert f.read(2) == b"MZ"
        f.seek(60)
        pe_start = struct.unpack("<I", f.read(4))[0]
        f.seek(pe_start)
        assert f.read(4) == b"PE\0\0"
        architecture = struct.unpack("<H", f.read(2))[0]
        f.seek(pe_start + 24)
        magic = struct.unpack("<H", f.read(2))[0]
        assert magic in (0x20B, 0x10B)
        f.seek(pe_start + 24 + (112 if magic == 0x20B else 96) + 8 * 4)
        offset, size = struct.unpack("<II", f.read(8))
        return dict(
            arch={0x8664: "x86_64", 0x14C: "x86"}.get(architecture, hex(architecture)),
            authenticode_directory=bool(offset and size),
            sha256=sha(path),
            bytes=path.stat().st_size,
        )


def data_folder():
    if sys.platform == "darwin":
        base = Path.home() / "Library/Application Support"
    elif sys.platform == "win32":
        base = Path(os.environ["APPDATA"])
    else:
        base = Path(os.environ.get("XDG_DATA_HOME", Path.home() / ".local/share"))
    return base / IDENTIFIER


def exercise(exe, report):
    """Normal GUI, isolated self-check profile. Check its persisted data independently."""
    run_id = str(uuid.uuid4())
    test = data_folder() / "install-checks" / run_id
    assert not test.exists()
    for phase in ["first", "reopen"]:
        result = run(exe, "--offline-check", run_id, check=False)
        note = test / (phase + ".json")
        if not note.is_file():
            # Retain no child logs with local directories or account information.
            raise RuntimeError(
                f"missing {phase} check record (process {result.returncode})"
            )
        check = json.loads(note.read_text(encoding="utf-8"))
        report[phase] = check
        assert check["step"] == 9 and result.returncode == 0, (
            phase,
            check,
            result.returncode,
        )
        assert check["version"] == VERSION and check["arch"] == ARCH[report["bundle"]]
        assert check["reopen"] == (phase == "reopen")
        assert check["probe"] >= 9 and check["elapsed_ms"] > 0
        successful = {op for op, status in check["ipc"] if status == "ok"}
        assert {
            "home",
            "events",
            "detail",
            "report",
            "report_index",
            "publication",
            "artifacts",
        } <= successful
        if phase == "first":
            assert {"generate", "export_report"} <= successful
        assert not any(status not in ("ok", "running") for _, status in check["ipc"]), (
            check
        )
        print(phase, check, flush=True)
    db = test / "workspaces" / "demo" / "workspace.sqlite"
    assert db.is_file()
    conn = sqlite3.connect(db.resolve().as_uri() + "?mode=ro", uri=True)
    try:
        assert conn.execute("PRAGMA quick_check").fetchone() == ("ok",)
        assert conn.execute("PRAGMA foreign_key_check").fetchall() == []
        counts = {
            k: conn.execute(f"SELECT count(*) FROM {k}").fetchone()[0]
            for k in [
                "revision",
                "component",
                "event_view",
                "task",
                "report",
                "artifact",
            ]
        }
        assert counts == dict(
            revision=5, component=4, event_view=1, task=2, report=1, artifact=1
        ), counts
        digest, size = conn.execute(
            "SELECT digest,bytes FROM artifact WHERE result='saved'"
        ).fetchone()
        report["verified_counts"] = counts
        report["schema"] = conn.execute("PRAGMA user_version").fetchone()[0]
        assert report["schema"] == 8
    finally:
        conn.close()
    (pdf,) = test.glob("Argus-*.pdf")
    assert (
        pdf.read_bytes().startswith(b"%PDF-")
        and pdf.stat().st_size == size
        and sha(pdf) == digest
    )
    report["pdf_sha256"] = digest
    report["native_gui"] = "PASS"
    return db


def exercise_twice(exe, report):
    """Require two independent clean profiles, each followed by a real restart."""
    original = exercise(exe, report)
    extra = report["second_profile"] = {"bundle": report["bundle"]}
    repeat = exercise(exe, extra)
    assert original != repeat and original.is_file() and repeat.is_file()
    assert extra["verified_counts"] == report["verified_counts"]
    return original, repeat


def verify_notices(directory, report, flat=False):
    notices = {}
    for src, dest in CONF["bundle"]["resources"].items():
        original = ROOT / "apps/desktop/src-tauri" / src
        copy = directory / (Path(dest).name if flat else dest)
        assert original.is_file() and copy.is_file(), dest
        assert sha(original) == sha(copy), dest
        notices[dest] = sha(copy)
    assert len(notices) >= 4
    report["bundled_notices"] = notices


def inspect_windows(package, target, tmp, report, install):
    seven = os.environ.get("SEVENZIP") or shutil.which("7z") or shutil.which("7zz")
    if not seven:
        seven = str(Path(os.environ.get("ProgramFiles", "")) / "7-Zip" / "7z.exe")
    listing = text(seven, "l", package)
    assert "Type = Nsis" in listing and "argus-desktop.exe" in listing
    run(
        seven,
        "x",
        "-y",
        "-o" + str(tmp),
        package,
        "argus-desktop.exe",
        "WebView2Loader.dll",
    )
    notices = tmp / "notices"
    run(
        seven,
        "e",
        "-y",
        "-r",
        "-o" + str(notices),
        package,
        *(Path(path).name for path in CONF["bundle"]["resources"].values()),
    )
    verify_notices(notices, report, flat=True)
    app = tmp / "argus-desktop.exe"
    report["stub"] = pe(package)
    report["payload"] = pe(app)
    assert report["payload"]["arch"] == "x86_64"
    # Tauri patches its marker for NSIS and restores UNK in the build directory.
    # Compare every byte after accounting only for this documented change.
    unpacked = app.read_bytes()
    source = (target / "argus-desktop.exe").read_bytes()
    if unpacked != source:
        marker = b"__TAURI_BUNDLE_TYPE_VAR_UNK"
        assert source.count(marker) == 1
        assert source.replace(marker, b"__TAURI_BUNDLE_TYPE_VAR_NSS") == unpacked
        report["packager_change"] = "Tauri bundle type UNK to NSS only"
    report["build_payload_sha256"] = hashlib.sha256(source).hexdigest()
    if "WebView2Loader.dll" in listing:
        assert pe(tmp / "WebView2Loader.dll")["arch"] == "x86_64"
        report["loader"] = "x64 dynamic"
    else:
        # MSVC may link the loader statically.
        assert "windows-msvc" in report["target"]
        report["loader"] = "no separate DLL"
    report["signature"] = (
        "present, trust unverified"
        if report["stub"]["authenticode_directory"]
        else "unsigned"
    )
    if not install:
        return
    assert sys.platform == "win32" and platform.machine().lower() in ("amd64", "x86_64")
    assert (
        not data_folder().exists()
        and not (Path(os.environ["LOCALAPPDATA"]) / "Argus").exists()
    )
    import winreg

    for hive in [winreg.HKEY_CURRENT_USER, winreg.HKEY_LOCAL_MACHINE]:
        for view in [winreg.KEY_WOW64_32KEY, winreg.KEY_WOW64_64KEY]:
            try:
                key = winreg.OpenKey(
                    hive,
                    r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Argus",
                    0,
                    winreg.KEY_READ | view,
                )
            except FileNotFoundError:
                continue
            key.Close()
            raise RuntimeError("existing installation, use a clean runner")
    folder = tmp / "含空格 的安装目录"
    # NSIS /D must be the final unquoted argument, even with spaces.
    subprocess.run(
        f'"{package}" /S /NS /D={folder}', shell=False, timeout=240, check=True
    )
    installed = folder / app.name
    assert sha(installed) == sha(app)
    verify_notices(folder, report)
    uninstaller = folder / "uninstall.exe"
    assert uninstaller.is_file()
    canary = folder / "用户文件.txt"
    canary.write_bytes(b"unrelated")
    report["installation"] = "currentUser, Chinese and space path"
    databases = exercise_twice(installed, report)
    run(uninstaller, "/S")
    for _ in range(240):
        if not installed.exists() and not uninstaller.exists():
            break
        time.sleep(0.25)
    assert not installed.exists() and not uninstaller.exists()
    assert canary.read_bytes() == b"unrelated" and all(db.is_file() for db in databases)
    report["uninstall"] = "PASS, unrelated file and app data retained"


def inspect_mac(package, tmp, report, install):
    assert sys.platform == "darwin"
    mount = tmp / "dmg"
    mount.mkdir()
    run("hdiutil", "verify", package)
    run("hdiutil", "attach", "-nobrowse", "-readonly", "-mountpoint", mount, package)
    try:
        (origin,) = mount.glob("*.app")
        app = tmp / "应用 程序" / origin.name
        app.parent.mkdir()
        run("ditto", origin, app)
    finally:
        run("hdiutil", "detach", mount)
    contents = app / "Contents"
    info = plistlib.loads((contents / "Info.plist").read_bytes())
    assert (
        info["CFBundleIdentifier"] == IDENTIFIER
        and info["CFBundleShortVersionString"] == VERSION
    )
    exe = contents / "MacOS" / info["CFBundleExecutable"]
    arch = text("lipo", "-archs", exe)
    assert arch == "arm64" and list((contents / "Resources").glob("*.icns"))
    verify_notices(contents / "Resources", report)
    report["payload"] = dict(
        arch=arch,
        sha256=sha(exe),
        bytes=exe.stat().st_size,
        minimum=info.get("LSMinimumSystemVersion"),
    )
    details = run("codesign", "-d", "--verbose=4", app, check=False)
    report["signature"] = (
        "unsigned"
        if details.returncode
        else "ad hoc"
        if b"Signature=adhoc" in details.stderr
        else "other signature"
    )
    verified = run("codesign", "--verify", "--deep", "--strict", app, check=False)
    report["signature_integrity"] = verified.returncode == 0
    report["stapled_ticket"] = (
        run("xcrun", "stapler", "validate", package, check=False).returncode == 0
    )
    report["notarization"] = "not independently verified"
    # A linker-signed Mach-O alone is not a valid seal of the application
    # bundle. Do not exercise or report a broken bundle as an installed app.
    if not report["signature_integrity"]:
        raise RuntimeError("macOS application failed strict codesign verification")
    if install:
        assert not data_folder().exists() and platform.machine() == "arm64"
        report["installation"] = (
            "read-only DMG, copied .app to temporary Chinese and space path"
        )
        databases = exercise_twice(exe, report)
        # This is the disposable application copy made above, never /Applications.
        assert app.parent.parent == tmp and not app.is_symlink()
        shutil.rmtree(app)
        assert not app.exists() and all(db.is_file() for db in databases)
        report["uninstall"] = "PASS, temporary app removed and app data retained"


def main():
    if not __debug__:
        raise SystemExit("Assertions required")
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("target")
    cli.add_argument("bundle", choices=["nsis", "dmg", "linux"])
    cli.add_argument(
        "--install",
        action="store_true",
        help="native installation, isolated disposable runner only",
    )
    args = cli.parse_args()
    assert args.target in (
        "x86_64-pc-windows-gnu",
        "x86_64-pc-windows-msvc",
        "aarch64-apple-darwin",
        "x86_64-unknown-linux-gnu",
    )
    if args.bundle == "linux":
        assert (
            sys.platform.startswith("linux")
            and args.target == "x86_64-unknown-linux-gnu"
        )
        target = ROOT / "target/release"
        package = target / "argus-desktop"
    else:
        target = ROOT / "target" / args.target / "release"
        extension = ".dmg" if args.bundle == "dmg" else ".exe"
        (package,) = (target / "bundle" / args.bundle).glob("*" + extension)
    report = dict(
        version=VERSION,
        identifier=IDENTIFIER,
        checked_at=datetime.datetime.now(datetime.timezone.utc).isoformat(),
        commit=text("git", "-C", ROOT, "rev-parse", "HEAD"),
        tracked_changes=bool(
            text("git", "-C", ROOT, "status", "--porcelain", "--untracked-files=no")
        ),
        target=args.target,
        bundle=args.bundle,
        os=platform.platform(),
        name=package.name,
        bytes=package.stat().st_size,
        sha256=sha(package),
        native_gui="NOT_RUN",
        installation="NOT_RUN",
        uninstall="NOT_RUN",
        rust=text("rustc", "--version"),
        node=text("node", "--version"),
    )
    dest = ROOT / "artifacts" / ("native-" + args.target + ".json")
    dest.parent.mkdir(parents=True, exist_ok=True)
    try:
        with tempfile.TemporaryDirectory(prefix="Argus QA ") as folder:
            tmp = Path(folder)
            if args.bundle == "nsis":
                inspect_windows(package, target, tmp, report, args.install)
            elif args.bundle == "dmg":
                inspect_mac(package, tmp, report, args.install)
            else:
                assert package.read_bytes()[:4] == b"\x7fELF"
                report["signature"] = "unsigned Linux test executable"
                if args.install:
                    exe = tmp / "自检 应用"
                    shutil.copy2(package, exe)
                    exercise(exe, report)
        report["inspection"] = "PASS"
    except Exception:
        report["inspection"] = "FAIL"
        raise
    finally:
        dest.write_text(
            json.dumps(report, indent=2, ensure_ascii=False) + "\n", encoding="utf-8"
        )
        print(dest.read_text(encoding="utf-8"))


if __name__ == "__main__":
    main()
