"""Real HTTP and PostgreSQL acceptance checks. No account, network or payment required."""
from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager
from datetime import datetime, timezone
import json
import os
from pathlib import Path
import secrets
import socket
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.parse
import urllib.request
import uuid

from oidc_stub import Provider, challenge
import openapi_contract

ROOT = Path(__file__).resolve().parents[1]
BINARY = ROOT / "target" / os.getenv("ARGUS_PROFILE", "debug") / "argus-server"
OPENER = urllib.request.build_opener(urllib.request.ProxyHandler({}))


def request_id():
    return str(uuid.uuid4())


def command(*args, env=None, check=True):
    result = subprocess.run(args, env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    if check and result.returncode:
        raise AssertionError((Path(args[0]).name, result.returncode, result.stderr[:300]))
    return result


def db_url(dsn, db):
    if "://" in dsn:
        u = urllib.parse.urlsplit(dsn)
        assert u.hostname in ("localhost", "127.0.0.1", "::1") and u.path == "/argus_test"
        return u._replace(path="/" + db).geturl()
    assert "host=/" in dsn and dsn.endswith("dbname=argus_test")
    assert dsn.count("host=") == 1 and "hostaddr=" not in dsn
    return dsn.removesuffix("argus_test") + db


def sql(db, statement, check=True):
    return command("psql", "-X", "-v", "ON_ERROR_STOP=1", "-At", db,
                   "-c", statement, check=check)


@contextmanager
def isolated_database():
    dsn = os.environ["ARGUS_TEST_DATABASE_URL"]
    name = "argus_case_" + uuid.uuid4().hex
    db = db_url(dsn, name)
    sql(dsn, "CREATE DATABASE " + name)
    try:
        yield db
    finally:
        # Only our randomly named database, never a configured database.
        sql(dsn, "DROP DATABASE " + name + " WITH (FORCE)")


def config(db, provider):
    with socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        port = listener.getsockname()[1]
    return dict(os.environ, ARGUS_DATABASE_URL=db, ARGUS_BIND="127.0.0.1:" + str(port),
                ARGUS_OIDC_ISSUER=provider.base, ARGUS_OIDC_CLIENT_ID=provider.client,
                ARGUS_OIDC_AUTHORIZATION=provider.base + "/authorize",
                ARGUS_OIDC_TOKEN=provider.base + "/token", ARGUS_OIDC_JWKS=provider.base + "/keys",
                ARGUS_ALLOW_LOOPBACK_OIDC="1", ARGUS_WORKER="paused")


@contextmanager
def serve(env):
    process = subprocess.Popen([BINARY, "serve"], env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    base = "http://" + env["ARGUS_BIND"] + "/v1"
    try:
        end = time.monotonic() + 10
        while time.monotonic() < end:
            if process.poll() is not None:
                raise AssertionError("service exited " + process.stderr.read().decode()[:200])
            try:
                with OPENER.open(base + "/health", timeout=1) as r:
                    assert json.load(r)["status"] == "ok"
                    break
            except urllib.error.URLError:
                time.sleep(.04)
        else:
            raise AssertionError("readiness timeout")
        yield base
    finally:
        process.terminate()
        out, err = process.communicate(timeout=5)
        assert b"SecretMarker" not in out + err and b"Bearer " not in out + err
        assert b"panicked" not in err


class Client:
    def __init__(self, base, team=None, token=None):
        self.base, self.team, self.token = base, team, token

    def call(self, path, data=None, status=200, method=None, workspace=None):
        headers = {}
        if self.token:
            headers["Authorization"] = "Bearer " + self.token
        if workspace or self.team:
            headers["X-Argus-Workspace"] = workspace or self.team
        body = None
        if data is not None:
            headers["Content-Type"] = "application/json"
            body = json.dumps(data).encode()
        req = urllib.request.Request(self.base + path, body, headers=headers, method=method)
        try:
            with OPENER.open(req, timeout=20) as r:
                code, result = r.status, json.load(r)
        except urllib.error.HTTPError as e:
            code = e.code
            result = json.loads(e.read())
        assert code == status, (path, status, code, result.get("code"), result.get("trace_id"))
        openapi_contract.check(req.get_method(), path, data, code, result)
        if status >= 400:
            assert {"code", "retryable", "message_key", "trace_id"} <= result.keys()
            assert "SecretMarker" not in str(result)
        return result

    def post(self, path, data=None, status=200, **kwargs):
        return self.call(path, {"request_id": request_id(), **(data or {})}, status, **kwargs)

    def member(self, subject, role="reader", admin=False, export=False, active=True, status=200):
        return self.post("/members", dict(subject=subject, role=role, admin=admin,
                                          can_export=export, active=active), status)

    def login(self, provider, who, claims=None, status=200):
        verifier = secrets.token_urlsafe(48)
        grant = self.post("/auth/challenge", dict(redirect_uri="http://127.0.0.1:48930/callback",
                                                  code_challenge=challenge(verifier)))
        code, _ = provider.authorize(grant["authorization_url"], who, claims)
        params = dict(challenge_id=grant["challenge_id"], code=code, verifier=verifier)
        session = self.post("/auth/session", params, status)
        self.post("/auth/session", params, 401)
        if status == 200:
            self.token = session["token"]
            assert len(self.token) >= 43 and who == session["subject"]
        return self

    def preview(self, stream, export=True, status=200):
        return self.post("/imports/preview", dict(format="stream", input=json.dumps(stream),
                                                  allow_exchange=export), status)

    def ingest(self, stream, export=True):
        p = self.preview(stream, export)
        assert p["articles"] + p["components"] > 0
        self.post("/imports/commit", dict(preview_id=p["id"], hash="f"*64), 409)
        req = dict(preview_id=p["id"], hash=p["hash"], request_id=request_id())
        saved = self.post("/imports/commit", req)
        assert saved == self.post("/imports/commit", req)
        self.post("/imports/commit", {**req, "hash": "0"*64}, 409)
        return saved


def stream(code, product):
    raw = json.loads((ROOT / "examples" / "offline.json").read_text())
    raw["advisory_id"] = code
    raw["product"] = product
    for row in raw["events"]:
        for field in ("published_at", "observed_at"):
            if field in row:
                row[field] = row[field].replace("2026-", "2024-")
    raw["events"][-2]["signals"] = {"kev": True}
    raw["events"][-2]["text"] += " SecretMarker"
    return raw


def init(env, subject):
    return json.loads(command(BINARY, "init", env=dict(env, ARGUS_TEAM_NAME="Same project",
                                                       ARGUS_ADMIN_SUB=subject)).stdout)["workspace"]


def team_checks(base, db, oidc, a, b):
    guest = Client(base, a)
    assert guest.call("/health")["schema"]==1
    guest.call("/events", status=401)
    for invalid in [{"iss": "https://incorrect.invalid"}, {"aud": "wrong"},
                    {"exp": 12345}, {"nonce": "wrong"}, {"iat": int(time.time())+300}]:
        guest.login(oidc, "owner", invalid, 401)
    guest.login(oidc, "unknown", None, 403)
    login = lambda who: Client(base, a).login(oidc, who)
    admin = login("owner")
    root_b = Client(base, b).login(oidc, "other")
    assert [w["id"] for w in admin.call("/workspaces")["items"]] == [a]
    admin.member("owner", active=False, status=409)
    admin.member("reader", export=True, status=400)
    admin.member("reader")
    admin.member("author", "analyst", export=True)
    admin.member("reviewer", "reviewer", export=True)
    admin.member("reviewer2", "reviewer")
    assert len(admin.call("/members")["items"]) == 5
    assert len(root_b.call("/members")["items"]) == 1
    root_b.member("other", "analyst", admin=True, export=True)
    reader, author, review, second = map(login, ["reader", "author", "reviewer", "reviewer2"])
    print("PASS OIDC signature, issuer, audience, expiry, nonce, iat, single use, memberships")
    for who in [reader, author, review]:
        who.member("unauthorized", "analyst", status=403)
        who.call("/members", status=403)
        who.post("/budget", {"daily": 10, "monthly": 100}, 403)
        who.post("/sources/kev", {"enabled": True}, 403)
        who.call("/audit", status=403)
        who.call("/audit", {}, 405, method="DELETE")
    admin.post("/budget", {"daily": 10, "monthly": 100})
    assert admin.call("/budget")["monthly"] == 100
    admin.call("/members", {"subject": "no-id"}, 400)
    author.post("/imports/preview", {"role": "admin"}, 400)
    assert any(item["config"]["id"]=="kev" for item in admin.call("/sources")["items"])
    admin.post("/sources/kev", {"enabled": False})
    admin.post("/sources/kev/sync", {}, 409)
    admin.call("/audit", {}, 405, method="DELETE")
    admin.post("/sources/kev", {"enabled": True})
    sync_id = {"request_id": request_id()}
    job = admin.post("/sources/kev/sync", sync_id)
    assert admin.post("/sources/kev/sync", sync_id) == job
    job_path = "/jobs/" + job["job_id"]
    assert reader.call(job_path)["status"] == "queued"
    root_b.call(job_path, status=404)
    author.post(job_path + "/cancel", {}, 403)
    admin.post(job_path + "/cancel")
    retry = admin.post(job_path + "/retry")
    assert retry["job_id"] != job["job_id"]
    admin.post("/sources/kev", {"enabled": False})
    assert admin.call("/jobs/" + retry["job_id"])["status"] == "cancelled"
    print("PASS source queue, idempotent sync, cross-tenant denial, manual retry, cancellation")
    private = stream("TEAM-X", "Cedar A")
    other = stream("TEAM-X", "Maple B")
    now_fixed = private["events"].pop()
    admin.preview(private, status=403)
    reader.preview(private, status=403)
    root_b.ingest(other)
    saved = author.ingest(private)
    assert saved["added"] == 5 and saved["components"] == 2
    assert author.ingest(private)["added"] == 0
    print("PASS separate admin flags, forbidden writes, member/source/budget matrix, preview hash and idempotency")
    for client in [reader, author, review, admin]:
        result = client.call("/events")
        assert result["coverage"] == len(result["items"]) == 1
        assert result["items"][0]["product"] == "Cedar A"
        assert client.call("/events?query=Maple")["items"] == []
        for path in ["/events?query=Maple", "/events", "/events/TEAM-X",
                     "/events/TEAM-X/diff?from_revision=adv-v1&to_revision=adv-v2",
                     "/tasks", "/graph?seed=TEAM-X&depth=1&limit=120",
                     "/reports", "/evidence/adv-v2", "/jobs"]:
            assert "Maple B" not in str(client.call(path))
            client.call(path, status=403, workspace=b)
        client.post("/reports/any/export", {}, 403, workspace=b)
    graph = author.call("/graph?seed=TEAM-X&depth=1&limit=3")
    assert graph["truncated"] and 1 < len(graph["nodes"]) <= 3
    assert len(graph["edges"]) <= 240
    diff = reader.call("/events/TEAM-X/diff?from_revision=adv-v1&to_revision=adv-v2")
    assert "4.8.4" in str(diff["fields"]) and diff["tasks"]
    assert reader.call("/events?query=Cedar&product=Cedar&source=vendor")["items"]
    preview = review.preview(dict(private, events=[now_fixed]))
    author.post("/imports/commit", dict(preview_id=preview["id"], hash=preview["hash"]), 404)
    reader.post("/analysis", {"evidence_ids": ["adv-v2"]}, 403)
    analysis = author.post("/analysis", {"evidence_ids": ["adv-v2"], "policy": "preview", "locale": "en"})
    assert not analysis["cloud"] and "SecretMarker" not in str(analysis)
    print("PASS team scoping including identical identifiers, detail, search, counts, graph, projection, preview, export and files")
    task = next(t for t in author.call("/tasks")["items"] if t["platform"] == "macos")
    assert task["outstanding"] and task["priority"] == "P0"
    path = "/tasks/" + task["id"] + "/transition"
    assert reader.call("/tasks/"+task["id"])["task"]["row_version"]==task["row_version"]
    req = dict(expected_version=task["row_version"], action="claim", reason="SecretMarker",
               evidence_refs=[task["advisory_ref"]])
    reader.post(path, req, 403)
    admin.post(path, req, 403)
    author.post(path, dict(req, evidence_refs=["invalid"]), 400)
    author.post(path, dict(req, role="admin"), 400)
    def claim(client):
        try:
            return client.post(path, req)
        except AssertionError as e:
            assert e.args[0][2:4] == (409, "version_conflict"), e
            return None
    with ThreadPoolExecutor(2) as pool:
        attempts = list(pool.map(claim, [review, second]))
    assert sum(t is not None for t in attempts) == 1
    active = next(x for x in attempts if x)["task"]
    conflict = second.post(path, req, 409)
    assert conflict["details"]["current"]["row_version"] == active["row_version"]
    proposal = dict(req, action="submit", expected_version=active["row_version"])
    pending = review.post(path, proposal)["task"]
    assert pending["state"] == "pending_verification" and pending["submitted_by"] == "reviewer"
    approval = dict(req, action="approve", expected_version=pending["row_version"])
    review.post(path, approval, 403)
    author.post(path, approval, 403)
    second.post(path, approval, 409)
    admin.member("reviewer2", "reviewer", active=False)
    second.call("/tasks", status=403)
    second.post(path, approval, 403)
    review.post("/imports/commit", dict(preview_id=preview["id"], hash=preview["hash"]))
    task = next(t for t in review.call("/tasks")["items"] if t["platform"] == "macos")
    assert task["state"] == "pending_verification" and task["review_ready"]
    assert task["review_blocked"] and task["submitted_by"] == "reviewer"
    approval.update(expected_version=task["row_version"],
                    evidence_refs=[task["advisory_ref"], task["inventory_ref"]])
    review.post(path, approval, 403)
    admin.member("reviewer2", "reviewer")
    second.post(path, approval, 403)
    second = login("reviewer2")
    approved = second.post(path, approval)
    assert approved["task"]["state"] == "verified" and approved["audit_id"]
    review.post(path, proposal, 409)
    assert not next(t for t in reader.call("/tasks")["items"] if t["platform"] == "macos")["outstanding"]
    print("PASS simultaneous writes 1 accepted / 1 conflict, revoke, independent approval, pending until fixed evidence")
    reader.post("/notes", dict(reference="adv-v2", text="SecretMarker"), 403)
    author.post("/notes", dict(reference="adv-v2", text="SecretMarker"))
    assert "SecretMarker" in reader.call("/events/TEAM-X")["notes"][0]["text"]
    snap = reader.call("/events")["snapshot_id"]
    payload = dict(kind="summary", locale="en", period="all", snapshot_id=snap)
    report = author.post("/reports", payload)
    rid = report["id"]
    assert reader.call("/reports/"+rid)["references"]
    report_path = "/reports/" + rid + "/export"
    for user in [reader, admin, second]:
        user.post(report_path, {}, 403)
    for user in [review, author]:
        redacted = user.post(report_path, {})
        assert redacted["digest"] and "SecretMarker" not in str(redacted) and "Maple" not in str(redacted)
    root_b.post(report_path, {}, 404)
    admin.member("author", "analyst", export=False)
    author.post(report_path, {}, 403)
    admin.member("author", "analyst", export=True)
    extra = stream("TEAM-Z", "Pine C")
    for i,row in enumerate(extra["events"]):
        row["evidence_id"] = "z-" + str(i)
    author.ingest(extra, False)
    reader.call("/events/TEAM-X/diff?from_revision=adv-v1&to_revision=z-1", status=404)
    author.post("/reports", payload, 409)
    result = author.call("/events?limit=1")
    suffix = "&cursor=" + urllib.parse.quote(result["next"])
    next_page = author.call("/events?limit=1" + suffix)
    assert result["items"][0]["id"] != next_page["items"][0]["id"] and next_page["next"] is None
    author.call("/events?limit=1&query=Cedar" + suffix, status=409)
    root_b.call("/events?limit=1" + suffix, status=409)
    print("PASS annotations, scoped report export, grant revocation, revision guards, query and tenant cursor binding")
    assert admin.call("/audit")["items"]
    audit = admin.post("/audit/export", {})
    assert len(audit["items"]) >= 20
    for row in audit["items"]:
        assert {"id","at","actor","object","operation","result"} <= set(row)
    for key in ["SecretMarker", author.token, "Maple B", "Cedar A", "unauthorized"]:
        assert key not in str(audit)
    for op in ["login", "members", "imports.commit", "tasks.transition", "reports.export"]:
        assert any(row["operation"] == op for row in audit["items"]), op
    assert any(row["result"] == "access_denied" for row in audit["items"])
    print("SAMPLE", json.dumps(next(row for row in audit["items"] if row["result"]=="access_denied"), sort_keys=True))
    denied = sql(db, "UPDATE argus_audit SET result='changed'", check=False)
    assert denied.returncode and "append-only" in denied.stderr
    assert sql(db, "DELETE FROM argus_audit", check=False).returncode
    reader.post("/auth/logout")
    reader.call("/events", status=401)
    print("PASS audit retained, append-only trigger, redaction and session termination")
    openapi_contract.assert_coverage()
    return reader.token


def main():
    assert __debug__, "run without -O (assertions are mandatory)"
    print("Argus team contracts",datetime.now(timezone.utc).isoformat(), flush=True)
    missing = command(BINARY, "serve", env={k:v for k,v in os.environ.items() if not k.startswith("ARGUS_")}, check=False)
    assert missing.returncode and "ARGUS_DATABASE_URL" in missing.stderr
    with Provider() as oidc, isolated_database() as db, isolated_database() as recovery, tempfile.TemporaryDirectory() as directory:
        env = config(db, oidc)
        command(BINARY, "migrate", env=env)
        command(BINARY, "migrate", env=env)
        a, b = init(env, "owner"), init(env, "other")
        assert a != b
        with serve(env) as base:
            team_checks(base, db, oidc, a, b)
            old_token = Client(base, a).login(oidc, "owner").token
            before = json.loads(command(BINARY, "verify", env=env).stdout)
        target = Path(directory) / "team copy.dump"
        command(sys.executable, ROOT / "deploy" / "database.py", "backup", target, env=env)
        restore = config(recovery, oidc)
        command(sys.executable, ROOT / "deploy" / "database.py", "restore-empty", target, env=restore)
        assert command(sys.executable, ROOT / "deploy" / "database.py", "restore-empty", target, env=restore,check=False).returncode
        after = json.loads(command(BINARY, "verify", env=restore).stdout)
        assert before == after
        with serve(restore) as base:
            Client(base,a,old_token).call("/events",status=401)
            owner = Client(base,a).login(oidc,"owner")
            assert len(owner.call("/events")["items"]) == 2
            assert len(owner.call("/members")["items"]) == 5
            reader = Client(base,a).login(oidc,"reader")
            reader.call("/events",workspace=b,status=403)
            assert next(t for t in reader.call("/tasks")["items"] if t["event_id"]=="TEAM-X" and t["platform"]=="macos")["state"] == "verified"
        print("PASS backup, clean restore, no overwrite, old session invalid, data digest",json.dumps(after,sort_keys=True))


if __name__=="__main__":
    main()
