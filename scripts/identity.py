#!/usr/bin/env python3
"""Read-only delivery checks for this repository. Never sets identity, commits or pushes."""

import argparse
import datetime
import json
from pathlib import PurePosixPath
import re
import subprocess
import time

LOGIN, UID = "FLAMINGOFF", 117170753
REPO = "FLAMINGOFF/Argus"
BASE = "6ef5a51d06ed08e4bfa38311a9e04b62e3adc8c1"
# Verified against the GitHub-mapped, signed initial upload. Never synthesize an address.
MAIL = "117170753+FLAMINGOFF@users.noreply.github.com"
IDENTITY = f"{LOGIN} <{MAIL}>"
ALLOWED = {
    "apps",
    "crates",
    "scripts",
    "tests",
    "migrations",
    "deploy",
    "docs",
    "contracts",
    "fixtures",
    "acceptance",
    ".github",
    "examples",
    "licenses",
}
ROOT_FILES = {
    ".gitignore",
    "README.md",
    "PROGRESS.md",
    "Cargo.toml",
    "Cargo.lock",
    "CHANGELOG.md",
    "rust-toolchain.toml",
    "THIRD_PARTY.md",
    ".dockerignore",
    ".gitattributes",
    "LICENSE",
    "Makefile",
}
CREDIT = re.compile(
    r"^\s*(?:co[- ]?author(?:ed)?(?:[- ]?by)?|author|committer|signed-off-by|pair-programmed-by)\s*:",
    re.I | re.M,
)
SECRET = re.compile(
    rb"(?:sk-[\w-]{25,}|gh[pousr]_[\w]{30,}|github_pat_[\w]{25,}|AKIA[A-Z0-9]{16}|-----BEGIN [\w ]*PRIVATE KEY-----|/(?:Users|home)/[^/\s]{2,}/|[A-Z]:\\Users\\[^\\\s]+\\|postgres(?:ql)?://[^\s:/]+:[^\s@]+@)",
    re.I,
)


def require(value, label):
    if not value:
        raise ValueError(label)


def git(*args):
    return (
        subprocess.check_output(["git", "--no-replace-objects", *args]).decode().strip()
    )


def api(path, paginate=False):
    args = ["gh", "api"]
    if paginate:
        args += ["--paginate", "--jq", ".[] | @json"]
        return [
            json.loads(line)
            for line in subprocess.check_output(args + [path]).splitlines()
        ]
    return json.loads(subprocess.check_output(args + [path]))


def check_history(objects, shallow):
    require(not shallow, "shallow history")
    for sha, raw in objects:
        header, msg = raw.split("\n\n", 1)
        for field in ("author", "committer"):
            expected = (
                "GitHub <noreply@github.com>"
                if sha == BASE and field == "committer"
                else IDENTITY
            )
            found = [s for s in header.splitlines() if s.startswith(field + " ")]
            require(
                len(found) == 1
                and found[0].rsplit(" ", 2)[0] == field + " " + expected,
                f"unverified {field} {sha}",
            )
        require(not CREDIT.search(msg), "additional credit " + sha)


def check_file(name, data):
    p = PurePosixPath(name)
    require(
        name in ROOT_FILES or (len(p.parts) > 1 and p.parts[0] in ALLOWED),
        "outside manifest " + name,
    )
    require(
        not re.search(
            r"(?:^|/)(?:private|node_modules|target|\.env[^/]*)/|(?:^|\.)env$|\.(?:sqlite\d*|db|key|pem|p12|log|bak|dmg|exe|pfx)$",
            name,
            re.I,
        ),
        "private or generated file " + name,
    )
    require(not SECRET.search(data), "sensitive pattern " + name)
    if name.startswith(".github/"):
        require(
            name.startswith(".github/workflows/")
            and b"contents: read" in data
            and not re.search(
                rb"(?:\bwrite\b|write-all|git\s+(?:push|commit)|auto-commit|pull_request_target|create-pull-request)",
                data,
                re.I,
            ),
            "workflow can write " + name,
        )


