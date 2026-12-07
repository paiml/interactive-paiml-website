#!/usr/bin/env python3
"""Zero-dependency Python 3 stdlib CDP playtester for interactive.paiml.com/games/."""

from __future__ import annotations

import argparse
import base64
import functools
import hashlib
import http.server
import json
import os
import re
import shutil
import socket
import socketserver
import struct
import subprocess
import sys
import tempfile
import threading
import time
import urllib.error
import urllib.request
import zlib
from pathlib import Path
from typing import Any

DEFAULT_GAMES: list[str] = [
    "pong",
    "breakout",
    "space-invaders",
    "asteroids",
    "lunar-lander",
    "snake",
    "tetris",
    "battlezone-3d",
    "star-raiders-3d",
    "tempest-3d",
    "studio",
]

OPTIONAL_GAMES: list[str] = ["dracula-boss-3d"]

KEY_META: dict[str, tuple[str, int]] = {
    "ArrowLeft": ("ArrowLeft", 37),
    "ArrowUp": ("ArrowUp", 38),
    "ArrowRight": ("ArrowRight", 39),
    "ArrowDown": ("ArrowDown", 40),
    " ": ("Space", 32),
    "w": ("KeyW", 87),
    "a": ("KeyA", 65),
    "s": ("KeyS", 83),
    "d": ("KeyD", 68),
    "z": ("KeyZ", 90),
    "p": ("KeyP", 80),
    "r": ("KeyR", 82),
    "m": ("KeyM", 77),
    "Escape": ("Escape", 27),
}


class StaticWasmHandler(http.server.SimpleHTTPRequestHandler):
    """Static HTTP handler with strict WASM/ESM/SVG/APR MIME mappings."""

    extensions_map = {
        **http.server.SimpleHTTPRequestHandler.extensions_map,
        ".wasm": "application/wasm",
        ".js": "text/javascript; charset=utf-8",
        ".mjs": "text/javascript; charset=utf-8",
        ".css": "text/css; charset=utf-8",
        ".svg": "image/svg+xml",
        ".html": "text/html; charset=utf-8",
        ".json": "application/json; charset=utf-8",
        ".apr": "application/octet-stream",
    }

    def log_message(self, format: str, *args: Any) -> None:
        return


class ReusableThreadingServer(socketserver.ThreadingMixIn, http.server.HTTPServer):
    allow_reuse_address = True
    daemon_threads = True


def start_static_server(public_dir: Path) -> tuple[ReusableThreadingServer, int]:
    if not public_dir.is_dir():
        raise RuntimeError(f"public directory does not exist: {public_dir}")
    handler = functools.partial(StaticWasmHandler, directory=str(public_dir))
    srv = ReusableThreadingServer(("127.0.0.1", 0), handler)
    port = srv.server_address[1]
    thread = threading.Thread(target=srv.serve_forever, daemon=True)
    thread.start()
    return srv, port


def find_free_port() -> int:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
        s.bind(("127.0.0.1", 0))
        return int(s.getsockname()[1])


def encode_ws_frame(payload: bytes, opcode: int = 0x1) -> bytes:
    """Encode a masked RFC 6455 client-to-server WebSocket frame."""
    header = bytearray([0x80 | (opcode & 0x0F)])
    length = len(payload)
    if length < 126:
        header.append(0x80 | length)
    elif length < 65536:
        header.append(0x80 | 126)
        header.extend(struct.pack("!H", length))
    else:
        header.append(0x80 | 127)
        header.extend(struct.pack("!Q", length))
    mask = os.urandom(4)
    header.extend(mask)
    masked = bytes(b ^ mask[i % 4] for i, b in enumerate(payload))
    return bytes(header) + masked


def _recv_exact(sock: socket.socket, n: int) -> bytes:
    buf = bytearray()
    while len(buf) < n:
        chunk = sock.recv(n - len(buf))
        if not chunk:
            raise ConnectionError("WebSocket closed while reading")
        buf.extend(chunk)
    return bytes(buf)


def decode_ws_frame(sock: socket.socket) -> tuple[bool, int, bytes]:
    """Decode one server-to-client WebSocket frame."""
    b1, b2 = _recv_exact(sock, 2)
    fin = bool(b1 & 0x80)
    opcode = b1 & 0x0F
    masked = bool(b2 & 0x80)
    length = b2 & 0x7F
    if length == 126:
        (length,) = struct.unpack("!H", _recv_exact(sock, 2))
    elif length == 127:
        (length,) = struct.unpack("!Q", _recv_exact(sock, 8))
    mask = _recv_exact(sock, 4) if masked else b""
    payload = _recv_exact(sock, length) if length else b""
    if masked:
        payload = bytes(b ^ mask[i % 4] for i, b in enumerate(payload))
    return fin, opcode, payload


