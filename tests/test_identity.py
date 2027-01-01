import importlib.util
import unittest
from pathlib import Path

spec = importlib.util.spec_from_file_location("identity", Path(__file__).parents[1] / "scripts/identity.py")
guard = importlib.util.module_from_spec(spec)
spec.loader.exec_module(guard)


class Gate(unittest.TestCase):
    def setUp(self):
        self.raw = ("tree abc\nauthor FLAMINGOFF <" + guard.MAIL +
                    "> 1 +0000\ncommitter FLAMINGOFF <" + guard.MAIL + "> 1 +0000\n\nwork\n")

    def test_history(self):
        guard.check_history([("a", self.raw)], False)
        with self.assertRaises(ValueError):
            guard.check_history([("b", self.raw.replace("FLAMINGOFF", "someone", 1))], False)
        with self.assertRaises(ValueError):
            guard.check_history([("a", self.raw)], True)
        with self.assertRaises(ValueError):
            guard.check_history([("c", self.raw.replace("committer FLAMINGOFF", "committer bot"))], False)

    def test_trailers(self):
        for trailer in ["CO-auTHOred-by: X", " Co-Author: X", "Author: X", "Signed-off-by: Third Person"]:
            with self.assertRaises(ValueError):
                guard.check_history([("c", self.raw + trailer)], False)

    def test_staging(self):
        guard.check_file("apps/client/index.ts", b"const value = 2")
        for name, data in [("notes.txt", b"text"), ("docs/secret.env", b"text"),
                           ("docs/demo.db", b"x"), ("docs/foo.md", b"sk-" + b"Q" * 44),
                           ("apps/user.json", b"/Us" + b"ers/real/private")]:
            with self.assertRaises(ValueError):
                guard.check_file(name, data)

    def test_workflow(self):
        safe = b"permissions:\n  contents: read\nsteps:\n  - uses: actions/upload-artifact@v4"
        guard.check_file(".github/workflows/build.yml", safe)
        for extra in [b"git push", b"git commit", b"contents: write", b"uses: x/auto-commit@v1"]:
            with self.assertRaises(ValueError):
                guard.check_file(".github/workflows/build.yml", safe + b"\n" + extra)

    def test_contributors(self):
        user = {"login": guard.LOGIN, "type": "User"}
        self.assertTrue(guard.sole([user]))
        for result in [[], [user, {"type": "Anonymous"}], [user, {"type": "Bot"}]]:
            self.assertFalse(guard.sole(result))
