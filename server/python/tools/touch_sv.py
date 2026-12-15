import cfg
import security
import ctypes
import socket
import threading
import time

import debug
import monitor_server as ms

TOUCH_PORT = cfg.get_int("touch_sv", "touch_port", 1216)
REMOTE_W, REMOTE_H = cfg.get_int("touch_sv", "remote_w", 1920), cfg.get_int("touch_sv", "remote_h", 1080)
MAX_TOUCHES = cfg.get_int("touch_sv", "max_touches", 10)

PT_TOUCH = 2
POINTER_FLAG_INRANGE = 0x00000002
POINTER_FLAG_INCONTACT = 0x00000004
POINTER_FLAG_DOWN = 0x00010000
POINTER_FLAG_UPDATE = 0x00020000
POINTER_FLAG_UP = 0x00040000
ERROR_INVALID_PARAMETER = 87
ERROR_TIMEOUT = 1460
KEEPALIVE_INTERVAL = cfg.get_float("touch_sv", "keepalive_interval", 0.08)
TOUCH_FEEDBACK_DEFAULT = 0x1
TOUCH_MASK_CONTACTAREA = 0x1
TOUCH_MASK_ORIENTATION = 0x2
TOUCH_MASK_PRESSURE = 0x4

FLAGS_DOWN = POINTER_FLAG_DOWN | POINTER_FLAG_INRANGE | POINTER_FLAG_INCONTACT
FLAGS_UPDATE = POINTER_FLAG_UPDATE | POINTER_FLAG_INRANGE | POINTER_FLAG_INCONTACT
FLAGS_UP = POINTER_FLAG_UP


class POINT(ctypes.Structure):
    _fields_ = (("x", ctypes.c_int32), ("y", ctypes.c_int32))


class RECT(ctypes.Structure):
    _fields_ = (("left", ctypes.c_int32), ("top", ctypes.c_int32),
                ("right", ctypes.c_int32), ("bottom", ctypes.c_int32))


class POINTER_INFO(ctypes.Structure):
    _fields_ = (("pointerType", ctypes.c_uint32), ("pointerId", ctypes.c_uint32),
                ("frameId", ctypes.c_uint32), ("pointerFlags", ctypes.c_uint32),
                ("sourceDevice", ctypes.c_void_p), ("hwndTarget", ctypes.c_void_p),
                ("ptPixelLocation", POINT), ("ptHimetricLocation", POINT),
                ("ptPixelLocationRaw", POINT), ("ptHimetricLocationRaw", POINT),
                ("dwTime", ctypes.c_uint32), ("historyCount", ctypes.c_uint32),
                ("InputData", ctypes.c_int32), ("dwKeyStates", ctypes.c_uint32),
                ("PerformanceCount", ctypes.c_uint64), ("ButtonChangeType", ctypes.c_uint32))


class POINTER_TOUCH_INFO(ctypes.Structure):
    _fields_ = (("pointerInfo", POINTER_INFO), ("touchFlags", ctypes.c_uint32),
                ("touchMask", ctypes.c_uint32), ("rcContact", RECT), ("rcContactRaw", RECT),
                ("orientation", ctypes.c_uint32), ("pressure", ctypes.c_uint32))


def make_contact(pid, flags, px, py):
    t = POINTER_TOUCH_INFO()
    pi = t.pointerInfo
    pi.pointerType = PT_TOUCH
    pi.pointerId = pid
    pi.pointerFlags = flags
    pi.ptPixelLocation.x = px
    pi.ptPixelLocation.y = py
    t.touchMask = TOUCH_MASK_CONTACTAREA | TOUCH_MASK_ORIENTATION | TOUCH_MASK_PRESSURE
    t.rcContact.left, t.rcContact.right = px - 2, px + 2
    t.rcContact.top, t.rcContact.bottom = py - 2, py + 2
    t.orientation = 90
    t.pressure = 1024
    return t


