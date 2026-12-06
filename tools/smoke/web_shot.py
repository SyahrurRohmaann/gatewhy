#!/usr/bin/env python3
"""Boot the release gateway against a tiny config + fake upstream,
fetch every console page over HTTP, and print a one-line verdict
per route. Used to verify the embedded pages really serve."""
import json
import os
import subprocess
import sys
import tempfile
import time
import urllib.request
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import threading


class FakeUpstream(BaseHTTPRequestHandler):
    def do_POST(self):
        length = int(self.headers.get("Content-Length", "0"))
        self.rfile.read(length)
        body = json.dumps({
            "id": "cmpl-shot",
            "object": "chat.completion",
            "model": "fake-model-1",
            "choices": [{"index": 0, "message": {"role": "assistant", "content": "hi"}, "finish_reason": "stop"}],
            "usage": {"prompt_tokens": 5, "completion_tokens": 1, "total_tokens": 6},
        }).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *args):
        pass


def main():
    binary = sys.argv[1] if len(sys.argv) > 1 else "gateway/target/release/gateway.exe"
    upstream = ThreadingHTTPServer(("127.0.0.1", 0), FakeUpstream)
    uport = upstream.server_address[1]
    threading.Thread(target=upstream.serve_forever, daemon=True).start()

    with tempfile.TemporaryDirectory() as td:
        cfg_path = os.path.join(td, "config.toml")
        gw_port = 18099
        with open(cfg_path, "w") as f:
            f.write(f"""
[server]
host = "127.0.0.1"
port = {gw_port}
body_limit_mb = 16
[auth]
gateway_key = "gateway-secret"
[upstream]
base_url = "http://127.0.0.1:{uport}"
connect_timeout_secs = 5
request_timeout_secs = 30
max_retries = 0
[[pool.keys]]
name = "primary"
key = "sk-primary"
weight = 1
[models.aliases]
"fast" = "fake-model-1"
""")
        proc = subprocess.Popen(
            [binary, cfg_path],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        try:
            base = f"http://127.0.0.1:{gw_port}"
            deadline = time.time() + 15
            up = False
            while time.time() < deadline:
                try:
                    with urllib.request.urlopen(base + "/healthz", timeout=2) as r:
                        up = r.status == 200
                        break
                except Exception:
                    time.sleep(0.3)
            if not up:
                print("FAIL gateway did not come up")
                return 1
            ok = True
            # Console pages sit behind the login gate (console-login):
            # authenticate first, then fetch everything with the cookie.
            import http.cookiejar as _cj
            opener = urllib.request.build_opener(
                urllib.request.HTTPCookieProcessor(_cj.CookieJar())
            )
            login_body = urllib.parse.urlencode(
                {"token": "gateway-secret", "next": "/"}
            ).encode()
            with opener.open(base + "/login", data=login_body, timeout=5) as r:
                assert r.status == 200, f"login landed {r.status}"
            for path in ["/", "/pool", "/model", "/log", "/settings", "/providers",
                         "/providers/detail?deployment=x", "/deployments", "/profiles",
                         "/semantic", "/realtime", "/share",
                         "/assets/console.css", "/assets/console.js"]:
                try:
                    with opener.open(base + path, timeout=5) as r:
                        body = r.read()
                        status = r.status
                        ctype = r.headers.get("Content-Type", "")
                except Exception as e:
                    print(f"FAIL {path}: {e}")
                    ok = False
                    continue
                marker = "GATEWHY" if path.startswith("/assets/") is False else (
                    "gwBoot" if path.endswith(".js") else "--void")
                good = status == 200 and marker.encode() in body
                print(f"{'OK ' if good else 'FAIL'} {path} -> {status} {ctype} ({len(body)} bytes)")
                ok = ok and good
            print("WEB SHOT " + ("OK" if ok else "FAILED"))
            return 0 if ok else 1
        finally:
            proc.terminate()
            try:
                proc.wait(timeout=5)
            except Exception:
                proc.kill()


if __name__ == "__main__":
    sys.exit(main())