class CdpClient:
    """Minimal synchronous CDP WebSocket client using Python stdlib."""

    def __init__(self, ws_url: str, timeout: float = 20.0) -> None:
        m = re.match(r"^ws://([^:/]+):(\d+)(/.*)$", ws_url)
        if not m:
            raise ValueError(f"unsupported CDP ws_url: {ws_url}")
        host, port_str, path = m.group(1), m.group(2), m.group(3)
        self.sock = socket.create_connection((host, int(port_str)), timeout=timeout)
        self.sock.settimeout(timeout)
        key = base64.b64encode(os.urandom(16)).decode("ascii")
        req = (
            f"GET {path} HTTP/1.1\r\n"
            f"Host: {host}:{port_str}\r\n"
            "Upgrade: websocket\r\n"
            "Connection: Upgrade\r\n"
            f"Sec-WebSocket-Key: {key}\r\n"
            "Sec-WebSocket-Version: 13\r\n\r\n"
        ).encode("ascii")
        self.sock.sendall(req)
        raw = b""
        while b"\r\n\r\n" not in raw:
            chunk = self.sock.recv(4096)
            if not chunk:
                raise ConnectionError("CDP handshake failed")
            raw += chunk
        status_line = raw.split(b"\r\n", 1)[0].decode("ascii", "replace")
        if "101" not in status_line:
            raise ConnectionError(f"CDP WebSocket rejected: {status_line}")
        self._msg_id = 0
        self.events: list[dict[str, Any]] = []

    def close(self) -> None:
        try:
            self.sock.sendall(encode_ws_frame(b"", opcode=0x8))
        except OSError:
            pass
        try:
            self.sock.close()
        except OSError:
            pass

    def _read_text_payload(self) -> str:
        chunks: list[bytes] = []
        while True:
            fin, opcode, payload = decode_ws_frame(self.sock)
            if opcode == 0x8:
                raise ConnectionError("CDP closed connection")
            if opcode == 0x9:
                self.sock.sendall(encode_ws_frame(payload, opcode=0xA))
                continue
            if opcode == 0xA:
                continue
            chunks.append(payload)
            if fin:
                return b"".join(chunks).decode("utf-8")

    def _recv_message(self) -> dict[str, Any]:
        return json.loads(self._read_text_payload())

    def call(self, method: str, params: dict[str, Any] | None = None) -> dict[str, Any]:
        self._msg_id += 1
        req_id = self._msg_id
        body = json.dumps({"id": req_id, "method": method, "params": params or {}}).encode("utf-8")
        self.sock.sendall(encode_ws_frame(body, opcode=0x1))
        while True:
            msg = self._recv_message()
            if "id" not in msg:
                self.events.append(msg)
                continue
            if msg["id"] == req_id:
                if "error" in msg:
                    raise RuntimeError(f"CDP {method} failed: {msg['error']}")
                return msg.get("result", {})

    def drain_events(self, wait_sec: float = 0.05) -> None:
        old_timeout = self.sock.gettimeout()
        self.sock.settimeout(wait_sec)
        try:
            while True:
                msg = self._recv_message()
                if "id" not in msg:
                    self.events.append(msg)
        except (socket.timeout, TimeoutError):
            pass
        finally:
            self.sock.settimeout(old_timeout)

    def eval_js(self, expr: str) -> Any:
        res = self.call(
            "Runtime.evaluate",
            {"expression": expr, "returnByValue": True, "awaitPromise": True},
        )
        if "exceptionDetails" in res:
            raise RuntimeError(f"Runtime.evaluate exception: {res['exceptionDetails']}")
        return res.get("result", {}).get("value")

    def click_xy(self, x: float, y: float) -> None:
        for ev_type in ("mouseMoved", "mousePressed", "mouseReleased"):
            params: dict[str, Any] = {"type": ev_type, "x": x, "y": y}
            if ev_type != "mouseMoved":
                params["button"] = "left"
                params["clickCount"] = 1
            self.call("Input.dispatchMouseEvent", params)

    def send_key(self, key: str, hold_ms: int = 80) -> None:
        code, vk = KEY_META.get(key, (f"Key{key.upper()}", ord(key.upper()) if len(key) == 1 else 0))
        base: dict[str, Any] = {
            "key": key,
            "code": code,
            "windowsVirtualKeyCode": vk,
            "nativeVirtualKeyCode": vk,
        }
        if len(key) == 1:
            base["text"] = key
            base["unmodifiedText"] = key
        self.call("Input.dispatchKeyEvent", {"type": "keyDown", **base})
        if hold_ms > 0:
            time.sleep(hold_ms / 1000.0)
        self.call("Input.dispatchKeyEvent", {"type": "keyUp", **base})

    def capture_png(self, path: Path) -> bytes:
        res = self.call("Page.captureScreenshot", {"format": "png"})
        data = base64.b64decode(res["data"])
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
        return data


def _parse_png_chunks(png_bytes: bytes) -> tuple[int, int, int, int, bytes]:
    if not png_bytes.startswith(b"\x89PNG\r\n\x1a\n"):
        raise ValueError("not a PNG payload")
    pos = 8
    width = height = bit_depth = color_type = 0
    idat = bytearray()
    while pos + 8 <= len(png_bytes):
        length, ctype = struct.unpack("!I4s", png_bytes[pos : pos + 8])
        chunk_data = png_bytes[pos + 8 : pos + 8 + length]
        pos += 12 + length
        if ctype == b"IHDR":
            width, height, bit_depth, color_type, _, _, _ = struct.unpack("!IIBBBBB", chunk_data)
        elif ctype == b"IDAT":
            idat.extend(chunk_data)
        elif ctype == b"IEND":
            break
    return width, height, bit_depth, color_type, zlib.decompress(bytes(idat))


