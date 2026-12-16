"""Collect actual host observations for the offline transport matrix."""
import concurrent.futures
import http.client
import json
import platform
import socket
import subprocess
import sys
from pathlib import Path


def serve(listener, wire):
    listener.settimeout(5)
    with listener.accept()[0] as client:
        client.settimeout(5)
        request = b""
        while b"\r\n\r\n" not in request:
            data = client.recv(4096)
            if not data or len(request) > 8192:
                raise ValueError("incomplete request")
            request += data
        client.sendall(wire.encode("ascii"))


def reference(wire):
    with socket.socket(socket.AF_INET) as listener, concurrent.futures.ThreadPoolExecutor(1) as pool:
        listener.bind(("127.0.0.1", 0))
        listener.listen(1)
        future = pool.submit(serve, listener, wire)
        conn = http.client.HTTPConnection(*listener.getsockname(), timeout=5)
        try:
            conn.request("GET", "/")
            with conn.getresponse() as response:
                try:
                    body = response.read().decode()
                except http.client.IncompleteRead:
                    return {"error": "incomplete"}
                return {"status": response.status, "id": response.getheader("X-ID"), "body": body}
        finally:
            conn.close()
            future.result()


if __name__ == "__main__":
    host = {"Linux": "linux", "Darwin": "macos", "Windows": "windows"}[platform.system()]
    print(platform.platform(), platform.machine(), flush=True)
    cli = ["target/debug/rust-anything" + (".exe" if host == "windows" else ""), "app"]
    cmd = cli + ["client-check", "transport"]
    plan = json.loads(subprocess.check_output(cmd, timeout=15))
    original = [dict(row, observed=reference(row["input"]["wire"]))
                for row in plan if row["input"]["os"] == host]
    candidate = json.loads(subprocess.check_output(cmd + ["--local"], timeout=20))
    if len(original) != 3 or original != candidate:
        raise SystemExit(f"transport mismatch {original} vs {candidate}")
    for mode, code, sent in [("", 0, 2), (" drift", 1, 0)]:
        run = subprocess.run(cli + ["shadow-replay", "--expected", "2", "--inputs",
            "docs/examples/shadow-replay/sample.jsonl", "--externally-isolated", "--build",
            f'"{Path(sys.executable).as_posix()}" -I docs/examples/shadow-replay/adapter.py{mode}'],
            capture_output=True, timeout=30)
        print(run.stdout, run.stderr)
        report = json.loads(run.stdout)
        if run.returncode != code or report["replies_sent"] != sent or (
                mode and report["failures"][0]["reason"] != "request"):
            raise SystemExit("unexpected replay verdict")
    for role, rows in [("original", original), ("candidate", candidate)]:
        Path(f"transport-{host}-{role}.json").write_text(json.dumps(rows), encoding="utf8")
