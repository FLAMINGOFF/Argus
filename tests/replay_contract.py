"""Observe the compiled desktop core across separate, disposable workspaces.

Only the three input fields enter Argus. Checkpoints never cross the IPC boundary.
All output is synthetic. No local files or network endpoints are supplied to the app.
"""

from datetime import datetime, timezone
import itertools
import json
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[1]
PROGRAM = ROOT / "target/debug/examples/ipc"


def emit(name, **fields):
    print(
        json.dumps(dict(observation=name, **fields), ensure_ascii=False, sort_keys=True)
    )


class Workspaces:
    def __init__(self, proc):
        self.proc = proc
        self.sequence = itertools.count()
        self.current = ""

    def call(self, op, **data):
        request = dict(
            op=op,
            workspace=self.current,
            request_id=f"step-{next(self.sequence)}",
            **data,
        )
        self.proc.stdin.write(json.dumps(request) + "\n")
        self.proc.stdin.flush()
        response = json.loads(self.proc.stdout.readline())
        assert "Ok" in response, (op, response.get("Err"))
        return response["Ok"]

    def create(self, label):
        self.current = ""
        self.current = self.call("create", demo=False, name=label)["id"]
        return self.current

    def ingest(self, data, fmt="stream"):
        options = dict(format=fmt, input=json.dumps(data, ensure_ascii=False))
        preview = self.call("import_preview", options=options)
        assert not preview["issues"], preview["issues"]
        return self.call(
            "import_commit", preview_id=preview["id"], hash=preview["hash"]
        )


def verify_point(app, advisory, expected, prior):
    observed = app.call("detail", id=advisory, as_of=expected["as_of"])
    frame = observed["frame"]
    (event,) = frame["events"]
    checkpoint = dict(
        id=expected["id"],
        as_of=expected["as_of"],
        event_count=len(frame["events"]),
        official_revisions=event["revisions"],
        reprint_count=event["reprints"],
        independent_origins=event["origins"],
        advisory_ref=event["current"],
        new_upgrade_alerts=[alert["platform"] for alert in frame["alerts"][prior:]],
    )
    assert len(frame["tasks"]) == 2
    for task in frame["tasks"]:
        assert task["advisory_ref"] == event["current"]
        assert task["inventory_ref"] == expected["inventory_ref"]
        checkpoint["inventory_ref"] = task["inventory_ref"]
        checkpoint[task["platform"]] = {
            k: task[k] for k in ("state", "installed", "fixed")
        }
        if task["state"] == "needs_review":
            assert task["outstanding"]
    assert checkpoint == expected, checkpoint
    emit("checkpoint", **checkpoint)
    return len(frame["alerts"])


def scenario(app):
    case = json.loads((ROOT / "fixtures/sc-042.json").read_text(encoding="utf-8"))
    advisory = case["advisory_id"]

    def batch(events):
        return dict(advisory_id=advisory, product=case["product"], events=events)

    events = case["events"]
    assert batch(events) == json.loads(
        (ROOT / "examples/offline.json").read_text(encoding="utf-8")
    )
    assert not app.call("list")
    original = app.create("Main")
    counts = []
    # Publish the first bulletin, an identical copy, three reprints in reverse
    # order, the second bulletin twice, then the new and late inventories.
    for subset in (
        events[:2],
        events[1:2],
        events[2:5][::-1],
        events[5:6],
        events[5:6],
        events[6:],
        events[:1],
    ):
        stats = app.ingest(batch(subset))
        counts.append([stats[k] for k in ("added", "components", "alerts")])
    assert counts == [
        [1, 2, 0],
        [0, 0, 0],
        [3, 0, 0],
        [1, 0, 1],
        [0, 0, 0],
        [0, 2, 0],
        [0, 0, 0],
    ], counts
    detail = app.call("detail", id=advisory)
    notices = app.call("notifications")
    assert len(notices) == 1
    publications = sorted(
        (r for r in detail["articles"] if r["kind"] == "advisory"),
        key=lambda r: r["revision"],
    )
    assert len(publications) == 2 and publications[0]["url"] == publications[1]["url"]
    assert all(
        a["cites"] == publications[0]["evidence_id"]
        for a in detail["articles"]
        if a["kind"] == "reprint"
    )
    emit(
        "incremental_import",
        columns=["added", "components", "alerts"],
        counts=counts,
        revisions=[
            {
                k: a[k]
                for k in ("evidence_id", "revision", "published_at", "observed_at")
            }
            for a in publications
        ],
    )
    prior = 0
    for cp in case["checkpoints"]:
        prior = verify_point(app, advisory, cp, prior)
    before = app.call("detail", id=advisory, as_of="2026-12-29T08:27:00+11:00")
    assert before["frame"]["events"][0]["current"] == publications[0]["evidence_id"]
    assert app.call("notifications") == notices
    assert app.call("rebuild")["events"] == 1
    assert app.call("notifications") == notices
    assert app.call("detail", id=advisory) == detail
    emit(
        "replay_and_rebuild",
        at_0827=before["frame"]["events"][0]["current"],
        additional_alerts=0,
        unchanged=True,
    )
    app.create("Separate branch")
    missing = case["missing_version_case"]
    app.ingest(batch(events[:-1]))
    app.ingest(batch([missing["event"]]))
    verify_point(app, advisory, missing["checkpoint"], prior)
    replacement = dict(
        missing["event"],
        evidence_id="confirmed-inventory",
        observed_at="2026-12-29T08:32:00+11:00",
        versions={"macos": "4.8.3", "windows": "4.8.3"},
    )
    app.ingest(batch([replacement]))
    tasks = {
        t["platform"]: t for t in app.call("detail", id=advisory)["frame"]["tasks"]
    }
    mac = tasks["macos"]
    assert mac["outstanding"] and mac["state"] in {"open", "reopened"}
    assert (mac["installed"], mac["fixed"], mac["inventory_ref"]) == (
        "4.8.3",
        "4.8.4",
        "confirmed-inventory",
    )
    assert tasks["windows"]["state"] == "unaffected"
    emit(
        "M1_follow_up",
        **{
            k: mac[k]
            for k in (
                "state",
                "outstanding",
                "installed",
                "fixed",
                "inventory_ref",
                "advisory_ref",
            )
        },
    )
    app.current = original
    assert app.call("detail", id=advisory) == detail
    assert app.call("notifications") == notices
    emit("isolation", main_unchanged=True, workspaces=len(app.call("list")))