def _paeth(a: int, b: int, c: int) -> int:
    p = a + b - c
    pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
    if pa <= pb and pa <= pc:
        return a
    return b if pb <= pc else c


def _unfilter_sub(row: bytearray, _prev: bytearray, bpp: int) -> None:
    for i in range(bpp, len(row)):
        row[i] = (row[i] + row[i - bpp]) & 0xFF


def _unfilter_up(row: bytearray, prev: bytearray, _bpp: int) -> None:
    for i in range(len(row)):
        row[i] = (row[i] + prev[i]) & 0xFF


def _unfilter_avg(row: bytearray, prev: bytearray, bpp: int) -> None:
    for i in range(len(row)):
        a = row[i - bpp] if i >= bpp else 0
        row[i] = (row[i] + ((a + prev[i]) >> 1)) & 0xFF


def _unfilter_paeth(row: bytearray, prev: bytearray, bpp: int) -> None:
    for i in range(len(row)):
        a = row[i - bpp] if i >= bpp else 0
        c = prev[i - bpp] if i >= bpp else 0
        row[i] = (row[i] + _paeth(a, prev[i], c)) & 0xFF


_UNFILTER_OPS = {
    1: _unfilter_sub,
    2: _unfilter_up,
    3: _unfilter_avg,
    4: _unfilter_paeth,
}


def _unfilter_png_row(filt: int, row: bytearray, prev: bytearray, bpp: int) -> None:
    op = _UNFILTER_OPS.get(filt)
    if op is not None:
        op(row, prev, bpp)


def png_non_uniform_stats(png_bytes: bytes, crop_box: tuple[int, int, int, int] | None = None) -> dict[str, Any]:
    """Decode PNG RGBA/RGB scanlines using zlib and measure non-background pixel ratio."""
    width, height, bit_depth, color_type, raw = _parse_png_chunks(png_bytes)
    if bit_depth != 8 or color_type not in (2, 6):
        return {"width": width, "height": height, "non_bg_pixels": -1, "unique_samples": -1}
    bpp = 3 if color_type == 2 else 4
    stride = width * bpp
    prev = bytearray(stride)
    rows: list[bytes] = []
    idx = 0
    for _ in range(height):
        filt = raw[idx]
        idx += 1
        row = bytearray(raw[idx : idx + stride])
        idx += stride
        _unfilter_png_row(filt, row, prev, bpp)
        rows.append(bytes(row))
        prev = row

    x0, y0, x1, y1 = crop_box or (0, 0, width, height)
    x0, y0 = max(0, x0), max(0, y0)
    x1, y1 = min(width, x1), min(height, y1)
    samples: set[tuple[int, int, int]] = set()
    non_bg = 0
    total = 0
    for y in range(y0, y1, 4):
        r = rows[y]
        for x in range(x0, x1, 4):
            off = x * bpp
            rgb = (r[off], r[off + 1], r[off + 2])
            total += 1
            samples.add(rgb)
            if max(rgb) > 22:
                non_bg += 1
    return {
        "width": width,
        "height": height,
        "sampled": total,
        "non_bg_pixels": non_bg,
        "unique_samples": len(samples),
    }


def _cdp_ready(port: int) -> bool:
    try:
        with urllib.request.urlopen(f"http://127.0.0.1:{port}/json/version", timeout=1.0) as resp:
            return resp.status == 200
    except Exception:
        return False