def staged():
    require(
        not git("diff", "--cached", "--name-only", "--no-renames", "--diff-filter=D"),
        "staged removal needs review",
    )
    names = subprocess.check_output(
        ["git", "diff", "--cached", "--name-only", "-z", "--diff-filter=ACMRT"]
    )
    for file in names.split(b"\0"):
        if file:
            name = file.decode()
            require(
                git("ls-files", "--stage", "--", name).startswith("100"),
                "not regular file " + name,
            )
            check_file(name, subprocess.check_output(["git", "show", ":" + name]))
    subprocess.run(["git", "diff", "--cached", "--check"], check=True)
    print("checked staged paths", names.count(b"\0"))


def sole(rows):
    return (
        len(rows) == 1
        and rows[0].get("type") == "User"
        and rows[0].get("login") == LOGIN
        and rows[0].get("id", UID) == UID
    )


def local():
    require(
        git("remote", "get-url", "--all", "origin")
        == git("remote", "get-url", "--push", "--all", "origin")
        == f"https://github.com/{REPO}.git",
        "origin",
    )
    for var in ("GIT_AUTHOR_IDENT", "GIT_COMMITTER_IDENT"):
        require(
            git("var", var).rsplit(" ", 2)[0] == IDENTITY, "identity override " + var
        )
    refs = git("rev-list", "--branches", "--tags", "origin/main", "HEAD").splitlines()
    require(BASE in refs, "missing signed baseline")
    check_history(
        ((sha, git("cat-file", "commit", sha)) for sha in refs),
        git("rev-parse", "--is-shallow-repository") != "false",
    )
    print(
        "history, identities and full messages checked",
        len(refs),
        "HEAD",
        git("rev-parse", "HEAD"),
    )


def remote(delivered=False):
    user = api("user")
    repo = api("repos/" + REPO)
    require(
        user["login"] == repo["owner"]["login"] == LOGIN
        and user["id"] == repo["owner"]["id"] == UID,
        "owner/login mismatch",
    )
    require(
        repo["default_branch"] == "main" and repo["permissions"]["push"],
        "branch or permission",
    )
    branch = api(f"repos/{REPO}/branches/main")
    rules = api(f"repos/{REPO}/rules/branches/main")
    require(
        not branch["protected"] and rules == [], "branch rules require separate review"
    )
    tip = branch["commit"]["sha"]
    require(
        git("ls-remote", "origin", "refs/heads/main").split()[0]
        == tip
        == git("rev-parse", "origin/main"),
        "fetch and recheck baseline",
    )
    print("account", LOGIN, UID, "repository", REPO, "main", tip, "unprotected")
    require(git("merge-base", tip, "HEAD") == tip, "not fast-forward")
    history = git("rev-list", tip).splitlines()
    for sha in history:
        r = api(f"repos/{REPO}/commits/{sha}")
        require(r.get("sha") == sha, "mismatched commit " + sha)
        require(
            r["author"]
            and r["author"]["login"] == LOGIN
            and r["author"]["id"] == UID
            and r["commit"]["author"]["email"] == MAIL,
            "unmapped author " + sha,
        )
        if sha == BASE:
            require(
                r["committer"]["login"] == "web-flow"
                and r["commit"]["verification"]["verified"],
                "unverified initial upload",
            )
        else:
            require(
                r["committer"]
                and r["committer"]["login"] == LOGIN
                and r["committer"]["id"] == UID
                and r["commit"]["committer"]["email"] == MAIL,
                "unmapped committer " + sha,
            )
        print("mapped", sha, r["author"]["login"], r["committer"]["login"])
    for attempt in range(3):
        rows = api(f"repos/{REPO}/contributors?anon=1&per_page=100", True)
        if sole(rows) and (
            not delivered or rows[0].get("contributions", 0) >= len(history)
        ):
            break
        if rows and not sole(rows):
            # A real additional contributor must block the check immediately.
            raise ValueError("contributors include an unverified identity")
        if attempt < 2:
            time.sleep(3 * (attempt + 1))
    require(sole(rows), "contributors unresolved or cached")
    print(
        datetime.datetime.now(datetime.timezone.utc).isoformat(),
        "all contributors, anon=1",
        [(r["type"], r["login"], r["contributions"]) for r in rows],
    )
    if delivered:
        require(tip == git("rev-parse", "HEAD") and tip != BASE, "delivery pending")
        require(rows[0]["contributions"] >= len(history), "statistics cache pending")
        print("delivery verified", tip)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--remote", action="store_true")
    parser.add_argument("--delivered", action="store_true")
    args = parser.parse_args()
    local()
    staged()
    if args.remote or args.delivered:
        remote(args.delivered)