class Injector:

    def __init__(self):
        self.user32 = ctypes.windll.user32
        self.user32.InitializeTouchInjection.argtypes = [ctypes.c_uint32, ctypes.c_uint32]
        self.user32.InitializeTouchInjection.restype = ctypes.c_int
        self.user32.InjectTouchInput.argtypes = [ctypes.c_uint32, ctypes.POINTER(POINTER_TOUCH_INFO)]
        self.user32.InjectTouchInput.restype = ctypes.c_int
        self.lock = threading.Lock()
        self.active = {}
        self.ready = False
        self.last_report = 0.0
        self.last_inject = time.monotonic()

    def init(self):
        if not self.user32.InitializeTouchInjection(MAX_TOUCHES, TOUCH_FEEDBACK_DEFAULT):
            err = ctypes.GetLastError()
            print(f"[touch] InitializeTouchInjection failed (code {err}). Requires Windows 8 or later, a real login session "
                  "(not a service), and the same privileges as the window being controlled.")
            return False
        self.ready = True
        return True

    def inject(self, contacts):
        with self.lock:
            downs, lifts = set(), set()
            changed = False
            for pid, state, px, py in contacts:
                if state == "up":
                    if pid in self.active:
                        changed = changed or self.active[pid] != (px, py)
                        self.active[pid] = (px, py)
                        lifts.add(pid)
                else:
                    changed = True
                    if pid not in self.active:
                        downs.add(pid)
                    self.active[pid] = (px, py)
            ok = True
            if changed:
                ok = self._send([make_contact(pid, FLAGS_DOWN if pid in downs else FLAGS_UPDATE, px, py)
                                 for pid, (px, py) in self.active.items()])
            if lifts and self.active:
                frame = [make_contact(pid, FLAGS_UP if pid in lifts else FLAGS_UPDATE, px, py)
                         for pid, (px, py) in self.active.items()]
                for pid in lifts:
                    self.active.pop(pid, None)
                ok = self._send(frame, releasing=True) and ok
            return ok

    def _send(self, batch, releasing=False):
        arr = (POINTER_TOUCH_INFO * len(batch))(*batch)
        ok = self.user32.InjectTouchInput(len(batch), arr)
        self.last_inject = time.monotonic()
        if ok:
            return True
        err = ctypes.GetLastError()
        detail = [(c.pointerInfo.pointerId, hex(c.pointerInfo.pointerFlags),
                   c.pointerInfo.ptPixelLocation.x, c.pointerInfo.ptPixelLocation.y) for c in batch]
        message = (f"[touch] InjectTouchInput failed (code {err}) contacts(id, flags, x, y)={detail} "
                   f"tracked ids={sorted(self.active)}")
        if releasing and err == ERROR_INVALID_PARAMETER:
            debug.log(message + " (Windows no longer tracks this contact, ignored)")
            return False
        if debug.ENABLED:
            print(message)
        elif self.last_inject - self.last_report > 1.0:
            self.last_report = self.last_inject
            print(f"[touch] InjectTouchInput failed (code {err}). Set debug = True in config.cfg for details.")
        if err in (ERROR_INVALID_PARAMETER, ERROR_TIMEOUT):
            self._reset([c.pointerInfo.pointerId for c in batch])
            self.active.clear()
        return False

    def _reset(self, ids):
        ups = [make_contact(pid, FLAGS_UP, 0, 0) for pid in ids]
        arr = (POINTER_TOUCH_INFO * len(ups))(*ups)
        self.user32.InjectTouchInput(len(ups), arr)

    def keepalive(self):
        with self.lock:
            if not self.active or time.monotonic() - self.last_inject < KEEPALIVE_INTERVAL:
                return
            self._send([make_contact(pid, FLAGS_UPDATE, px, py) for pid, (px, py) in self.active.items()])

    def release_all(self):
        with self.lock:
            batch = [make_contact(pid, FLAGS_UP, px, py) for pid, (px, py) in self.active.items()]
            self.active.clear()
            if batch:
                self._send(batch, releasing=True)


def parse_frame(line):
    parts = line.strip().split(',')
    if parts[0] != 'T':
        raise ValueError("not a T command")
    n = int(parts[1])
    if not 0 <= n <= MAX_TOUCHES or len(parts) != 2 + 4 * n:
        raise ValueError("wrong finger count")
    out = []
    for i in range(n):
        pid, st, x, y = (int(v) for v in parts[2 + 4 * i: 6 + 4 * i])
        if not 0 <= pid < MAX_TOUCHES or st not in (0, 1, 2):
            raise ValueError("id/state out of range")
        out.append((pid, ('down', 'move', 'up')[st], x, y))
    return out


def to_pixels(x, y, rect):
    left, top, right, bottom = rect
    x = max(0, min(REMOTE_W - 1, x))
    y = max(0, min(REMOTE_H - 1, y))
    return (left + x * (right - left - 1) // (REMOTE_W - 1),
            top + y * (bottom - top - 1) // (REMOTE_H - 1))


def only_moves(contacts):
    return all(c[1] == 'move' for c in contacts)


def handle_client(conn, injector, rect):
    buf = b''
    try:
        while True:
            data = conn.recv(4096)
            if not data:
                break
            buf += data
            lines = buf.split(b'\n')
            buf = lines.pop()
            frames = []
            for line in lines:
                try:
                    frames.append(parse_frame(line.decode('ascii', 'ignore')))
                except (ValueError, IndexError) as e:
                    print(f"[touch] bad command {line!r}: {e}")
            for i, contacts in enumerate(frames):
                if only_moves(contacts) and i + 1 < len(frames):
                    continue
                injector.inject([(pid, st, *to_pixels(x, y, rect)) for pid, st, x, y in contacts])
    except OSError:
        pass
    finally:
        injector.release_all()
        try:
            conn.close()
        except Exception:
            pass


def run_touch_server():
    import winpower
    winpower.init_process("[touch]")
    ms.enable_dpi_awareness()
    injector = Injector()
    if not injector.init():
        return
    srv = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    srv.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    srv.bind(("0.0.0.0", TOUCH_PORT))
    srv.listen(2)
    print(f"[touch] Listening on TCP {TOUCH_PORT} (Touch Injection, max {MAX_TOUCHES} fingers)")

    def keepalive_loop():
        while True:
            time.sleep(KEEPALIVE_INTERVAL / 2)
            try:
                injector.keepalive()
            except Exception as e:
                print(f"[touch] keepalive error: {e}")

    threading.Thread(target=keepalive_loop, daemon=True).start()
    rect = (0, 0, REMOTE_W, REMOTE_H)
    while True:
        try:
            conn, addr = srv.accept()
            if not security.allow(conn, "[touch]"):
                continue
            conn.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
            conn.setsockopt(socket.SOL_SOCKET, socket.SO_KEEPALIVE, 1)
            print(f"[touch] client connected: {addr}")
            injector.release_all()
            try:
                rect = ms.get_display_rect() or rect
                debug.log(f"[touch] using display rect: {rect}")
            except Exception as e:
                print(f"[touch] could not detect display, reusing old position: {e}")
            threading.Thread(target=handle_client, args=(conn, injector, rect), daemon=True).start()
        except Exception as e:
            print(f"[touch] tcp error: {e}")


if __name__ == "__main__":
    run_touch_server()
