#!/usr/bin/env python3
# Copyright (c) 2026 Nember developers
# Distributed under the MIT software license, see the accompanying
# file LICENSE or http://www.opensource.org/licenses/mit-license.php.
"""A pretend Home Assistant for trying the window without a home. Only on this computer.

  python3 fake-home.py [port]          the access key is fake-home-key-for-tests

Change a value while it runs (no key needed, it is all pretend):
  curl 'http://127.0.0.1:8123/set?grid=-600&room=23.5&price=0.31'
A value of "gone" removes the sensor, "old:21" gives a reading from yesterday.

Without Home Assistant (no key): http://127.0.0.1:8123 is also an evcc, and
http://127.0.0.1:8123/meter a device of its own, with the same values.
Lines on the screen show what the program asked for."""
import json, sys, threading
from datetime import datetime, timedelta, timezone
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qsl, urlsplit

KEY = "fake-home-key-for-tests"
SENSORS = {  # short name: id, name, unit, device class
    "room": ("sensor.living_room", "Living room", "°C", "temperature"),
    "grid": ("sensor.grid_power", "Grid meter", "W", "power"),
    "battery": ("sensor.battery_power", "Home battery", "kW", "power"),
    "price": ("sensor.power_price", "Price now", "€/kWh", "monetary"),
    "switch": ("input_boolean.miner", "Miner allowed", None, None),
}
values = {"room": "21.3", "grid": "240", "battery": "0", "price": "0.142", "switch": "off"}
lock = threading.Lock()


def state(short):
    entity, name, unit, kind = SENSORS[short]
    v, when = values[short], datetime.now(timezone.utc)
    if v.startswith("old:"):
        v, when = v[4:], when - timedelta(days=1)
    a = {"friendly_name": name}
    if unit:
        a["unit_of_measurement"] = unit
    if kind:
        a["device_class"] = kind
    t = when.isoformat()
    return {"entity_id": entity, "state": v, "attributes": a, "last_changed": t, "last_updated": t, "last_reported": t}


class Home(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def answer(self, code, body):
        data = json.dumps(body).encode()
        self.send_response(code)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def do_GET(self):
        url = urlsplit(self.path)
        with lock:
            if url.path == "/set":
                values.update({k: v for k, v in parse_qsl(url.query) if k in SENSORS})
                return self.answer(200, values)
            plain = {k: None if v == "gone" else v if k == "switch" else float(v.removeprefix("old:")) for k, v in values.items()}
            if url.path == "/api/state":
                kw = plain["battery"]
                return self.answer(200, {"currency": "EUR", "tariffGrid": plain["price"], "grid": {"power": plain["grid"]}, "battery": {"power": None if kw is None else kw * 1000}})
            if url.path == "/meter":
                return self.answer(200, {"meters": [{"id": 0, "power": plain["grid"]}, {"id": 1, "kw": plain["battery"]}], "temp": {"tC": plain["room"]}, "price.now": plain["price"], "relay": plain["switch"]})
            if self.headers.get("Authorization") != "Bearer " + KEY:
                return self.answer(401, {"message": "Unauthorized"})
            here = {SENSORS[s][0]: state(s) for s in SENSORS if values[s] != "gone"}
        if url.path == "/api/states":
            return self.answer(200, list(here.values()))
        one = here.get(url.path.removeprefix("/api/states/"))
        self.answer(200, one) if one else self.answer(404, {"message": "Entity not found."})

    def log_message(self, form, *args):
        print(datetime.now().strftime("%H:%M:%S"), form % args, flush=True)


ThreadingHTTPServer(("127.0.0.1", int(sys.argv[1]) if len(sys.argv) > 1 else 8123), Home).serve_forever()
