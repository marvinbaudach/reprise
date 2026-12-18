#!/usr/bin/env python3
"""Loopback-only ListenBrainz recorder for CUA acceptance tests."""

from __future__ import annotations

import argparse
import json
import threading
import unittest
from http import HTTPStatus
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

LISTENBRAINZ_TOKEN = "reprise-e2e-listenbrainz-token"
LISTENBRAINZ_USER = "Reprise E2E Listener"


def _listenbrainz_record(body: dict[str, object]) -> dict[str, object]:
    payload = body.get("payload")
    first_payload = payload[0] if isinstance(payload, list) and payload else {}
    metadata = (
        first_payload.get("track_metadata", {})
        if isinstance(first_payload, dict)
        else {}
    )
    additional = (
        metadata.get("additional_info", {}) if isinstance(metadata, dict) else {}
    )
    return {
        "provider": "listenbrainz",
        "method": "submit-listens",
        "listen_type": body.get("listen_type"),
        "artist": metadata.get("artist_name"),
        "track": metadata.get("track_name"),
        "release": metadata.get("release_name"),
        "duration_ms": additional.get("duration_ms"),
    }


class Recorder:
    def __init__(self, log_path: Path) -> None:
        self.log_path = log_path
        self.lock = threading.Lock()

    def append(self, record: dict[str, object]) -> None:
        with self.lock:
            with self.log_path.open("a", encoding="utf-8") as output:
                json.dump(record, output, sort_keys=True)
                output.write("\n")


class ScrobblingHandler(BaseHTTPRequestHandler):
    recorder: Recorder

    def log_message(self, format_string: str, *args: object) -> None:
        return

    def _json_response(self, status: HTTPStatus, body: dict[str, object]) -> None:
        encoded = json.dumps(body).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(encoded)))
        self.end_headers()
        self.wfile.write(encoded)

    def _read_body(self) -> bytes:
        length = int(self.headers.get("Content-Length", "0"))
        return self.rfile.read(length)

    def do_GET(self) -> None:
        if self.path == "/1/validate-token":
            token_valid = self.headers.get("Authorization") in {
                f"Token {LISTENBRAINZ_TOKEN}",
                "Token reprise-smoke-token",
            }
            self.recorder.append(
                {
                    "provider": "listenbrainz",
                    "method": "validate-token",
                    "token_valid": token_valid,
                }
            )
            if token_valid:
                self._json_response(
                    HTTPStatus.OK,
                    {"valid": True, "user_name": LISTENBRAINZ_USER},
                )
            else:
                self._json_response(HTTPStatus.UNAUTHORIZED, {"valid": False})
            return
        self._json_response(HTTPStatus.NOT_FOUND, {"error": "not found"})

    def do_POST(self) -> None:
        if self.path == "/1/submit-listens":
            self._handle_listenbrainz_submit()
            return
        self._json_response(HTTPStatus.NOT_FOUND, {"error": "not found"})

    def _handle_listenbrainz_submit(self) -> None:
        token_valid = self.headers.get("Authorization") in {
            f"Token {LISTENBRAINZ_TOKEN}",
            "Token reprise-smoke-token",
        }
        try:
            body = json.loads(self._read_body())
        except (json.JSONDecodeError, UnicodeDecodeError):
            self._json_response(HTTPStatus.BAD_REQUEST, {"error": "invalid json"})
            return
        record = _listenbrainz_record(body)
        record["token_valid"] = token_valid
        self.recorder.append(record)
        status = HTTPStatus.OK if token_valid else HTTPStatus.UNAUTHORIZED
        self._json_response(status, {"status": "ok"} if token_valid else {"error": 401})


class ScrobblingApiTests(unittest.TestCase):
    def test_listenbrainz_record_keeps_only_assertable_metadata(self) -> None:
        record = _listenbrainz_record(
            {
                "listen_type": "single",
                "payload": [
                    {
                        "track_metadata": {
                            "artist_name": "Artist",
                            "track_name": "Track",
                            "release_name": "Album",
                            "additional_info": {"duration_ms": 120000},
                        }
                    }
                ],
            }
        )
        self.assertEqual(record["track"], "Track")
        self.assertEqual(record["duration_ms"], 120000)


def serve(port_file: Path, log_file: Path) -> None:
    log_file.parent.mkdir(parents=True, exist_ok=True)
    log_file.write_text("", encoding="utf-8")
    recorder = Recorder(log_file)

    class BoundHandler(ScrobblingHandler):
        pass

    BoundHandler.recorder = recorder
    server = ThreadingHTTPServer(("127.0.0.1", 0), BoundHandler)
    port_file.write_text(f"{server.server_port}\n", encoding="utf-8")
    server.serve_forever()


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--port-file", type=Path)
    parser.add_argument("--log-file", type=Path)
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()
    if args.self_test:
        unittest.main(argv=[__file__])
        return
    if args.port_file is None or args.log_file is None:
        parser.error("--port-file and --log-file are required")
    serve(args.port_file, args.log_file)


if __name__ == "__main__":
    main()
