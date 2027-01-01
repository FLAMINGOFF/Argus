import importlib.util
import unittest
from pathlib import Path

spec = importlib.util.spec_from_file_location(
    "identity", Path(__file__).parents[1] / "scripts/identity.py"
)
guard = importlib.util.module_from_spec(spec)
spec.loader.exec_module(guard)


class Gate(unittest.TestCase):
    def setUp(self):
        self.raw = (
            "tree abc\nauthor FLAMINGOFF <"
            + guard.MAIL
            + "> 1 +0000\ncommitter FLAMINGOFF <"
            + guard.MAIL
            + "> 1 +0000\n\nwork\n"
        )

    def test_history(self):
        guard.check_history([("a", self.raw)], False)
        with self.assertRaises(ValueError):
            guard.check_history(
                [("b", self.raw.replace("FLAMINGOFF", "someone", 1))], False
            )
        with self.assertRaises(ValueError):
            guard.check_history([("a", self.raw)], True)
        with self.assertRaises(ValueError):
            guard.check_history(
                [("c", self.raw.replace("committer FLAMINGOFF", "committer bot"))],
                False,
            )

    def test_trailers(self):
        for trailer in [
            "CO-auTHOred-by: X",
            " Co-Author: X",
            "Author: X",
            "Signed-off-by: Third Person",
        ]:
            with self.assertRaises(ValueError):
                guard.check_history([("c", self.raw + trailer)], False)

    def test_staging(self):
        guard.check_file("apps/client/index.ts", b"const value = 2")
        for name, data in [
            ("notes.txt", b"text"),
            ("docs/secret.env", b"text"),
            ("docs/demo.db", b"x"),
            ("docs/foo.md", b"sk-" + b"Q" * 44),
            ("apps/user.json", b"/Us" + b"ers/real/private"),
        ]:
            with self.assertRaises(ValueError):
                guard.check_file(name, data)

    def test_workflow(self):
        safe = b"permissions:\n  contents: read\nsteps:\n  - uses: actions/upload-artifact@v4"
        guard.check_file(".github/workflows/build.yml", safe)
        for extra in [
            b"git push",
            b"git commit",
            b"contents: write",
            b"uses: x/auto-commit@v1",
        ]:
            with self.assertRaises(ValueError):
                guard.check_file(".github/workflows/build.yml", safe + b"\n" + extra)

    def test_contributors(self):
        user = {"login": guard.LOGIN, "type": "User"}
        self.assertTrue(guard.sole([user]))
        for result in [[], [user, {"type": "Anonymous"}], [user, {"type": "Bot"}]]:
            self.assertFalse(guard.sole(result))


class RemoteGate(unittest.TestCase):
    """A local-only copy of the API contract. No Git or network writes."""

    def setUp(self):
        from unittest.mock import patch
        import contextlib
        import io

        self.out = io.StringIO()
        self.enterContext(contextlib.redirect_stdout(self.out))
        self.tip = "a" * 40
        self.head = self.tip
        self.user = dict(login=guard.LOGIN, type="User", id=guard.UID)
        self.repo = dict(
            owner=self.user, default_branch="main", permissions=dict(push=True)
        )
        self.committer = self.user
        self.snapshots = [[dict(self.user, contributions=2)]]
        self.attempts = 0
        self.enterContext(patch.object(guard, "git", side_effect=self.git))
        self.enterContext(patch.object(guard, "api", side_effect=self.api))
        self.delays = self.enterContext(patch.object(guard.time, "sleep"))

    def git(self, *args):
        return {
            ("ls-remote", "origin", "refs/heads/main"): self.tip + " refs/heads/main",
            ("rev-parse", "origin/main"): self.tip,
            ("rev-parse", "HEAD"): self.head,
            ("merge-base", self.tip, "HEAD"): self.tip,
            ("rev-list", self.tip): self.tip + "\n" + guard.BASE,
        }[args]

    def api(self, path, paginate=False):
        if path == "user":
            return self.user
        if path == "repos/" + guard.REPO:
            return self.repo
        if path.endswith("rules/branches/main"):
            return []
        if path.endswith("branches/main"):
            return {"protected": False, "commit": {"sha": self.tip}}
        if "/commits/" in path:
            sha = path.rsplit("/", 1)[-1]
            return {
                "sha": sha,
                "author": self.user,
                "committer": {"login": "web-flow"}
                if sha == guard.BASE
                else self.committer,
                "commit": {
                    "author": {"email": guard.MAIL},
                    "committer": {"email": guard.MAIL},
                    "verification": {"verified": True},
                },
            }
        self.assertTrue(paginate)
        self.assertTrue(path.endswith("contributors?anon=1&per_page=100"))
        self.attempts += 1
        return self.snapshots[min(self.attempts, len(self.snapshots)) - 1]

    def test_missing_push_or_unmapped_commit_stops_remote_work_only(self):
        self.repo["permissions"]["push"] = False
        with self.assertRaisesRegex(ValueError, "permission"):
            guard.remote()
        self.repo["permissions"]["push"] = True
        for self.committer in [None, {"login": "worker", "id": 3, "type": "Bot"}]:
            with self.assertRaisesRegex(ValueError, "unmapped committer"):
                guard.remote(True)
        self.assertEqual(self.attempts, 0)
        # Still able to check files for local, offline delivery.
        guard.check_file("docs/local.md", b"local archive")
        self.assertNotIn("delivery verified", self.out.getvalue())

    def test_unmerged_is_not_delivery(self):
        self.head = "b" * 40
        with self.assertRaisesRegex(ValueError, "delivery pending"):
            guard.remote(True)
        self.assertNotIn("delivery verified", self.out.getvalue())

    def test_cached_statistics_refresh_and_full_mapping(self):
        self.snapshots = [[], [dict(self.user, contributions=1)], *self.snapshots]
        guard.remote(True)
        self.assertEqual(self.attempts, 3)
        self.assertEqual(self.delays.call_count, 2)
        self.assertIn("delivery verified " + self.tip, self.out.getvalue())
        self.assertIn(
            "mapped " + self.tip + " FLAMINGOFF FLAMINGOFF", self.out.getvalue()
        )

    def test_pending_cache_is_bounded(self):
        self.snapshots = [[dict(self.user, contributions=1)]]
        with self.assertRaisesRegex(ValueError, "statistics cache pending"):
            guard.remote(True)
        self.assertEqual(self.attempts, 3)
        self.assertNotIn("delivery verified", self.out.getvalue())

    def test_extra_identity_blocks_even_if_following_response_is_clean(self):
        self.snapshots.insert(0, [self.user, {"type": "Anonymous"}])
        with self.assertRaisesRegex(ValueError, "unverified identity"):
            guard.remote(True)
        self.assertEqual(self.attempts, 1)

    def test_local_account_override(self):
        from unittest.mock import patch

        url = f"https://github.com/{guard.REPO}.git"

        def identity(*args):
            if args[0] == "remote":
                return url
            if args[0] == "var":
                return "unknown 1 +0000"
            self.fail("unverified account must stop the gate")

        with patch.object(guard, "git", side_effect=identity):
            with self.assertRaisesRegex(ValueError, "identity override"):
                guard.local()
        guard.check_file("tests/contract.py", b"assert True")
