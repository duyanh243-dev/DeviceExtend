import cfg
import os
import re
import subprocess
import threading
import time

# ====== ONLY CHANGE HERE ======================================================================
# Streamed display, shared by monitor_server / h264_server / mouse_sv_linux:
#   0 = PRIMARY display;   n > 0 = n-th SECONDARY display (ordered left to right)
OUTPUT_IDX = cfg.get_int("linux_common", "output_idx", 0)
# =================================================================================================

RETRY_SECONDS = cfg.get_num("linux_common", "retry_seconds", 3)


def setup_display_env():
    os.environ.setdefault("DISPLAY", ":0")
    if "XAUTHORITY" not in os.environ:
        p = os.path.join(os.path.expanduser("~"), ".Xauthority")
        if os.path.exists(p):
            os.environ["XAUTHORITY"] = p


setup_display_env()

_tl = threading.local()


def _display():
    d = getattr(_tl, "display", None)
    if d is None:
        from Xlib import display
        d = display.Display()
        _tl.display = d
    return d


# ---- Displays -------------------------------------------------------------------------------------
_MON_RE = re.compile(r"^\s*\d+:\s+([+*]*)(\S+)\s+(\d+)/\d+x(\d+)/\d+\+(-?\d+)\+(-?\d+)")


def list_monitors():
    try:
        out = subprocess.run(["xrandr", "--listmonitors"], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
                             universal_newlines=True, timeout=5).stdout
    except Exception:
        return []
    result = []
    for line in out.splitlines():
        m = _MON_RE.match(line)
        if not m:
            continue
        flags, name, w, h, x, y = m.groups()
        w, h, x, y = int(w), int(h), int(x), int(y)
        result.append({"rect": (x, y, x + w, y + h), "primary": "*" in flags, "device": name})
    return result


def get_display_rect(idx=None):
    idx = OUTPUT_IDX if idx is None else idx
    mons = list_monitors()
    if not mons:
        g = _display().screen().root.get_geometry()
        return (0, 0, g.width, g.height)
    primary = next((m for m in mons if m["primary"]), mons[0])
    chosen = primary
    if idx > 0:
        extras = sorted((m for m in mons if m is not primary), key=lambda m: m["rect"][:2])
        if idx - 1 < len(extras):
            chosen = extras[idx - 1]
        else:
            print(f"[x11] WARNING: no secondary display number {idx}, using the primary display.")
    return chosen["rect"]


def get_cursor_pos():
    try:
        q = _display().screen().root.query_pointer()
        return q.root_x, q.root_y
    except Exception:
        return None


# ---- Screen capture --------------------------------------------------------------------------------
class X11Camera:

    def __init__(self, idx):
        self.idx = idx
        self._fps = 60
        self._next = 0.0
        self._mon = None
        self._tl = threading.local()

    def start(self, target_fps=60, video_mode=True):
        l, t, r, b = get_display_rect(self.idx)
        self._mon = {"left": l, "top": t, "width": r - l, "height": b - t}
        self._fps = max(1, target_fps)
        self._next = time.perf_counter()

    def get_latest_frame(self):
        import numpy as np
        now = time.perf_counter()
        if self._next > now:
            time.sleep(self._next - now)
        self._next = max(self._next + 1.0 / self._fps, time.perf_counter() - 1.0 / self._fps)
        sct = getattr(self._tl, "sct", None)
        if sct is None:
            import mss
            sct = mss.mss()
            self._tl.sct = sct
        shot = sct.grab(self._mon)
        arr = np.frombuffer(shot.bgra, dtype=np.uint8).reshape(shot.height, shot.width, 4)
        return np.ascontiguousarray(arr[:, :, :3])

    def stop(self):
        sct = getattr(self._tl, "sct", None)
        if sct is not None:
            try:
                sct.close()
            except Exception:
                pass
            self._tl.sct = None


def create_camera(idx=None):
    idx = OUTPUT_IDX if idx is None else idx
    attempt = 0
    while True:
        attempt += 1
        try:
            _display()
            import mss  # noqa: F401  (fail early if not installed)
            return X11Camera(idx)
        except ImportError as e:
            print(f"[x11] Missing library: {e}. Install: sudo apt install python3-mss python3-xlib")
        except Exception as e:
            if attempt == 1:
                print(f"[x11] Could not connect to X display (DISPLAY={os.environ.get('DISPLAY')}): {e}")
                print("[x11] Run inside an xfce4 session, or set DISPLAY and XAUTHORITY (see the top of linux_common.py).")
        print(f"[x11] Retrying in {RETRY_SECONDS} seconds...")
        time.sleep(RETRY_SECONDS)


# ---- Mouse / key emulation (XTest) -----------------------------------------------------------------
_x_lock = threading.Lock()
_xtest_display = None


def _xt():
    global _xtest_display
    if _xtest_display is None:
        from Xlib import display
        _xtest_display = display.Display()
        if not _xtest_display.has_extension("XTEST"):
            raise RuntimeError("X server has no XTEST extension")
    return _xtest_display


def fake_motion(x, y):
    from Xlib import X
    from Xlib.ext import xtest
    with _x_lock:
        d = _xt()
        xtest.fake_input(d, X.MotionNotify, 0, x=int(x), y=int(y))
        d.flush()


def fake_motion_rel(dx, dy):
    from Xlib import X
    from Xlib.ext import xtest
    with _x_lock:
        d = _xt()
        xtest.fake_input(d, X.MotionNotify, 1, x=int(dx), y=int(dy))
        d.flush()


def fake_button(button, down):
    from Xlib import X
    from Xlib.ext import xtest
    with _x_lock:
        d = _xt()
        xtest.fake_input(d, X.ButtonPress if down else X.ButtonRelease, int(button))
        d.flush()


def fake_key(keycode, down):
    from Xlib import X
    from Xlib.ext import xtest
    with _x_lock:
        d = _xt()
        xtest.fake_input(d, X.KeyPress if down else X.KeyRelease, int(keycode))
        d.flush()


def keysym_to_keycode(name):
    from Xlib import XK
    with _x_lock:
        sym = XK.string_to_keysym(name)
        if not sym:
            return 0
        return _xt().keysym_to_keycode(sym)
