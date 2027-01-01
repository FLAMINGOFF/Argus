#!/usr/bin/env python3
"""Backup or restore a trusted Argus PostgreSQL dump in a clean database."""
import argparse
import hashlib
import os
from pathlib import Path
import re
import subprocess
import tempfile
from urllib.parse import urlsplit


def digest(path):
    with path.open("rb") as handle:
        return hashlib.file_digest(handle, "sha256").hexdigest()


def main():
    args = argparse.ArgumentParser(description=__doc__)
    args.add_argument("operation", choices=["backup", "restore-empty"])
    args.add_argument("path", type=Path)
    args.add_argument("--via-compose", nargs=argparse.REMAINDER, metavar="COMMAND",
                      help="run PostgreSQL tools in db, e.g. --via-compose docker compose -f deploy/compose.yaml")
    options = args.parse_args()
    os.umask(0o077)
    prefix = []
    if options.via_compose is not None:
        if not options.via_compose or "compose" not in options.via_compose:
            args.error("--via-compose requires a Docker Compose command")
        prefix = [*options.via_compose, "exec", "-T", "--user", "postgres", "db"]
    address = "dbname=argus user=argus" if prefix else os.environ.get("ARGUS_DATABASE_URL", "")
    if not address or re.search(r"(?:password|passfile)\s*=", address, re.I) or urlsplit(address).password:
        args.error("provide ARGUS_DATABASE_URL without a password, use ARGUS_DATABASE_PASSWORD_FILE")
    env = dict(os.environ, PGCONNECT_TIMEOUT="8")
    if not prefix and "ARGUS_DATABASE_PASSWORD_FILE" in env:
        env["PGPASSWORD"] = Path(env["ARGUS_DATABASE_PASSWORD_FILE"]).read_text().rstrip()

    def run(*cmd, source=subprocess.DEVNULL, output=subprocess.PIPE):
        # PostgreSQL diagnostics can include row contents. Never echo them.
        result = subprocess.run([*prefix, *cmd], env=env, stdin=source, stdout=output,
                                stderr=subprocess.PIPE, shell=False)
        if result.returncode:
            args.error(f"{cmd[0]} failed (exit {result.returncode}), verify DB settings and dump compatibility")
        return (result.stdout or b"").decode("utf-8").strip()

    def sql(stmt):
        return run("psql", "-X", "-At", "--no-password", "--set", "ON_ERROR_STOP=on",
                   "--dbname", address, "-c", stmt)

    path = options.path.absolute()
    sha = Path(str(path) + ".sha256")
    if any(p.is_symlink() for p in [path, sha, *path.parents]) or not path.parent.is_dir():
        args.error("choose a regular path in an existing private directory")
    if options.operation == "backup":
        if path.exists() or sha.exists():
            args.error("destination exists")
        if sql("SELECT max(schema_version) FROM argus_meta") != "1":
            args.error("unsupported schema")
        with tempfile.TemporaryDirectory(dir=path.parent) as tmp:
            staging = Path(tmp) / "snapshot"
            checksum = Path(tmp) / "digest"
            with staging.open("xb") as handle:
                run("pg_dump", "--no-password", "--format=custom", "--no-owner", "--no-privileges",
                    "--exclude-table-data=argus_session", "--exclude-table-data=argus_challenge",
                    "--exclude-table-data=argus_preview", "--dbname", address, output=handle)
                handle.flush()
                os.fsync(handle.fileno())
            with staging.open("rb") as handle:
                run("pg_restore", "--list", source=handle, output=subprocess.DEVNULL)
            checksum.write_text(digest(staging) + "\n")
            os.link(staging, path)
            os.link(checksum, sha)
    else:
        if not path.is_file() or not sha.is_file() or sha.stat().st_size > 256 or digest(path) != sha.read_text().strip():
            args.error("dump checksum missing or invalid")
        if sql("SELECT count(*) FROM pg_class r JOIN pg_namespace n ON n.oid=r.relnamespace "
               "WHERE n.nspname NOT LIKE 'pg_%' AND n.nspname <> 'information_schema'") != "0":
            args.error("refusing to restore onto an existing database")
        with path.open("rb") as handle:
            run("pg_restore", "--no-password", "--no-owner", "--no-privileges", "--exit-on-error",
                "--single-transaction", "--dbname", address, source=handle)
        if sql("SELECT max(schema_version) FROM argus_meta") != "1" or sql(
            "SELECT (SELECT count(*) FROM argus_session)+(SELECT count(*) FROM argus_challenge)"
            "+(SELECT count(*) FROM argus_preview)"
        ) != "0":
            args.error("restored database is incompatible, keep it isolated")
    print(options.operation, digest(path))


if __name__ == "__main__":
    main()
