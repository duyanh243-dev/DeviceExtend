import cfg
import atexit
import os
import threading
import time

import debug

ENABLED = cfg.get_bool("display_mode", "enabled", True)
MIN_PC_WIDTH = cfg.get_int("display_mode", "min_pc_width", 1280)
MAX_PC_WIDTH = cfg.get_int("display_mode", "max_pc_width", 1920)
ASPECT_TOL = cfg.get_float("display_mode", "aspect_tol", 0.02)

_state = {"device": None, "orig": None, "changed": False}
_lock = threading.Lock()
_hooks_installed = False
_ctrl_handler = None


def _pick_device(output_idx):
    import win32api
    mons = []
    for hmon, _, _ in win32api.EnumDisplayMonitors(None, None):
        info = win32api.GetMonitorInfo(hmon)
        mons.append((info["Device"], tuple(info["Monitor"]), bool(info["Flags"] & 1)))
    if not mons:
        return None
    primary = next((m for m in mons if m[2]), mons[0])
    if output_idx > 0:
        extras = sorted((m for m in mons if not m[2]), key=lambda m: m[1][:2])
        if output_idx - 1 < len(extras):
            return extras[output_idx - 1][0]
        print("[display] No 2nd screen -> using the primary screen.")
    return primary[0]


def _modes(device):
    import win32api
    out, i = [], 0
    while True:
        try:
            dm = win32api.EnumDisplaySettings(device, i)
        except Exception:
            break
        if dm is None:
            break
        out.append(dm)
        i += 1
    return out


def _choose_mode(modes, w, h, cur_bpp, cur_freq):
    cand = [m for m in modes if m.PelsWidth == w and m.PelsHeight == h and m.BitsPerPel == cur_bpp]
    if not cand:
        cand = [m for m in modes if m.PelsWidth == w and m.PelsHeight == h]
    if not cand:
        return None
    below = [m for m in cand if m.DisplayFrequency <= cur_freq]
    return max(below or cand, key=lambda m: m.DisplayFrequency)


def _pick_size(modes, dev_w, dev_h):
    aspect = dev_w / dev_h
    sizes = {(max(m.PelsWidth, m.PelsHeight), min(m.PelsWidth, m.PelsHeight)) for m in modes}
    ok = [s for s in sizes if s[0] >= 640 and s[1] >= 480 and s[0] <= MAX_PC_WIDTH
          and abs(s[0] / s[1] - aspect) / aspect <= ASPECT_TOL]
    if not ok:
        return None
    want = min(MAX_PC_WIDTH, max(MIN_PC_WIDTH, dev_w))
    big = [s for s in ok if s[0] >= want]
    if big:
        return min(big, key=lambda s: (s[0], abs(s[0] / s[1] - aspect)))
    return max(ok)


def current_size(output_idx):
    if os.name != "nt":
        return None
    try:
        import win32api
        import win32con
        device = _pick_device(output_idx)
        if device is None:
            return None
        cur = win32api.EnumDisplaySettings(device, win32con.ENUM_CURRENT_SETTINGS)
        return cur.PelsWidth, cur.PelsHeight
    except Exception:
        return None


DM_DISPLAYORIENTATION = 0x00000080
DMDO_DEFAULT, DMDO_90 = 0, 1


def _remember(device, cur):
    with _lock:
        if not _state["changed"]:
            _state.update(device=device, orig=cur, changed=True)
    _install_restore_hooks()


