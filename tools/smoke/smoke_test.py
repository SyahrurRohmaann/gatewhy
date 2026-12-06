#!/usr/bin/env python3
"""Load/smoke test for the Gatewhy container (roadmap Tahap 1 poin 10).

Starts the built Docker image with a loopback fake upstream config,
waits for /healthz, exercises /v1/models and one chat completion
through a stub upstream running inside the same script's companion
process, then sends a small fixed number of concurrent requests and
reports throughput/latency. Exits non-zero on any failure.

Usage:
    python3 tools/smoke/smoke_test.py --image gatewhy:ci
    python3 tools/smoke/smoke_test.py --binary gateway/target/release/gateway
"""
import argparse
import concurrent.futures
import json
import os
import statistics
import subprocess
import sys
import tempfile
import threading
import time
import urllib.error
import urllib.request
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer


class FakeUpstream(BaseHTTPRequestHandler):
    def do_POST(self):  # noqa: N802 (http.server naming)
        length = int(self.headers.get("Content-Length", "0"))
        self.rfile.read(length)
        body = json.dumps({
            "id": "cmpl-smoke",
            "object": "chat.completion",
            "model": "fake-model-1",
            "choices": [{"index": 0, "message": {"role": "assistant", "content": "hi"},
                         "finish_reason": "stop"}],
            "usage": {"prompt_tokens": 5, "completion_tokens": 1, "total_tokens": 6},
        }).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *args):  # keep output clean
        pass


def http(method, url, body=None, headers=None, timeout=10):
    data = json.dumps(body).encode() if body is not None else None
    req = urllib.request.Request(url, data=data, method=method)
    req.add_header("Content-Type", "application/json")
    for k, v in (headers or {}).items():
        req.add_header(k, v)
    with urllib.request.urlopen(req, timeout=timeout) as resp:
        return resp.status, resp.read()


def wait_health(base, attempts=40):
    for _ in range(attempts):
        try:
            status, _ = http("GET", f"{base}/healthz", timeout=2)
            if status == 200:
                return True
        except Exception:
            pass
        time.sleep(0.25)
    return False


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--image", help="docker image tag to run")
    ap.add_argument("--binary", help="path to a locally built gateway binary")
    ap.add_argument("--requests", type=int, default=50)
    ap.add_argument("--concurrency", type=int, default=5)
    args = ap.parse_args()
    if bool(args.image) == bool(args.binary):
        ap.error("exactly one of --image or --binary is required")

    upstream = ThreadingHTTPServer(("127.0.0.1", 0), FakeUpstream)
    upstream_url = f"http://127.0.0.1:{upstream.server_address[1]}"
    threading.Thread(target=upstream.serve_forever, daemon=True).start()

    config = f"""
[server]
host = "127.0.0.1"
port = 0
[auth]
gateway_key = "env:GATEWAY_KEY"
[upstream]
base_url = "{upstream_url}"
connect_timeout_secs = 5
request_timeout_secs = 30
max_retries = 0
[[pool.keys]]
name = "smoke"
key = "env:UPSTREAM_KEY_1"
weight = 1
[models.aliases]
"smoke-model" = "fake-model-1"
[health]
probe_interval_secs = 10
"""
    env = dict(os.environ, GATEWAY_KEY="smoke-gateway", UPSTREAM_KEY_1="sk-smoke")
    procs = []
    try:
        with tempfile.TemporaryDirectory() as td:
            cfg_path = os.path.join(td, "config.toml")
            port_path = os.path.join(td, "port")
            with open(cfg_path, "w") as f:
                f.write(config)

            # Pick a free port dynamically so leftover processes from a
            # previous run can never collide with this one.
            import socket as _sock
            with _sock.socket() as s:
                s.bind(("127.0.0.1", 0))
                free_port = s.getsockname()[1]

            if args.image:
                cfg_port = cfg_path + ".docker"
                with open(cfg_port, "w") as f:
                    f.write(config.replace("port = 0", f"port = {free_port}"))
                proc = subprocess.Popen(
                    ["docker", "run", "--rm", "--network", "host",
                     "-v", f"{cfg_port}:/etc/gatewhy/config.toml:ro",
                     "-e", "GATEWAY_KEY=smoke-gateway",
                     "-e", "UPSTREAM_KEY_1=sk-smoke",
                     args.image],
                    env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                )
                base = f"http://127.0.0.1:{free_port}"
            else:
                cfg_port = cfg_path + ".bin"
                with open(cfg_port, "w") as f:
                    f.write(config.replace("port = 0", f"port = {free_port}"))
                proc = subprocess.Popen(
                    [args.binary, cfg_port],
                    env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                )
                base = f"http://127.0.0.1:{free_port}"
            procs.append(proc)

            if not wait_health(base):
                print("FAIL: gateway did not become healthy (logs suppressed; run binary manually to debug)", file=sys.stderr)
                return 1

            headers = {"Authorization": "Bearer smoke-gateway"}
            status, models = http("GET", f"{base}/v1/models", headers=headers)
            assert status == 200 and b"smoke-model" in models, (status, models)
            print("models OK")

            payload = {"model": "smoke-model",
                       "messages": [{"role": "user", "content": "hi"}]}
            status, body = http("POST", f"{base}/v1/chat/completions",
                                 body=payload, headers=headers)
            assert status == 200 and b'"model":"smoke-model"' in body.replace(b" ", b""), (status, body)
            print("chat OK")

            latencies = []
            errors = 0

            def one(_):
                t0 = time.perf_counter()
                try:
                    s, _ = http("POST", f"{base}/v1/chat/completions",
                                body=payload, headers=headers, timeout=15)
                    latencies.append(time.perf_counter() - t0)
                    return s == 200
                except Exception:
                    latencies.append(time.perf_counter() - t0)
                    return False

            started = time.perf_counter()
            with concurrent.futures.ThreadPoolExecutor(max_workers=args.concurrency) as ex:
                results = list(ex.map(one, range(args.requests)))
            elapsed = time.perf_counter() - started
            errors = results.count(False)
            latencies.sort()
            p95 = latencies[int(0.95 * len(latencies)) - 1] if latencies else 0.0
            print(f"load: {args.requests} reqs, concurrency={args.concurrency}, "
                  f"errors={errors}, elapsed={elapsed:.2f}s, "
                  f"rps={args.requests / max(elapsed, 1e-9):.1f}, "
                  f"median={statistics.median(latencies) * 1000:.1f}ms, "
                  f"p95={p95 * 1000:.1f}ms")
            if errors:
                print("FAIL: load errors present", file=sys.stderr)
                return 1
            print("SMOKE OK")
            return 0
    finally:
        for p in procs:
            p.terminate()
            try:
                p.wait(timeout=5)
            except subprocess.TimeoutExpired:
                p.kill()
        upstream.shutdown()


if __name__ == "__main__":
    raise SystemExit(main())