def start_chrome(chrome_bin: str, port: int, user_dir: Path) -> subprocess.Popen[bytes]:
    if not Path(chrome_bin).is_file():
        raise RuntimeError(f"chrome binary not found: {chrome_bin}")
    cmd = [
        chrome_bin,
        "--headless",
        "--no-sandbox",
        "--use-gl=angle",
        "--use-angle=swiftshader",
        "--enable-unsafe-swiftshader",
        "--disable-gpu-sandbox",
        "--autoplay-policy=no-user-gesture-required",
        f"--remote-debugging-port={port}",
        f"--user-data-dir={user_dir}",
        "about:blank",
    ]
    proc = subprocess.Popen(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    deadline = time.monotonic() + 15.0
    while time.monotonic() < deadline:
        if _cdp_ready(port):
            return proc
        if proc.poll() is not None:
            raise RuntimeError(f"chrome exited early with code {proc.returncode}")
        time.sleep(0.15)
    proc.terminate()
    raise RuntimeError("timed out waiting for chrome CDP endpoint")


def open_cdp_tab(port: int) -> tuple[str, str]:
    req = urllib.request.Request(f"http://127.0.0.1:{port}/json/new?about:blank", method="PUT")
    with urllib.request.urlopen(req, timeout=5.0) as resp:
        info = json.loads(resp.read().decode("utf-8"))
    return str(info["id"]), str(info["webSocketDebuggerUrl"])


def close_cdp_tab(port: int, tab_id: str) -> None:
    try:
        with urllib.request.urlopen(f"http://127.0.0.1:{port}/json/close/{tab_id}", timeout=2.0):
            pass
    except Exception:
        pass


def play_sequence(slug: str) -> list[tuple[str, int, int]]:
    """Return game-specific (key, hold_ms, pause_ms) sequence for real interactive play."""
    seqs: dict[str, list[tuple[str, int, int]]] = {
        "pong": [("ArrowUp", 260, 120), ("ArrowDown", 380, 120), ("ArrowUp", 320, 120), ("w", 280, 120), ("s", 340, 120)],
        "breakout": [(" ", 90, 220), ("ArrowLeft", 280, 90), ("ArrowRight", 420, 90), ("ArrowLeft", 360, 90), ("ArrowRight", 360, 140), (" ", 90, 150)],
        "space-invaders": [(" ", 70, 140), ("ArrowLeft", 240, 60), (" ", 70, 140), ("ArrowRight", 380, 60), (" ", 70, 140), ("ArrowRight", 240, 60), (" ", 70, 160), ("ArrowLeft", 280, 60), (" ", 70, 150)],
        "asteroids": [(" ", 70, 110), ("ArrowUp", 300, 70), ("ArrowRight", 240, 50), (" ", 70, 110), ("ArrowUp", 280, 70), ("ArrowLeft", 260, 50), (" ", 70, 120), (" ", 70, 120)],
        "lunar-lander": [("ArrowRight", 180, 80), ("ArrowUp", 480, 150), ("ArrowLeft", 220, 80), ("ArrowUp", 460, 150), ("ArrowUp", 420, 150)],
        "snake": [("ArrowDown", 90, 320), ("ArrowLeft", 90, 320), ("ArrowUp", 90, 320), ("ArrowRight", 90, 320), ("ArrowDown", 90, 320)],
        "tetris": [("ArrowLeft", 90, 90), ("ArrowUp", 90, 90), ("ArrowDown", 240, 90), (" ", 80, 160), ("ArrowRight", 90, 90), ("z", 90, 90), (" ", 80, 160), ("ArrowLeft", 90, 90), (" ", 80, 160)],
        "battlezone-3d": [("w", 350, 70), ("d", 240, 60), (" ", 80, 180), ("w", 300, 70), ("a", 260, 60), (" ", 80, 200), ("s", 220, 100)],
        "star-raiders-3d": [("w", 280, 70), ("ArrowUp", 220, 60), (" ", 80, 160), ("ArrowLeft", 240, 60), (" ", 80, 160), ("ArrowDown", 200, 60), (" ", 80, 180)],
        "tempest-3d": [(" ", 80, 120), ("ArrowRight", 120, 80), (" ", 80, 120), ("ArrowRight", 120, 80), (" ", 80, 120), ("ArrowLeft", 120, 80), ("z", 90, 200), (" ", 80, 150)],
        "studio": [("w", 300, 70), ("d", 240, 60), (" ", 80, 160), ("w", 280, 70), ("a", 240, 60), (" ", 80, 180)],
        "dracula-boss-3d": [("w", 320, 70), ("d", 220, 60), (" ", 80, 160), ("a", 240, 60), (" ", 80, 180)],
    }
    return seqs.get(slug, [("ArrowRight", 200, 100), (" ", 80, 150), ("ArrowLeft", 200, 100), (" ", 80, 150)])


TELEMETRY_EXPR = r"""(() => {
  const txt = (s) => { const el = document.querySelector(s); return el ? el.textContent.trim() : null; };
  const rect = (s) => {
    const el = document.querySelector(s);
    if (!el) return null;
    const r = el.getBoundingClientRect();
    return {x: Math.round(r.x), y: Math.round(r.y), w: Math.round(r.width), h: Math.round(r.height)};
  };
  const poster = document.querySelector('[data-sim-poster]');
  const posterHidden = !poster || poster.hasAttribute('hidden') || getComputedStyle(poster).display === 'none';
  const canvas = document.querySelector('canvas[data-sim-canvas]');
  const root = document.querySelector('[data-sim-root]');
  const paneRect = rect('.studio-pane');
  const simRect = rect('#sim');
  const studioOverlap = Boolean(
    paneRect && simRect && window.innerWidth > 900 && paneRect.x + paneRect.w > simRect.x + 2
  );
  const btns = Array.from(document.querySelectorAll('.sim-controls button')).map(b => {
    const r = b.getBoundingClientRect();
    return {text: b.textContent.trim(), w: Math.round(r.width), h: Math.round(r.height)};
  });
  return {
    mounted: canvas ? canvas.getAttribute('data-games-mounted') || canvas.getAttribute('data-studio-mounted') || '' : '',
    posterHidden,
    steps: Number((txt('[data-sim-steps]') || '0').replace(/[^0-9]/g, '')),
    invariant: txt('[data-sim-invariant]'),
    metric: txt('[data-sim-metric]'),
    toggleText: txt('button[data-sim-toggle]'),
    scenarioText: txt('button[data-sim-scenario]'),
    canvasRect: rect('canvas[data-sim-canvas]'),
    controlsRect: rect('.sim-controls'),
    readoutsRect: rect('.sim-readouts'),
    kbdRect: rect('.kbd-legend'),
    paneRect,
    simRect,
    studioOverlap,
    buttons: btns,
    innerWidth: window.innerWidth,
    innerHeight: window.innerHeight,
    scrollWidth: document.documentElement ? document.documentElement.scrollWidth : 0,
    scrollHeight: document.documentElement ? document.documentElement.scrollHeight : 0,
    readyState: document.readyState,
    activeTag: document.activeElement ? (document.activeElement.tagName + (document.activeElement.hasAttribute('data-sim-root') ? '[data-sim-root]' : '')) : null,
    hasRoot: Boolean(root),
  };
})()"""


def _classify_cdp_event(ev: dict[str, Any]) -> tuple[str, str] | None:
    m = ev.get("method")
    p = ev.get("params", {})
    if m == "Runtime.exceptionThrown":
        details = p.get("exceptionDetails", {})
        desc = details.get("exception", {}).get("description") or details.get("text")
        return ("console", f"exception: {desc}")
    if m == "Runtime.consoleAPICalled" and p.get("type") in ("error", "assert"):
        args = [str(a.get("value") or a.get("description") or "") for a in p.get("args", [])]
        return ("console", "console.error: " + " ".join(args))
    if m == "Log.entryAdded" and p.get("entry", {}).get("level") == "error":
        e = p["entry"]
        return ("console", f"log.error ({e.get('source')}): {e.get('text')}")
    if m == "Network.responseReceived":
        resp = p.get("response", {})
        status = int(resp.get("status", 200))
        url = str(resp.get("url", ""))
        if status >= 400 and not url.endswith("favicon.ico"):
            return ("http", f"HTTP {status} {url}")
    return None


def collect_console_errors(events: list[dict[str, Any]]) -> tuple[list[str], list[str]]:
    console_errs: list[str] = []
    http_errs: list[str] = []
    for item in (_classify_cdp_event(ev) for ev in events):
        if item is None:
            continue
        kind, msg = item
        (console_errs if kind == "console" else http_errs).append(msg)
    return console_errs, http_errs


def wait_for_wasm_boot(cdp: CdpClient, slug: str, timeout_sec: float = 15.0) -> dict[str, Any]:
    deadline = time.monotonic() + timeout_sec
    last: dict[str, Any] = {}
    while time.monotonic() < deadline:
        tel = cdp.eval_js(TELEMETRY_EXPR)
        if isinstance(tel, dict):
            last = tel
            if tel.get("hasRoot") and tel.get("posterHidden") and tel.get("steps", 0) > 0:
                return tel
        time.sleep(0.15)
    cdp.drain_events(0.1)
    c_err, h_err = collect_console_errors(cdp.events)
    raise RuntimeError(f"{slug} WASM failed to boot within {timeout_sec}s: last={last} console={c_err} http={h_err}")


def invariant_passes(text: str | None) -> bool:
    s = (text or "").strip()
    if not s:
        return False
    upper = s.upper()
    if "FAIL" in upper or "VIOLATION" in upper:
        return False
    return ("OK" in upper) or ("Z_16" in s and "z_range=[0,1]" in s)


def is_ai_label(scen: str) -> bool:
    return ("Mode: AI" in scen) or ("(AI)" in scen) or (scen.strip() == "Human / AI")


def is_human_label(scen: str) -> bool:
    return ("Mode: Human" in scen) or ("(Human)" in scen)


def ensure_human_mode(cdp: CdpClient) -> dict[str, Any]:
    tel = cdp.eval_js(TELEMETRY_EXPR)
    scen = str(tel.get("scenarioText") or "")
    if is_ai_label(scen):
        btn_rect = cdp.eval_js(
            "(() => { const b = document.querySelector('button[data-sim-scenario]'); if (!b) return null; b.scrollIntoView({block:'center'}); const r = b.getBoundingClientRect(); return {x: r.left + r.width/2, y: r.top + r.height/2}; })()"
        )
        if not btn_rect:
            raise RuntimeError("missing button[data-sim-scenario]")
        cdp.click_xy(float(btn_rect["x"]), float(btn_rect["y"]))
        time.sleep(0.15)
    tel2 = cdp.eval_js(TELEMETRY_EXPR)
    scen2 = str(tel2.get("scenarioText") or "")
    if not is_human_label(scen2):
        raise RuntimeError(f"failed to toggle Human mode, scenarioText='{scen2}'")
    return tel2


def focus_game_stage(cdp: CdpClient) -> None:
    rect = cdp.eval_js(
        "(() => { const c = document.querySelector('canvas[data-sim-canvas]'); if (!c) return null; c.scrollIntoView({block:'center'}); const r = c.getBoundingClientRect(); return {x: r.left + r.width/2, y: r.top + r.height/2}; })()"
    )
    if rect:
        cdp.click_xy(float(rect["x"]), float(rect["y"]))
    cdp.eval_js("document.querySelector('[data-sim-root]')?.focus()")
    time.sleep(0.08)


def test_studio_controls(cdp: CdpClient) -> dict[str, Any]:
    """Verify Game Studio dual-pane builder controls, training, and Break-It mutants."""
    info: dict[str, Any] = {}
    info["initial_invariant"] = cdp.eval_js("document.querySelector('[data-sim-invariant]')?.textContent.trim()")
    cdp.eval_js("document.querySelector('[data-studio-train]')?.click()")
    time.sleep(0.4)
    info["after_train_status"] = cdp.eval_js("document.querySelector('[data-studio-brain-status]')?.textContent.trim()")
    cdp.eval_js("document.querySelector('button[data-studio-mutant=\"bounds\"]')?.click()")
    time.sleep(0.35)
    info["mutant_bounds_inv"] = cdp.eval_js("document.querySelector('[data-sim-invariant]')?.textContent.trim()")
    cdp.eval_js("document.querySelector('button[data-studio-mutant=\"bounds\"]')?.click()")
    time.sleep(0.25)
    info["restored_inv"] = cdp.eval_js("document.querySelector('[data-sim-invariant]')?.textContent.trim()")
    return info


def _run_desktop_phase(cdp: CdpClient, slug: str, url: str, out_dir: Path) -> dict[str, Any]:
    cdp.call("Emulation.setDeviceMetricsOverride", {"width": 1440, "height": 900, "deviceScaleFactor": 1, "mobile": False})
    cdp.call("Page.navigate", {"url": url})
    t_ai0 = wait_for_wasm_boot(cdp, slug)
    time.sleep(0.9)
    t_ai1 = cdp.eval_js(TELEMETRY_EXPR)
    ai_png_path = out_dir / f"{slug}_desktop_ai.png"
    ai_png = cdp.capture_png(ai_png_path)
    c_rect = t_ai1.get("canvasRect") or {"x": 0, "y": 0, "w": 960, "h": 540}
    ai_px = png_non_uniform_stats(ai_png, (c_rect["x"], c_rect["y"], c_rect["x"] + c_rect["w"], c_rect["y"] + c_rect["h"]))

    t_human0 = ensure_human_mode(cdp)
    focus_game_stage(cdp)
    for key, hold_ms, pause_ms in play_sequence(slug):
        cdp.send_key(key, hold_ms=hold_ms)
        time.sleep(pause_ms / 1000.0)
    t_human1 = cdp.eval_js(TELEMETRY_EXPR)
    human_png_path = out_dir / f"{slug}_desktop_human.png"
    human_png = cdp.capture_png(human_png_path)
    ch_rect = t_human1.get("canvasRect") or c_rect
    human_px = png_non_uniform_stats(
        human_png,
        (ch_rect["x"], max(0, ch_rect["y"]), ch_rect["x"] + ch_rect["w"], min(900, ch_rect["y"] + ch_rect["h"])),
    )

    cdp.eval_js("document.querySelector('button[data-sim-toggle]')?.click()")
    time.sleep(0.15)
    t_paused = cdp.eval_js(TELEMETRY_EXPR)
    time.sleep(0.25)
    t_paused_wait = cdp.eval_js(TELEMETRY_EXPR)
    cdp.eval_js("document.querySelector('button[data-sim-toggle]')?.click()")
    time.sleep(0.15)
    cdp.eval_js("document.querySelector('button[data-sim-reset]')?.click()")
    time.sleep(0.25)
    t_reset = cdp.eval_js(TELEMETRY_EXPR)
    studio_info = test_studio_controls(cdp) if slug == "studio" else None

    return {
        "t_ai0": t_ai0,
        "t_ai1": t_ai1,
        "c_rect": c_rect,
        "ai_px": ai_px,
        "t_human0": t_human0,
        "t_human1": t_human1,
        "human_px": human_px,
        "t_paused": t_paused,
        "t_paused_wait": t_paused_wait,
        "t_reset": t_reset,
        "studio_info": studio_info,
        "ai_png_path": ai_png_path,
        "human_png_path": human_png_path,
    }


def _run_mobile_phase(cdp: CdpClient, slug: str, out_dir: Path) -> tuple[dict[str, Any], dict[str, Any], Path]:
    cdp.call("Emulation.setDeviceMetricsOverride", {"width": 375, "height": 812, "deviceScaleFactor": 2, "mobile": True})
    cdp.call("Page.reload", {"ignoreCache": True})
    t_mob0 = wait_for_wasm_boot(cdp, slug)
    ensure_human_mode(cdp)
    focus_game_stage(cdp)
    for key, hold_ms, pause_ms in play_sequence(slug)[:3]:
        cdp.send_key(key, hold_ms=hold_ms)
        time.sleep(pause_ms / 1000.0)
    t_mob1 = cdp.eval_js(TELEMETRY_EXPR)
    mob_png_path = out_dir / f"{slug}_mobile.png"
    cdp.capture_png(mob_png_path)
    return t_mob0, t_mob1, mob_png_path


def playtest_one_game(port: int, base_url: str, slug: str, out_dir: Path) -> dict[str, Any]:
    url = f"{base_url.rstrip('/')}/games/{slug}/"
    tab_id, ws_url = open_cdp_tab(port)
    cdp = CdpClient(ws_url, timeout=25.0)
    try:
        for domain in ("Page", "Runtime", "Log", "Network"):
            cdp.call(f"{domain}.enable")
        desk = _run_desktop_phase(cdp, slug, url, out_dir)
        t_mob0, t_mob1, mob_png_path = _run_mobile_phase(cdp, slug, out_dir)
        cdp.drain_events(0.1)
        console_errs, http_errs = collect_console_errors(cdp.events)

        t_ai0, t_ai1, c_rect = desk["t_ai0"], desk["t_ai1"], desk["c_rect"]
        t_human0, t_human1 = desk["t_human0"], desk["t_human1"]
        ctrl_rect = t_ai1.get("controlsRect") or {"y": 9999, "h": 0}
        kbd_rect = t_ai1.get("kbdRect") or {"y": 0, "h": 0}
        above_fold_desktop = bool(
            c_rect["y"] >= 0
            and (c_rect["y"] + c_rect["h"]) <= 900
            and (ctrl_rect["y"] + ctrl_rect["h"]) <= 900
            and (kbd_rect["y"] + kbd_rect["h"]) <= 900
        )
        mob_overflow = int(t_mob1.get("scrollWidth", 0)) - int(t_mob1.get("innerWidth", 375))
        mob_canvas_fits = bool((t_mob1.get("canvasRect") or {}).get("w", 0) <= int(t_mob1.get("innerWidth", 375)))
        min_btn_h = min((b["h"] for b in t_mob1.get("buttons", [])), default=0)
        studio_overlap = bool(t_ai1.get("studioOverlap") or t_human1.get("studioOverlap"))

        return {
            "slug": slug,
            "url": url,
            "ok": (
                len(console_errs) == 0
                and len(http_errs) == 0
                and t_human1["steps"] > t_human0["steps"]
                and invariant_passes(t_human1.get("invariant"))
                and desk["ai_px"]["non_bg_pixels"] > 0
                and desk["human_px"]["non_bg_pixels"] > 0
                and mob_overflow <= 0
                and mob_canvas_fits
                and not studio_overlap
            ),
            "console_errors": console_errs,
            "http_errors": http_errs,
            "desktop": {
                "steps_ai_start": t_ai0["steps"],
                "steps_ai_end": t_ai1["steps"],
                "metric_ai": t_ai1.get("metric"),
                "invariant_ai": t_ai1.get("invariant"),
                "steps_human_start": t_human0["steps"],
                "steps_human_end": t_human1["steps"],
                "metric_human": t_human1.get("metric"),
                "invariant_human": t_human1.get("invariant"),
                "paused_steps_frozen": desk["t_paused"]["steps"] == desk["t_paused_wait"]["steps"],
                "reset_steps_dropped": desk["t_reset"]["steps"] < t_human1["steps"] and desk["t_reset"]["steps"] <= 40,
                "above_fold": above_fold_desktop,
                "studio_overlap": studio_overlap,
                "canvas_rect": c_rect,
                "controls_rect": t_ai1.get("controlsRect"),
                "kbd_rect": t_ai1.get("kbdRect"),
                "readouts_rect": t_ai1.get("readoutsRect"),
                "ai_canvas_pixels": desk["ai_px"],
                "human_canvas_pixels": desk["human_px"],
                "screenshots": [str(desk["ai_png_path"]), str(desk["human_png_path"])],
            },
            "mobile": {
                "steps_start": t_mob0["steps"],
                "steps_end": t_mob1["steps"],
                "metric": t_mob1.get("metric"),
                "invariant": t_mob1.get("invariant"),
                "horizontal_overflow_px": mob_overflow,
                "canvas_fits_viewport": mob_canvas_fits,
                "min_button_height_px": min_btn_h,
                "canvas_rect": t_mob1.get("canvasRect"),
                "screenshot": str(mob_png_path),
            },
            "studio": desk["studio_info"],
        }
    finally:
        cdp.close()
        close_cdp_tab(port, tab_id)


def _probe_optional_route(base_url: str, slug: str) -> bool:
    try:
        req = urllib.request.Request(f"{base_url.rstrip('/')}/games/{slug}/", method="GET")
        with urllib.request.urlopen(req, timeout=4.0) as resp:
            return resp.status == 200
    except Exception:
        return False


def discover_games(base_url: str, explicit: str | None) -> list[str]:
    if explicit:
        games = [g.strip() for g in explicit.split(",") if g.strip()]
        if not games:
            raise RuntimeError("anti-vacuity: empty --games list")
        return games
    cat_req = urllib.request.Request(f"{base_url.rstrip('/')}/games/", method="GET")
    with urllib.request.urlopen(cat_req, timeout=5.0) as resp:
        if resp.status != 200:
            raise RuntimeError(f"/games/ returned HTTP {resp.status}")
    games = list(DEFAULT_GAMES)
    games.extend(opt for opt in OPTIONAL_GAMES if _probe_optional_route(base_url, opt))
    if len(games) < 11:
        raise RuntimeError(f"anti-vacuity: expected >= 11 games, discovered {len(games)}")
    return games


def _png_chunk(tag: bytes, data: bytes) -> bytes:
    return struct.pack("!I", len(data)) + tag + data + struct.pack("!I", zlib.crc32(tag + data) & 0xFFFFFFFF)


def self_test() -> None:
    for size in (12, 300):
        raw = os.urandom(size)
        frame = encode_ws_frame(raw, opcode=0x1)
        assert frame[0] == 0x81
        assert frame[1] & 0x80 == 0x80

    ihdr = struct.pack("!IIBBBBB", 8, 8, 8, 2, 0, 0, 0)
    scanlines = b"".join(b"\x00" + (b"\x0a\x0a\x0a" * 4 + b"\xff\xb0\x00" * 4) for _ in range(8))
    comp = zlib.compress(scanlines)
    png = b"\x89PNG\r\n\x1a\n" + _png_chunk(b"IHDR", ihdr) + _png_chunk(b"IDAT", comp) + _png_chunk(b"IEND", b"")
    stats = png_non_uniform_stats(png)
    assert stats["non_bg_pixels"] > 0 and stats["unique_samples"] == 2, stats

    # 3. Missing public_dir fails loudly
    with tempfile.TemporaryDirectory() as tmp:
        tdir = Path(tmp)
        try:
            start_static_server(tdir / "missing")
            raise AssertionError("expected RuntimeError on missing dir")
        except RuntimeError:
            pass

        # 4. Missing chrome binary fails loudly
        try:
            start_chrome("/nonexistent/chrome-bin-999", find_free_port(), tdir / "prof")
            raise AssertionError("expected RuntimeError on missing chrome")
        except RuntimeError:
            pass

        # 5. Vacuous --games list fails loudly
        try:
            discover_games("http://127.0.0.1:1", " , ")
            raise AssertionError("expected RuntimeError on empty games")
        except RuntimeError:
            pass

    print("game_fun_cdp: self-test PASS")


def _parse_cli_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description="Playtest interactive.paiml.com/games/ via headless CDP.")
    parser.add_argument("--self-test", action="store_true")
    parser.add_argument("--base-url", default="")
    parser.add_argument("--public-dir", default="")
    parser.add_argument("--out-dir", default="")
    parser.add_argument("--games", default="")
    parser.add_argument("--chrome-bin", default="/usr/local/bin/chrome-headless-shell")
    return parser.parse_args()


