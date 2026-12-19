import cfg
import security
import socket
import threading

import linux_common as lc

MOUSE_PORT = cfg.get_int("mouse_sv_linux", "mouse_port", 1213)
REMOTE_W, REMOTE_H = cfg.get_int("mouse_sv_linux", "remote_w", 1920), cfg.get_int("mouse_sv_linux", "remote_h", 1080)
DISPLAY_RECT_OVERRIDE = cfg.get_rect("mouse_sv_linux", "display_rect_override")
BUTTONS = {'L': 1, 'M': 2, 'R': 3}


class Wheel:

    def __init__(self):
        self.v = 0
        self.h = 0

    def add(self, vertical, delta):
        if vertical:
            self.v += delta
            acc, up, down = self.v, 4, 5
        else:
            self.h += delta
            acc, up, down = self.h, 7, 6
        while acc >= 120:
            lc.fake_button(up, True); lc.fake_button(up, False)
            acc -= 120
        while acc <= -120:
            lc.fake_button(down, True); lc.fake_button(down, False)
            acc += 120
        if vertical:
            self.v = acc
        else:
            self.h = acc


def handle_command(line, rect, held, wheel):
    parts = line.strip().split(',')
    cmd = parts[0]
    left, top, right, bottom = rect
    if cmd == 'M':
        x = max(0, min(REMOTE_W - 1, int(parts[1])))
        y = max(0, min(REMOTE_H - 1, int(parts[2])))
        lc.fake_motion(left + x * (right - left - 1) // (REMOTE_W - 1),
                       top + y * (bottom - top - 1) // (REMOTE_H - 1))
    elif cmd == 'R':
        dx, dy = int(parts[1]), int(parts[2])
        if dx or dy:
            lc.fake_motion_rel(dx, dy)
    elif cmd == 'D':
        lc.fake_button(BUTTONS[parts[1]], True)
        held.add(parts[1])
    elif cmd == 'U':
        lc.fake_button(BUTTONS[parts[1]], False)
        held.discard(parts[1])
    elif cmd == 'W':
        wheel.add(True, int(parts[1]))
    elif cmd == 'H':
        wheel.add(False, int(parts[1]))


def handle_client(conn, rect):
    held = set()
    wheel = Wheel()
    buf = b''
    try:
        conn.sendall(b"LOCK,0\n")
    except OSError:
        pass
    try:
        while True:
            data = conn.recv(4096)
            if not data:
                break
            buf += data
            lines = buf.split(b'\n')
            buf = lines.pop()
            for i, line in enumerate(lines):
                if line.startswith(b'M,') and i + 1 < len(lines) and lines[i + 1].startswith(b'M,'):
                    continue
                try:
                    handle_command(line.decode('ascii', 'ignore'), rect, held, wheel)
                except (ValueError, IndexError, KeyError) as e:
                    print(f"[mouse] bad command {line!r}: {e}")
    except OSError:
        pass
    finally:
        for b in list(held):
            try:
                lc.fake_button(BUTTONS[b], False)
            except Exception:
                pass
        try:
            conn.close()
        except Exception:
            pass


def run_mouse_server():
    srv = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    srv.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    srv.bind(("0.0.0.0", MOUSE_PORT))
    srv.listen(2)
    print(f"[mouse] Listening on TCP {MOUSE_PORT} (X11/XTest, DISPLAY={lc.os.environ.get('DISPLAY')})")
    rect = (0, 0, REMOTE_W, REMOTE_H)
    while True:
        try:
            conn, addr = srv.accept()
            if not security.allow(conn, "[mouse]"):
                continue
            conn.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
            conn.setsockopt(socket.SOL_SOCKET, socket.SO_KEEPALIVE, 1)
            print(f"[mouse] client connected: {addr}")
            try:
                rect = DISPLAY_RECT_OVERRIDE or lc.get_display_rect()
                print(f"[mouse] using display rect: {rect}")
            except Exception as e:
                print(f"[mouse] could not detect display, reusing old position: {e}")
            threading.Thread(target=handle_client, args=(conn, rect), daemon=True).start()
        except Exception as e:
            print(f"[mouse] tcp error: {e}")


if __name__ == "__main__":
    run_mouse_server()
