"""A small made-up OpenID provider on this machine, for its own test account only. What it does next is in `mode`:
accept, refuse, wrong-state, wrong-nonce, wrong-key, no-code, error, hang (the page is left open)."""
import base64, hashlib, html, http.server, json, secrets, subprocess, threading, time, urllib.parse

b64 = lambda b: base64.urlsafe_b64encode(b).rstrip(b"=").decode()


class Provider:
    def __init__(self, work, port=21900):
        self.base, self.work, self.mode, self.codes, self.log = f"http://127.0.0.1:{port}", work, "accept", {}, []
        for n in ("good", "bad"):
            subprocess.run(["openssl", "genrsa", "-out", str(work / f"{n}.key"), "2048"], check=True, capture_output=True)
        mod = subprocess.run(["openssl", "rsa", "-in", str(work / "good.key"), "-noout", "-modulus"], check=True, capture_output=True, text=True).stdout
        self.n = b64(bytes.fromhex(mod.strip().split("=")[1]))
        self.person = dict(sub="person-1", email="tester@example.test", email_verified=True, name="Test Person", preferred_username="testperson")
        me = self

        class H(http.server.BaseHTTPRequestHandler):
            def log_message(self, *a):
                pass

            def out(self, code, body, kind="application/json", **head):
                body = body if isinstance(body, bytes) else (body if isinstance(body, str) else json.dumps(body)).encode()
                self.send_response(code)
                self.send_header("Content-Type", kind)
                self.send_header("Content-Length", str(len(body)))
                for k, v in head.items():
                    self.send_header(k, v)
                self.end_headers()
                self.wfile.write(body)

            def do_GET(self):
                u = urllib.parse.urlparse(self.path)
                q = dict(urllib.parse.parse_qsl(u.query))
                me.log.append(u.path)
                if u.path == "/.well-known/openid-configuration":
                    self.out(200, dict(issuer=me.base, authorization_endpoint=me.base + "/authorize", token_endpoint=me.base + "/token", jwks_uri=me.base + "/keys"))
                elif u.path == "/keys":
                    self.out(200, dict(keys=[dict(kty="RSA", kid="k1", alg="RS256", use="sig", n=me.n, e="AQAB")]))
                elif u.path == "/authorize":
                    q.pop("prompt", None)
                    form = "".join(f'<input type=hidden name="{html.escape(k)}" value="{html.escape(v)}">' for k, v in q.items())
                    self.out(200, f"<title>Live check provider</title><body style='font:20px sans-serif;padding:3em'><h1>Live check provider</h1><p>Test account only.</p><form action=/answer>{form}<button name=go value=yes>Let in</button> <button name=go value=no>Refuse</button></form>", "text/html; charset=utf-8")
                elif u.path == "/answer":
                    to, state = q["redirect_uri"], q["state"]
                    mode = "refuse" if q.get("go") == "no" else me.mode
                    a = dict(state=state)
                    if mode == "refuse":
                        a.update(error="access_denied", error_description="the person said no")
                    elif mode == "error":
                        a.update(error="server_error")
                    elif mode == "no-code":
                        pass
                    else:
                        code = secrets.token_urlsafe(12)
                        me.codes[code] = (q, mode)
                        a["code"] = code
                    if mode == "wrong-state":
                        a["state"] = secrets.token_urlsafe(32)
                    self.out(302, "", "text/plain", Location=to + "?" + urllib.parse.urlencode(a))
                else:
                    self.out(404, {})

            def do_POST(self):
                f = dict(urllib.parse.parse_qsl(self.rfile.read(int(self.headers["Content-Length"])).decode()))
                me.log.append(self.path)
                q, mode = me.codes.pop(f.get("code", ""), (None, None))
                if not q:
                    return self.out(400, dict(error="invalid_grant"))
                if b64(hashlib.sha256(f["code_verifier"].encode()).digest()) != q["code_challenge"]:
                    return self.out(400, dict(error="invalid_grant", error_description="PKCE"))
                now = int(time.time())
                c = dict(me.person, iss=me.base, aud=q["client_id"], iat=now, exp=now + 300, nonce="other" if mode == "wrong-nonce" else q["nonce"])
                h = b64(json.dumps(dict(alg="RS256", kid="k1")).encode()) + "." + b64(json.dumps(c).encode())
                s = subprocess.run(["openssl", "dgst", "-sha256", "-sign", str(me.work / ("bad.key" if mode == "wrong-key" else "good.key"))], input=h.encode(), capture_output=True, check=True).stdout
                self.out(200, dict(id_token=h + "." + b64(s), access_token="x", token_type="Bearer"))

        self.srv = http.server.ThreadingHTTPServer(("127.0.0.1", port), H)
        threading.Thread(target=self.srv.serve_forever, daemon=True).start()