def _run_game_safe(cdp_port: int, base_url: str, slug: str, out_dir: Path) -> dict[str, Any]:
    try:
        res = playtest_one_game(cdp_port, base_url, slug, out_dir)
    except Exception as exc:
        res = {
            "slug": slug,
            "url": f"{base_url.rstrip('/')}/games/{slug}/",
            "ok": False,
            "error": str(exc),
            "console_errors": [str(exc)],
            "http_errors": [],
            "desktop": {},
            "mobile": {},
            "studio": None,
        }
    _print_game_line(slug, res)
    return res


def _print_game_line(slug: str, res: dict[str, Any]) -> None:
    if res.get("error"):
        print(f"[FAIL] {slug:16s} ERROR: {res['error']}", flush=True)
        return
    d = res.get("desktop", {})
    m = res.get("mobile", {})
    tag = "PASS" if res["ok"] else "FAIL"
    print(
        f"[{tag}] {slug:16s} "
        f"AI({d.get('steps_ai_end', 0):4d}) Human({d.get('steps_human_start', 0)}->{d.get('steps_human_end', 0)}) "
        f"fold={d.get('above_fold')} mob_ov={m.get('horizontal_overflow_px')}px "
        f"errs={len(res['console_errors'])+len(res['http_errors'])} metric={d.get('metric_human')!r}",
        flush=True,
    )


