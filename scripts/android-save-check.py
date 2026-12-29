#!/usr/bin/env python3
"""A tiny RomM for android-save-check.sh: one game, and it keeps the saves it is sent.

Usage: android-save-check.py <port> <folder for the uploads>
"""
import json
import pathlib
import sys
from email import message_from_bytes
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import urlsplit

GAME = {"id": 1, "name": "Test Game", "fs_name": "Test Game.gba", "platform_slug": "gba"}
kept = pathlib.Path(sys.argv[2])
saves = {}


class RomM(BaseHTTPRequestHandler):
    def answer(self, value, status=200):
        body = value if isinstance(value, bytes) else json.dumps(value).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        path = urlsplit(self.path).path
        if path == "/api/roms":
            self.answer({"items": [GAME], "total": 1})
        elif path == "/api/roms/1":
            self.answer(GAME)
        elif path == "/api/saves":
            self.answer([save for save, _ in saves.values()])
        elif path.startswith("/api/saves/"):
            self.answer(next(iter(saves.values()))[1])
        else:
            self.answer({"detail": "Not found"}, 404)

    def do_POST(self):
        body = self.rfile.read(int(self.headers["Content-Length"]))
        if urlsplit(self.path).path != "/api/saves":
            return self.answer({"detail": "Not found"}, 404)
        part = message_from_bytes(b"Content-Type: " + self.headers["Content-Type"].encode() + b"\r\n\r\n" + body).get_payload()[0]
        name, data = part.get_filename(), part.get_payload(decode=True)
        save = {"id": 1, "rom_id": 1, "file_name": name, "file_size_bytes": len(data), "updated_at": "2030-01-01T00:00:00+00:00"}
        saves[name] = (save, data)
        (kept / pathlib.PurePosixPath(name).name).write_bytes(data)
        self.answer(save)


ThreadingHTTPServer(("127.0.0.1", int(sys.argv[1])), RomM).serve_forever()