def adapt(output_idx, dev_w, dev_h, portrait=False):
    if not ENABLED or os.name != "nt":
        return None
    try:
        import win32api
        import win32con
        device = _pick_device(output_idx)
        if device is None:
            return None
        cur = win32api.EnumDisplaySettings(device, win32con.ENUM_CURRENT_SETTINGS)
        debug.log(f"[display] {device}: currently {cur.PelsWidth}x{cur.PelsHeight} @ {cur.DisplayFrequency} Hz, "
                  f"rotation {int(getattr(cur, 'DisplayOrientation', 0)) * 90} degrees")
        modes = _modes(device)
        size = _pick_size(modes, dev_w, dev_h)
        cur_land = (max(cur.PelsWidth, cur.PelsHeight), min(cur.PelsWidth, cur.PelsHeight))
        if size is None:
            print(f"[display] No mode with the same aspect ratio as device {dev_w}x{dev_h}; keeping resolution {cur_land[0]}x{cur_land[1]}.")
            size = cur_land
            if _state["changed"] and _state["orig"] is not None:
                size = (max(_state["orig"].PelsWidth, _state["orig"].PelsHeight),
                        min(_state["orig"].PelsWidth, _state["orig"].PelsHeight))
        tw, th = (size[1], size[0]) if portrait else (size[0], size[1])
        ori = DMDO_90 if portrait else DMDO_DEFAULT
        if (cur.PelsWidth, cur.PelsHeight) == (tw, th) and int(getattr(cur, "DisplayOrientation", 0)) == ori:
            print(f"[display] Already at {tw}x{th} ({'portrait' if portrait else 'landscape'}), leaving as is.")
            return tw, th
        chosen = _choose_mode(modes, size[0], size[1], cur.BitsPerPel, cur.DisplayFrequency) \
            or _choose_mode(modes, size[1], size[0], cur.BitsPerPel, cur.DisplayFrequency)
        if chosen is None:
            return cur.PelsWidth, cur.PelsHeight
        chosen.PelsWidth, chosen.PelsHeight = tw, th
        chosen.DisplayOrientation = ori
        chosen.Fields |= win32con.DM_PELSWIDTH | win32con.DM_PELSHEIGHT | DM_DISPLAYORIENTATION
        try:
            chosen.Position_x, chosen.Position_y = cur.Position_x, cur.Position_y
            chosen.Fields |= win32con.DM_POSITION
        except Exception:
            pass
        test = win32api.ChangeDisplaySettingsEx(device, chosen, win32con.CDS_TEST)
        if test != win32con.DISP_CHANGE_SUCCESSFUL:
            print(f"[display] Windows rejected {tw}x{th} rotated {ori * 90} degrees (code {test}), leaving as is.")
            return cur.PelsWidth, cur.PelsHeight
        _remember(device, cur)
        res = win32api.ChangeDisplaySettingsEx(device, chosen, 0)
        if res != win32con.DISP_CHANGE_SUCCESSFUL:
            print(f"[display] Resolution change failed (code {res}).")
            return cur.PelsWidth, cur.PelsHeight
        print(f"[display] Changed {device} to {tw}x{th} ({'portrait 90 deg' if portrait else 'landscape 0 deg'}) @ {chosen.DisplayFrequency} Hz "
              "(will be restored when the app disconnects / the server stops).")
        time.sleep(1.0)
        now = win32api.EnumDisplaySettings(device, win32con.ENUM_CURRENT_SETTINGS)
        return now.PelsWidth, now.PelsHeight
    except Exception as e:
        print(f"[display] Could not change the resolution: {e}")
        return None


def restore():
    with _lock:
        if not _state["changed"]:
            return
        device, orig = _state["device"], _state["orig"]
        _state["changed"] = False
    try:
        import win32api
        res = win32api.ChangeDisplaySettingsEx(device, orig, 0)
        if res == 0:
            print(f"[display] Restored {device} to {orig.PelsWidth}x{orig.PelsHeight} @ {orig.DisplayFrequency} Hz")
        else:
            print(f"[display] Restoring the resolution failed (code {res}); reset it manually in Windows Settings.")
    except Exception as e:
        print(f"[display] Restoring the resolution failed: {e}")


def _install_restore_hooks():
    global _ctrl_handler, _hooks_installed
    if _hooks_installed:
        return
    _hooks_installed = True
    atexit.register(restore)
    try:
        import ctypes
        from ctypes import wintypes
        HANDLER = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.DWORD)

        def handler(ctrl_type):
            if ctrl_type in (2, 5, 6):
                restore()
            return False

        _ctrl_handler = HANDLER(handler)
        ctypes.windll.kernel32.SetConsoleCtrlHandler(_ctrl_handler, True)
    except Exception as e:
        print(f"[display] Could not install the window-close handler (still restored on Ctrl+C): {e}")
