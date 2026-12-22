# Copyright (c) 2026 Nember developers
# Distributed under the MIT software license, see the accompanying
# file LICENSE or http://www.opensource.org/licenses/mit-license.php.

"""Fake explorer for the launcher's "Blocks found" tests. Answers /api/mined/<address>
the way the real explorer does. state.json next to this file decides the answer (python3 fake-explorer.py [port]):
{"blocks": N, "last": H, "mode": "ok" | "down" | "slow" | "garbage" | "503" | "other"}
Also /api/status, /api/network and /miner-pools.json for the pool choice, and the test
build's pools (src/pools.rs) on ports 18801-18803. "pools_down": [18801] in state.json
makes a pool stop answering; port 18809 never answers."""
import json, os, socketserver, sys, threading, time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

HERE = os.path.dirname(os.path.abspath(__file__))
LOG = os.path.join(HERE, "requests.log")

class H(BaseHTTPRequestHandler):
    def log_message(self, *a):
        pass
    def do_GET(self):
        path = os.path.join(HERE, "state.json")
        st = json.load(open(path)) if os.path.exists(path) else {"blocks": 0, "mode": "ok"}
        with open(LOG, "a") as f:
            f.write("%s %s %s\n" % (time.strftime("%H:%M:%S"), st.get("mode"), self.path))
        fixed = {"/api/status": {"networkhashps": 2681401299.3, "next_block_reward": "25.00000000"},
                 "/api/network": {"windows": [{"builders": [{"tag": "/alpha/", "percent": 19.7}, {"tag": "/beta/", "percent": 4.1}, {"tag": "/pool.nember.org/", "percent": 8.8}],
                                               "addresses": {"top": [{"address": "NBig", "percent": 40.2}]}}]},
                 "/miner-pools.json": {"pools": st.get("overrides", {})}}.get(self.path)
        if fixed is not None:
            raw = json.dumps(fixed).encode()
            self.send_response(200); self.send_header("Content-Length", str(len(raw))); self.end_headers(); self.wfile.write(raw); return
        addr = self.path.rsplit("/", 1)[-1]
        mode = st.get("mode", "ok")
        if mode == "down":
            self.connection.close(); return
        if mode == "slow":
            time.sleep(20)
        if mode == "503":
            body, code = {"error": "node not reachable: timeout"}, 503
        elif mode == "garbage":
            raw = b"<html>502 Bad Gateway</html>"
            self.send_response(502); self.send_header("Content-Length", str(len(raw))); self.end_headers(); self.wfile.write(raw); return
        else:
            n = st["blocks"]
            body = {"address": "NOtherAddress" if mode == "other" else addr, "blocks": n,
                    "first_height": 100 if n else None, "last_height": st.get("last") if n else None}
            code = 200
        raw = json.dumps(body).encode()
        self.send_response(code); self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(raw))); self.end_headers(); self.wfile.write(raw)

class Stratum(socketserver.StreamRequestHandler):
    def read(self):
        try:
            return self.rfile.readline(4096)
        except ConnectionError:
            return b""

    def handle(self):
        path = os.path.join(HERE, "state.json")
        st = json.load(open(path)) if os.path.exists(path) else {}
        port = self.server.server_address[1]
        # answers the subscription and any login, but never sends work
        while line := self.read():
            with open(LOG, "a") as f:
                f.write("%s stratum %d %s\n" % (time.strftime("%H:%M:%S"), port, line.decode("ascii", "replace").strip()))
            if port in st.get("pools_down", []):
                return
            q = json.loads(line)
            self.wfile.write(json.dumps({"id": q.get("id"), "result": [None, "00"] if q.get("method") == "mining.subscribe" else True, "error": None}).encode() + b"\n")

for port in (18801, 18802, 18803):
    s = socketserver.ThreadingTCPServer(("127.0.0.1", port), Stratum)
    threading.Thread(target=s.serve_forever, daemon=True).start()

ThreadingHTTPServer(("127.0.0.1", int(sys.argv[1]) if len(sys.argv) > 1 else 18799), H).serve_forever()