def versions(app):
    app.create("Boundaries")
    base = json.loads(
        (ROOT / "examples/quickstart/01-advisory.json").read_text(encoding="utf-8")
    )
    app.ingest(base, "vendor")
    versions = ["1.1.9", "1.2.0", "1.2.10", "1.3.0", "1.3.1"]
    rows = [
        dict(
            asset=f"sample-{i}",
            product=base["product"],
            platform="linux",
            version=v,
            scope="deployed",
            coverage="complete",
            collected_at="2026-12-29T01:00:00Z",
        )
        for i, v in enumerate(versions)
    ]
    app.ingest(rows, "device_json")

    def query():
        return sorted(
            app.call("detail", id="LumenLab/LM-017")["frame"]["tasks"],
            key=lambda r: r["asset"],
        )

    current = query()
    assert [t["installed"] for t in current] == versions
    assert [t["outstanding"] for t in current] == [False, True, True, False, False]
    assert all(
        t["priority"] == "P2" and "epss_missing" in t["reasons"]
        for t in current
        if t["outstanding"]
    )
    emit(
        "boundary",
        tasks=[
            {
                k: t[k]
                for k in ("installed", "state", "outstanding", "comparator", "priority")
            }
            for t in current
        ],
    )
    uninstalled = dict(base, id="other", product="Independent", signals={"cvss": 10.0})
    app.ingest(uninstalled, "vendor")
    assert not app.call("detail", id="LumenLab/other")["frame"]["tasks"]
    urgent = dict(
        base,
        revision=2,
        signals={"kev": True},
        text="Fictional update to the assessment.",
        modified_at="2026-12-29T01:00:00Z",
    )
    app.ingest(urgent, "vendor")
    hits = [t for t in query() if t["outstanding"]]
    assert len(hits) == 2 and all(t["priority"] == "P0" for t in hits)
    emit(
        "priority",
        uninstalled=0,
        upgraded=[
            dict(version=t["installed"], priority=t["priority"], reasons=t["reasons"])
            for t in hits
        ],
    )
    article = dict(
        id="MOCK-AU-01",
        title="Fictional ASD link exercise",
        url="https://example.invalid/au",
        text="Only a permitted local copy.",
        published_at="2026-11-01T00:00:00Z",
    )
    assert app.ingest(article, "asd")["added"] == 1
    assert app.ingest(article, "asd")["added"] == 0
    found = app.call("events", query={"source": "asd", "q": "Fictional ASD"})["items"]
    assert len(found) == 1 and found[0]["id"] == article["id"]
    emit("asd_local", source="asd", event=found[0]["id"], repeat_added=0)


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Assertions required")
    emit("start", timestamp=datetime.now(timezone.utc).isoformat())
    with subprocess.Popen(
        [PROGRAM],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        encoding="utf-8",
        text=True,
    ) as proc:
        app = Workspaces(proc)
        try:
            scenario(app)
            versions(app)
        finally:
            proc.stdin.close()
    assert proc.returncode == 0
    emit("pass", timestamp=datetime.now(timezone.utc).isoformat())
