"""Tiny loopback crates.io cache for Cargo in environments where native TLS has no credential.

Only binds 127.0.0.1:8123. Fetches index metadata and .crate archives with Python's
OpenSSL-backed HTTPS client, then serves them to local Cargo over plain loopback HTTP.
"""
from __future__ import annotations

import http.server
import socketserver
import sys
import threading
import urllib.request
from pathlib import Path

PORT = 8123
ROOT = Path(__file__).resolve().parent.parent / ".cargo-mirror"
INDEX_CACHE = ROOT / "index"
CRATE_CACHE = ROOT / "crates"
INDEX_CACHE.mkdir(parents=True, exist_ok=True)
CRATE_CACHE.mkdir(parents=True, exist_ok=True)
LOCK = threading.Lock()


def fetch(url: str, timeout: int = 60) -> bytes:
    req = urllib.request.Request(url, headers={"User-Agent": "wtfkeeper-cargo-mirror/1.0"})
    with urllib.request.urlopen(req, timeout=timeout) as r:
        return r.read()


class Handler(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, fmt, *args):
        with LOCK:
            print(fmt % args, flush=True)

    def send_bytes(self, data: bytes, ctype: str = "application/octet-stream"):
        self.send_response(200)
        self.send_header("Content-Type", ctype)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def do_GET(self):
        try:
            path = self.path.split("?", 1)[0]
            if path == "/index/config.json":
                cfg = '{"dl":"http://127.0.0.1:%d/crates","api":"http://127.0.0.1:%d"}' % (PORT, PORT)
                return self.send_bytes(cfg.encode(), "application/json")
            if path.startswith("/index/"):
                rel = path[len("/index/"):]
                if ".." in rel or rel.startswith("/"):
                    self.send_error(400)
                    return
                target = INDEX_CACHE / rel
                if target.exists():
                    return self.send_bytes(target.read_bytes(), "text/plain")
                upstream = "https://index.crates.io/" + rel
                try:
                    data = fetch(upstream)
                except urllib.error.HTTPError as e:
                    self.send_error(e.code)
                    return
                target.parent.mkdir(parents=True, exist_ok=True)
                target.write_bytes(data)
                return self.send_bytes(data, "text/plain")
            if path.startswith("/crates/"):
                rest = path[len("/crates/"):]
                if rest.endswith("/download"):
                    bits = rest.split("/")
                    if len(bits) == 3:
                        name, version = bits[0], bits[1]
                    else:
                        self.send_error(400)
                        return
                elif rest.endswith(".crate"):
                    stem = rest[: -len(".crate")]
                    if "-" not in stem:
                        self.send_error(400)
                        return
                    name, version = stem.rsplit("-", 1)
                else:
                    self.send_error(404)
                    return
                target = CRATE_CACHE / f"{name}-{version}.crate"
                if target.exists():
                    return self.send_bytes(target.read_bytes())
                upstream = f"https://static.crates.io/crates/{name}/{name}-{version}.crate"
                data = fetch(upstream, timeout=180)
                tmp = target.with_suffix(".part")
                tmp.write_bytes(data)
                tmp.replace(target)
                return self.send_bytes(data)
            self.send_error(404)
        except Exception as e:
            with LOCK:
                print("ERROR", self.path, repr(e), flush=True)
            try:
                self.send_error(502, str(e)[:200])
            except Exception:
                pass


class Server(socketserver.ThreadingMixIn, http.server.HTTPServer):
    daemon_threads = True
    allow_reuse_address = True


if __name__ == "__main__":
    with Server(("127.0.0.1", PORT), Handler) as httpd:
        print(f"cargo mirror listening on 127.0.0.1:{PORT}", flush=True)
        httpd.serve_forever()
