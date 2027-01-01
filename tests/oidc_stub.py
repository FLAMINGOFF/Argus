"""Ephemeral issuer for Argus tests. All endpoints and accounts are local."""
import base64
import hashlib
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
from pathlib import Path
import secrets
import subprocess
import tempfile
import threading
import time
import urllib.parse


def b64(data):
    return base64.urlsafe_b64encode(data).decode().rstrip("=")


def challenge(verifier):
    return b64(hashlib.sha256(verifier.encode("ascii")).digest())


def obj(data):
    return b64(json.dumps(data, separators=(",", ":")).encode("utf-8"))


class Provider:
    def __init__(self):
        self.dir = tempfile.TemporaryDirectory(prefix="argus-issuer-")
        self.key = str(Path(self.dir.name) / "temporary")
        subprocess.run(["openssl", "genpkey", "-algorithm", "RSA", "-pkeyopt",
                        "rsa_keygen_bits:2048", "-out", self.key], check=True, stderr=subprocess.PIPE)
        modulus = subprocess.check_output(["openssl", "rsa", "-in", self.key, "-noout", "-modulus"])
        self.jwk = dict(kty="RSA", use="sig", alg="RS256", kid="ephemeral",
                        n=b64(bytes.fromhex(modulus.split(b"=")[1].decode())), e="AQAB")
        self.codes = {}
        self.desktop_signins = []
        self.server = ThreadingHTTPServer(("127.0.0.1", 0), self.handler())
        self.base = "http://127.0.0.1:" + str(self.server.server_port)
        self.client = "argus-desktop-test"

    def __enter__(self):
        threading.Thread(target=self.server.serve_forever, daemon=True).start()
        return self

    def __exit__(self, *args):
        self.server.shutdown()
        self.server.server_close()
        self.dir.cleanup()

    def authorize(self, address, subject, override=None):
        parsed = urllib.parse.urlsplit(address)
        assert address.startswith(self.base + "/authorize?")
        query = dict(urllib.parse.parse_qsl(parsed.query))
        assert query["client_id"] == self.client and query["response_type"] == "code"
        assert query["scope"] == "openid" and query["code_challenge_method"] == "S256"
        assert len(query["nonce"]) >= 32 and len(query["state"]) >= 32
        assert query["redirect_uri"].startswith("http://127.0.0.1:")
        code = secrets.token_urlsafe(32)
        self.codes[code] = (subject, query, override or {})
        return code, query

    def issue(self, form):
        grant = self.codes.pop(form.get("code"), None)
        if not grant:
            return None
        who, params, override = grant
        if not (challenge(form["code_verifier"]) == params["code_challenge"]
                and form["client_id"] == self.client
                and form["redirect_uri"] == params["redirect_uri"]
                and form["grant_type"] == "authorization_code"):
            return None
        now = int(time.time())
        claims = dict(sub=who, iss=self.base, aud=self.client, iat=now, exp=now+600,
                      nonce=params["nonce"], auth_time=now)
        claims.update(override)
        payload = obj(dict(alg="RS256", kid="ephemeral", typ="JWT")) + "." + obj(claims)
        signature = subprocess.check_output(["openssl", "dgst", "-sha256", "-sign", self.key],
                                            input=payload.encode())
        return dict(id_token=payload + "." + b64(signature), token_type="Bearer",
                    access_token=secrets.token_urlsafe(32), expires_in=600)

    def handler(provider):
        class Handler(BaseHTTPRequestHandler):
            def log_message(self, *args):
                pass

            def send(self, code, data):
                doc = json.dumps(data).encode()
                self.send_response(code)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(doc)))
                self.end_headers()
                self.wfile.write(doc)

            def do_GET(self):
                if self.path.startswith("/authorize?") and provider.desktop_signins:
                    code, query = provider.authorize(provider.base+self.path, provider.desktop_signins.pop(0))
                    self.send_response(302)
                    self.send_header("Location", query["redirect_uri"] + "?" + urllib.parse.urlencode(
                        {"code": code, "state": query["state"]}))
                    self.end_headers()
                elif self.path == "/keys":
                    self.send(200, {"keys": [provider.jwk]})
                else:
                    self.send(404, {"error": "unknown_endpoint"})

            def do_POST(self):
                if self.path == "/token":
                    data = self.rfile.read(int(self.headers["content-length"])).decode()
                    reply = provider.issue(dict(urllib.parse.parse_qsl(data)))
                    if reply:
                        self.send(200, reply)
                    else:
                        self.send(400, {"error": "invalid_grant"})
                else:
                    self.send(404, {"error": "unknown_endpoint"})
        return Handler