def _cleanup_runtime(chrome: subprocess.Popen[bytes] | None, srv: ReusableThreadingServer | None, user_dir: Path) -> None:
    if chrome is not None:
        chrome.terminate()
        try:
            chrome.wait(timeout=5)
        except subprocess.TimeoutExpired:
            chrome.kill()
    if srv is not None:
        srv.shutdown()
        srv.server_close()
    shutil.rmtree(user_dir, ignore_errors=True)


def main() -> int:
    args = _parse_cli_args()
    if args.self_test:
        self_test()
        return 0
    if bool(args.base_url) == bool(args.public_dir) or not args.out_dir:
        print("error: specify --out-dir and exactly one of --base-url or --public-dir", file=sys.stderr)
        return 2

    out_dir = Path(args.out_dir)
    out_dir.mkdir(parents=True, exist_ok=True)
    srv: ReusableThreadingServer | None = None
    chrome: subprocess.Popen[bytes] | None = None
    user_dir = Path(tempfile.mkdtemp(prefix="game-fun-cdp-"))

    try:
        if args.public_dir:
            srv, http_port = start_static_server(Path(args.public_dir))
            base_url = f"http://127.0.0.1:{http_port}"
        else:
            base_url = args.base_url.rstrip("/")

        games = discover_games(base_url, args.games or None)
        cdp_port = find_free_port()
        chrome = start_chrome(args.chrome_bin, cdp_port, user_dir)
        results = [_run_game_safe(cdp_port, base_url, slug, out_dir) for slug in games]
        failed = [r["slug"] for r in results if not r["ok"]]
        report = {
            "base_url": base_url,
            "total": len(results),
            "passed": len(results) - len(failed),
            "failed": failed,
            "games": results,
        }
        (out_dir / "report.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
        if failed:
            print(f"FAILED games: {failed}", file=sys.stderr)
            return 1
        print(f"game_fun_cdp: {report['passed']}/{report['total']} games passed -> {out_dir / 'report.json'}")
        return 0
    finally:
        _cleanup_runtime(chrome, srv, user_dir)


if __name__ == "__main__":
    raise SystemExit(main())
