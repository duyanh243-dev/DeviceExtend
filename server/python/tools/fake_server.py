#!/usr/bin/env python3
import argparse
import socket
import struct
import threading
import time
import io

try:
    from PIL import Image, ImageDraw, ImageFont
except ImportError:
    raise SystemExit("Pillow missing. Install with:  pip3 install pillow")

MONITOR_PORT, MOUSE_PORT, TOUCH_PORT = 1212, 1213, 1216
W, H = 1280, 720
REMOTE_W, REMOTE_H = 1920, 1080

state = {"x": REMOTE_W // 2, "y": REMOTE_H // 2, "L": False, "R": False, "M": False, "cmds": 0}
lock = threading.Lock()


def load_font(size):
    for path in ("/Library/Fonts/Arial.ttf", "/System/Library/Fonts/Helvetica.ttc",
                 "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", "C:/Windows/Fonts/arial.ttf"):
        try:
            return ImageFont.truetype(path, size)
        except Exception:
            pass
    return ImageFont.load_default()


FONT, FONT_S = load_font(36), load_font(22)


def make_frame(n, quality):
    img = Image.new("RGB", (W, H), (20, 24, 40))
    d = ImageDraw.Draw(img)
    for gx in range(0, W + 1, 80):
        d.line([(gx, 0), (gx, H)], fill=(45, 52, 80))
    for gy in range(0, H + 1, 80):
        d.line([(0, gy), (W, gy)], fill=(45, 52, 80))
    d.rectangle([0, 0, W - 1, H - 1], outline=(0, 180, 216), width=6)
    for (cx, cy, t) in ((10, 10, "TL"), (W - 70, 10, "TR"), (10, H - 40, "BL"), (W - 70, H - 40, "BR")):
        d.text((cx, cy), t, fill=(0, 180, 216), font=FONT_S)

    d.text((W // 2 - 260, 120), time.strftime("%H:%M:%S"), fill=(255, 255, 255), font=FONT)
    d.text((W // 2 - 260, 170), "frame %d" % n, fill=(200, 200, 200), font=FONT_S)

    bx = int((1 + __import__("math").sin(n / 20.0)) / 2 * (W - 140)) + 20
    d.rectangle([bx, 300, bx + 100, 400], fill=(0, 180, 216))

    with lock:
        x, y, down, cmds = state["x"], state["y"], state["L"], state["cmds"]
    px, py = x * W // REMOTE_W, y * H // REMOTE_H
    col = (255, 220, 0) if down else (255, 60, 60)
    d.line([(px - 30, py), (px + 30, py)], fill=col, width=3)
    d.line([(px, py - 30), (px, py + 30)], fill=col, width=3)
    d.ellipse([px - 8, py - 8, px + 8, py + 8], outline=col, width=3)
    d.text((10, H // 2), "mouse=(%d,%d) L=%s cmds=%d" % (x, y, down, cmds), fill=col, font=FONT_S)

    buf = io.BytesIO()
    img.save(buf, "JPEG", quality=quality)
    return buf.getvalue()


def serve_monitor(fps, quality):
    srv = socket.socket(); srv.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    srv.bind(("0.0.0.0", MONITOR_PORT)); srv.listen(1)
    print("[monitor] listening on", MONITOR_PORT)
    while True:
        conn, addr = srv.accept()
        conn.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
        print("[monitor] client connected:", addr)
        n, nxt = 0, time.perf_counter()
        try:
            while True:
                data = make_frame(n, quality)
                conn.sendall(struct.pack("<I", len(data)) + data)
                n += 1
                nxt += 1.0 / fps
                delay = nxt - time.perf_counter()
                if delay > 0:
                    time.sleep(delay)
                else:
                    nxt = time.perf_counter()
        except OSError as e:
            print("[monitor] client disconnected:", e)
        finally:
            conn.close()


def handle_mouse(conn, addr):
    print("[mouse] client connected:", addr)
    buf = b""
    try:
        while True:
            data = conn.recv(4096)
            if not data:
                break
            buf += data
            lines = buf.split(b"\n"); buf = lines.pop()
            for raw in lines:
                line = raw.decode("ascii", "ignore").strip()
                p = line.split(",")
                with lock:
                    state["cmds"] += 1
                    if p[0] == "M" and len(p) == 3:
                        state["x"] = max(0, min(REMOTE_W - 1, int(p[1])))
                        state["y"] = max(0, min(REMOTE_H - 1, int(p[2])))
                    elif p[0] in ("D", "U") and len(p) == 2 and p[1] in ("L", "R", "M"):
                        state[p[1]] = (p[0] == "D")
                if p[0] != "M":
                    print("[mouse]", line)
    except (OSError, ValueError) as e:
        print("[mouse] error:", e)
    finally:
        with lock:
            state["L"] = state["R"] = state["M"] = False
        conn.close()
        print("[mouse] client disconnected")


def handle_touch(conn, addr):
    print("[touch] client connected:", addr)
    buf = b""
    try:
        while True:
            data = conn.recv(4096)
            if not data:
                break
            buf += data
            lines = buf.split(b"\n"); buf = lines.pop()
            for raw in lines:
                line = raw.decode("ascii", "ignore").strip()
                p = line.split(",")
                if p[0] != "T" or len(p) < 2 or len(p) != 2 + 4 * int(p[1]):
                    print("[touch] BAD:", line)
                    continue
                states = [p[3 + 4 * i] for i in range(int(p[1]))]
                if any(s != "1" for s in states):
                    print("[touch]", line)
    except (OSError, ValueError) as e:
        print("[touch] error:", e)
    finally:
        conn.close()
        print("[touch] client disconnected")


def serve_touch():
    srv = socket.socket(); srv.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    srv.bind(("0.0.0.0", TOUCH_PORT)); srv.listen(2)
    print("[touch] listening on", TOUCH_PORT)
    while True:
        conn, addr = srv.accept()
        conn.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
        threading.Thread(target=handle_touch, args=(conn, addr), daemon=True).start()


def serve_mouse():
    srv = socket.socket(); srv.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    srv.bind(("0.0.0.0", MOUSE_PORT)); srv.listen(2)
    print("[mouse] listening on", MOUSE_PORT)
    while True:
        conn, addr = srv.accept()
        conn.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
        threading.Thread(target=handle_mouse, args=(conn, addr), daemon=True).start()


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("--fps", type=int, default=30)
    ap.add_argument("--quality", type=int, default=60)
    a = ap.parse_args()
    threading.Thread(target=serve_mouse, daemon=True).start()
    threading.Thread(target=serve_touch, daemon=True).start()
    try:
        serve_monitor(a.fps, a.quality)
    except KeyboardInterrupt:
        print("\nbye")
