#!/usr/bin/env python3
"""Small load test for the TalentaTalk API (Python 3 standard library only).

An organization admin account creates N throwaway talents and one practice item, then
`--concurrency` workers log in as those talents and, for `--duration` seconds, mix catalog,
progress and history reads with practice submissions (generated WAV tones). Afterwards the
script waits for the submitted attempts to be scored and prints throughput, latency
percentiles per request kind, status counts and scoring latency.

The talents stay in the organization (deactivate them in the admin if needed); run it against
a throwaway database. Passwords are generated per run and never printed.

    python3 scripts/loadtest.py --base-url http://localhost:8200 \
        --admin-email admin@example.test --talents 10 --concurrency 10 --duration 30

The admin password is read from the LOADTEST_ADMIN_PASSWORD environment variable.
"""

from __future__ import annotations

import argparse
import io
import json
import math
import os
import random
import secrets
import statistics
import struct
import sys
import threading
import time
import urllib.error
import urllib.request
import uuid
import wave
from collections import defaultdict
from concurrent.futures import ThreadPoolExecutor
from datetime import datetime

# Weighted mix of talent actions (kind, weight).
MIX = [("catalog", 4), ("progress", 2), ("history", 2), ("submit", 1)]


class Client:
    def __init__(self, base_url: str, timeout: float = 30.0):
        self.base_url = base_url.rstrip("/")
        self.timeout = timeout
        self.token: str | None = None

    def request(self, method: str, path: str, body: bytes | None = None, content_type: str | None = None):
        req = urllib.request.Request(self.base_url + path, data=body, method=method)
        if self.token:
            req.add_header("Authorization", f"Bearer {self.token}")
        if content_type:
            req.add_header("Content-Type", content_type)
        start = time.perf_counter()
        try:
            with urllib.request.urlopen(req, timeout=self.timeout) as res:
                data = res.read()
                status = res.status
        except urllib.error.HTTPError as err:
            data = err.read()
            status = err.code
        except (urllib.error.URLError, TimeoutError, ConnectionError) as err:
            data = str(err).encode()
            status = 0
        elapsed = time.perf_counter() - start
        return status, data, elapsed

    def json(self, method: str, path: str, payload: dict | None = None):
        body = json.dumps(payload).encode() if payload is not None else None
        status, data, elapsed = self.request(method, path, body, "application/json" if body else None)
        try:
            parsed = json.loads(data) if data else None
        except ValueError:
            parsed = None
        return status, parsed, elapsed

    def login(self, email: str, password: str) -> None:
        status, body, _ = self.json("POST", "/v1/auth/login", {"email": email, "password": password})
        if status != 200 or not body:
            raise SystemExit(f"login failed for {email}: HTTP {status}")
        self.token = body["access_token"]


def tone_wav(ms: int = 1000, rate: int = 16_000, freq: float = 440.0) -> bytes:
    frames = int(rate * ms / 1000)
    buf = io.BytesIO()
    with wave.open(buf, "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(rate)
        w.writeframes(
            b"".join(
                struct.pack("<h", int(8000 * math.sin(2 * math.pi * freq * i / rate))) for i in range(frames)
            )
        )
    return buf.getvalue()


def multipart(fields: dict[str, str], files: dict[str, tuple[str, bytes, str]]) -> tuple[bytes, str]:
    boundary = "----loadtest-" + uuid.uuid4().hex
    out = io.BytesIO()
    for name, value in fields.items():
        out.write(
            f'--{boundary}\r\nContent-Disposition: form-data; name="{name}"\r\n\r\n{value}\r\n'.encode()
        )
    for name, (filename, data, ctype) in files.items():
        out.write(
            f'--{boundary}\r\nContent-Disposition: form-data; name="{name}"; filename="{filename}"\r\n'
            f"Content-Type: {ctype}\r\n\r\n".encode()
        )
        out.write(data)
        out.write(b"\r\n")
    out.write(f"--{boundary}--\r\n".encode())
    return out.getvalue(), f"multipart/form-data; boundary={boundary}"


class Stats:
    def __init__(self) -> None:
        self.lock = threading.Lock()
        self.latency: dict[str, list[float]] = defaultdict(list)
        self.statuses: dict[str, dict[int, int]] = defaultdict(lambda: defaultdict(int))
        self.attempts: list[tuple[Client, str, float]] = []

    def add(self, kind: str, status: int, elapsed: float) -> None:
        with self.lock:
            self.latency[kind].append(elapsed)
            self.statuses[kind][status] += 1


def percentile(values: list[float], p: float) -> float:
    if not values:
        return float("nan")
    ordered = sorted(values)
    index = min(len(ordered) - 1, max(0, math.ceil(p / 100 * len(ordered)) - 1))
    return ordered[index]


def setup(args: argparse.Namespace) -> tuple[list[tuple[str, str]], str]:
    admin = Client(args.base_url)
    admin.login(args.admin_email, os.environ.get("LOADTEST_ADMIN_PASSWORD", ""))
    run = uuid.uuid4().hex[:8]
    status, item, _ = admin.json(
        "POST",
        "/v1/pronunciation-items",
        {"kind": "word", "category": "th", "text": f"think {run}", "ipa": "\u03b8\u026a\u014bk"},
    )
    if status != 201:
        raise SystemExit(f"creating the practice item failed: HTTP {status} {item}")
    talents = []
    for i in range(args.talents):
        email = f"loadtest-{run}-{i}@loadtest.test"
        password = secrets.token_urlsafe(16)
        status, body, _ = admin.json(
            "POST", "/v1/talents", {"name": f"Load test {i}", "email": email, "password": password}
        )
        if status != 201:
            raise SystemExit(f"creating talent {i} failed: HTTP {status} {body}")
        talents.append((email, password))
    return talents, item["id"]


def worker(args, talent: tuple[str, str], item_id: str, audio: bytes, stats: Stats, deadline: float) -> None:
    client = Client(args.base_url)
    client.login(*talent)
    kinds = [k for k, _ in MIX]
    weights = [w for _, w in MIX]
    rng = random.Random()
    while time.monotonic() < deadline:
        kind = rng.choices(kinds, weights)[0]
        if kind == "catalog":
            status, _, elapsed = client.request("GET", "/v1/catalog/pronunciation?limit=20")
        elif kind == "progress":
            status, _, elapsed = client.request("GET", "/v1/me/progress")
        elif kind == "history":
            status, _, elapsed = client.request("GET", "/v1/me/history?limit=20")
        else:
            body, ctype = multipart({"item_id": item_id}, {"audio": ("a.wav", audio, "audio/wav")})
            status, data, elapsed = client.request("POST", "/v1/pronunciation/attempts", body, ctype)
            if status == 202:
                with stats.lock:
                    stats.attempts.append((client, json.loads(data)["id"], time.monotonic()))
        stats.add(kind, status, elapsed)
        if args.think_ms:
            time.sleep(args.think_ms / 1000)


def wait_for_scores(stats: Stats, timeout: float) -> tuple[list[float], int]:
    """Polls every submitted attempt until it is `done`/`failed`; returns the server-side
    queue + scoring time (`scored_at - created_at`, or the time until it was seen finished)."""
    pending = {aid: (client, sent) for client, aid, sent in stats.attempts}
    finished: list[float] = []
    end = time.monotonic() + timeout
    while pending and time.monotonic() < end:
        for aid, (client, sent) in list(pending.items()):
            status, body, _ = client.json("GET", f"/v1/pronunciation/attempts/{aid}")
            if status == 200 and body and body["status"] in ("done", "failed"):
                if body.get("scored_at"):
                    created = datetime.fromisoformat(body["created_at"].replace("Z", "+00:00"))
                    scored = datetime.fromisoformat(body["scored_at"].replace("Z", "+00:00"))
                    finished.append((scored - created).total_seconds())
                else:
                    finished.append(time.monotonic() - sent)
                del pending[aid]
        time.sleep(0.5)
    return finished, len(pending)


def main() -> int:
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    parser.add_argument("--base-url", default="http://localhost:8200")
    parser.add_argument(
        "--admin-email", required=True, help="organization admin (password: LOADTEST_ADMIN_PASSWORD)"
    )
    parser.add_argument("--talents", type=int, default=10)
    parser.add_argument("--concurrency", type=int, default=10)
    parser.add_argument("--duration", type=float, default=30.0, help="seconds of load")
    parser.add_argument("--think-ms", type=int, default=0, help="pause between requests per worker")
    parser.add_argument("--score-timeout", type=float, default=120.0)
    args = parser.parse_args()
    if args.talents < 1 or args.concurrency < 1:
        parser.error("--talents and --concurrency must be at least 1")

    talents, item_id = setup(args)
    audio = tone_wav()
    stats = Stats()
    started = time.monotonic()
    deadline = started + args.duration
    with ThreadPoolExecutor(max_workers=args.concurrency) as pool:
        futures = [
            pool.submit(worker, args, talents[i % len(talents)], item_id, audio, stats, deadline)
            for i in range(args.concurrency)
        ]
        for f in futures:
            f.result()
    elapsed = time.monotonic() - started
    scored, unscored = wait_for_scores(stats, args.score_timeout)

    total = sum(len(v) for v in stats.latency.values())
    print(f"requests: {total} in {elapsed:.1f} s = {total / elapsed:.1f} req/s ({args.concurrency} workers)")
    print(f"{'kind':<10}{'count':>7}{'p50 ms':>9}{'p95 ms':>9}{'p99 ms':>9}  statuses")
    for kind, values in sorted(stats.latency.items()):
        statuses = ", ".join(f"{code}x{n}" for code, n in sorted(stats.statuses[kind].items()))
        print(
            f"{kind:<10}{len(values):>7}{percentile(values, 50) * 1000:>9.1f}"
            f"{percentile(values, 95) * 1000:>9.1f}{percentile(values, 99) * 1000:>9.1f}  {statuses}"
        )
    if scored:
        print(
            f"scoring: {len(scored)} finished, {unscored} unfinished; "
            f"p50 {statistics.median(scored):.2f} s, p95 {percentile(scored, 95):.2f} s"
        )
    errors = sum(
        n for kind in stats.statuses.values() for code, n in kind.items() if code == 0 or code >= 500
    )
    print(f"server errors / connection failures: {errors}")
    return 1 if errors or unscored else 0


if __name__ == "__main__":
    sys.exit(main())
