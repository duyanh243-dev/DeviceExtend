import cfg
import security
import ctypes
import socket
import struct
import time
from ctypes import wintypes
import os
import cv2
import numpy as np

import streamcfg

IS_WIN = os.name == "nt"
if IS_WIN:
    import dxcam
    try:
        import win32api
    except ImportError:
        win32api = None
else:
    import linux_common as lc
    win32api = None

MONITOR_PORT = cfg.get_int("monitor_server", "monitor_port", 1212)
OUTPUT_IDX = cfg.get_int("monitor_server", "output_idx", 1)
if not IS_WIN:
    OUTPUT_IDX = lc.OUTPUT_IDX
FALLBACK_TO_PRIMARY = cfg.get_bool("monitor_server", "fallback_to_primary", True)
RETRY_SECONDS = cfg.get_num("monitor_server", "retry_seconds", 3)
WIDTH, HEIGHT = cfg.get_int("monitor_server", "width", 1024), cfg.get_int("monitor_server", "height", 768)
FPS = cfg.get_int("monitor_server", "fps", 60)
JPEG_QUALITY = cfg.get_int("monitor_server", "jpeg_quality", 60)
SEND_BUFFER = cfg.get_int("monitor_server", "send_buffer", 128 * 1024)
SHOW_CURSOR = cfg.get_bool("monitor_server", "show_cursor", True)
CURSOR_SCALE = cfg.get_float("monitor_server", "cursor_scale", 1.0)

user32 = ctypes.windll.user32 if IS_WIN else None


class CURSORINFO(ctypes.Structure):
    _fields_ = (("cbSize", wintypes.DWORD), ("flags", wintypes.DWORD),
                ("hCursor", wintypes.HANDLE), ("ptScreenPos", wintypes.POINT))


def enable_dpi_awareness():
    if not IS_WIN:
        return
    try:
        ctypes.windll.shcore.SetProcessDpiAwareness(2)
    except Exception:
        try:
            user32.SetProcessDPIAware()
        except Exception:
            pass


def get_display_rect():
    if not IS_WIN:
        try:
            return lc.get_display_rect(OUTPUT_IDX)
        except Exception as e:
            print(f"[monitor] cannot detect the screen rect, the mouse cursor will not be drawn: {e}")
            return None
    if win32api is None:
        return None
    try:
        monitors = []
        for hmon, _, _ in win32api.EnumDisplayMonitors(None, None):
            info = win32api.GetMonitorInfo(hmon)
            monitors.append((tuple(info['Monitor']), bool(info['Flags'] & 1)))
        primary = next((m for m in monitors if m[1]), monitors[0])
        chosen = primary
        if OUTPUT_IDX > 0:
            extras = sorted((m for m in monitors if not m[1]), key=lambda m: m[0][:2])
            if OUTPUT_IDX - 1 < len(extras):
                chosen = extras[OUTPUT_IDX - 1]
        return chosen[0]
    except Exception as e:
        print(f"[monitor] cannot detect the screen rect, the mouse cursor will not be drawn: {e}")
        return None


def get_cursor_pos():
    if not IS_WIN:
        return lc.get_cursor_pos()
    try:
        info = CURSORINFO()
        info.cbSize = ctypes.sizeof(CURSORINFO)
        if not user32.GetCursorInfo(ctypes.byref(info)):
            return None
        if not (info.flags & 1):
            return None
        return info.ptScreenPos.x, info.ptScreenPos.y
    except Exception:
        return None


_ARROW = [(0, 0), (0, 16), (4, 12), (7, 19), (10, 18), (7, 11), (12, 11)]


def draw_cursor(frame, rect, px, py):
    left, top, right, bottom = rect
    if not (left <= px < right and top <= py < bottom):
        return
    fh, fw = frame.shape[:2]
    x = (px - left) * fw / max(1, right - left)
    y = (py - top) * fh / max(1, bottom - top)
    pts = np.array([(int(round(x + dx * CURSOR_SCALE)), int(round(y + dy * CURSOR_SCALE)))
                    for dx, dy in _ARROW], dtype=np.int32)
    cv2.fillPoly(frame, [pts], (255, 255, 255))
    cv2.polylines(frame, [pts], True, (0, 0, 0), 1, cv2.LINE_AA)


def create_camera():
    if not IS_WIN:
        return lc.create_camera(OUTPUT_IDX)
    attempt = 0
    while True:
        attempt += 1
        try:
            return dxcam.create(output_idx=OUTPUT_IDX, output_color="BGR")
        except IndexError:
            if attempt == 1:
                print(f"[monitor] Screen number {OUTPUT_IDX} not found. Screens dxcam can see:")
                try:
                    print(dxcam.output_info())
                except Exception:
                    pass
                print("[monitor] Enable the extended/virtual screen (Win+P -> Extend) or change OUTPUT_IDX.")
            if FALLBACK_TO_PRIMARY and OUTPUT_IDX != 0:
                try:
                    camera = dxcam.create(output_idx=0, output_color="BGR")
                    print("[monitor] WARNING: capturing the PRIMARY SCREEN (output 0) instead of screen number "
                          f"{OUTPUT_IDX}.")
                    return camera
                except Exception as e:
                    print(f"[monitor] Could not create a camera for the primary screen: {e}")
        except Exception as e:
            print(f"[monitor] Error creating camera: {e}")
        print(f"[monitor] Retrying in {RETRY_SECONDS} seconds...")
        time.sleep(RETRY_SECONDS)


def open_camera():
    return create_camera()


def close_camera(camera):
    if camera is None:
        return
    try:
        camera.stop()
    except Exception:
        pass
    if IS_WIN:
        try:
            camera.release()
        except Exception:
            pass
        try:
            import dxcam
            factory = getattr(dxcam, "__factory", None)
            for val in list(vars(factory).values()) if factory is not None else []:
                if isinstance(val, dict):
                    for k, v in list(val.items()):
                        if v is camera:
                            del val[k]
                        elif isinstance(v, dict):
                            for k2, v2 in list(v.items()):
                                if v2 is camera:
                                    del v[k2]
        except Exception:
            pass


def run_monitor_server():
    import winpower
    winpower.init_process("[monitor]")
    enable_dpi_awareness()
    server_sock = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    server_sock.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    server_sock.bind(("0.0.0.0", MONITOR_PORT))
    server_sock.listen(1)

    camera = None
    encode_params = [int(cv2.IMWRITE_JPEG_QUALITY), JPEG_QUALITY]
    frame_interval = 1.0 / FPS

    while True:
        client_sock = None
        try:
            print(f"[monitor] Waiting for client on port {MONITOR_PORT}...")
            client_sock, addr = server_sock.accept()
            if not security.allow(client_sock, "[monitor]"):
                continue
            print(f"[monitor] Client connected: {addr}")
            client_sock.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
            client_sock.setsockopt(socket.SOL_SOCKET, socket.SO_SNDBUF, SEND_BUFFER)

            camera = open_camera()
            width, height = streamcfg.get_size()
            cursor_rect = get_display_rect() if SHOW_CURSOR else None

            camera.start(target_fps=FPS, video_mode=True)
            next_time = time.perf_counter()
            seen_ver, last_poll = streamcfg.version(), 0.0

            while True:
                if time.perf_counter() - last_poll > 0.2:
                    last_poll = time.perf_counter()
                    v = streamcfg.version()
                    if v != seen_ver:
                        seen_ver = v
                        close_camera(camera)
                        camera = open_camera()
                        camera.start(target_fps=FPS, video_mode=True)
                        width, height = streamcfg.get_size()
                        cursor_rect = get_display_rect() if SHOW_CURSOR else None
                        next_time = time.perf_counter()
                frame = camera.get_latest_frame()
                if frame is None:
                    time.sleep(0.005)
                    continue

                resized = cv2.resize(frame, (width, height), interpolation=cv2.INTER_NEAREST)
                if cursor_rect is not None:
                    pos = get_cursor_pos()
                    if pos is not None:
                        draw_cursor(resized, cursor_rect, pos[0], pos[1])
                ok, jpeg = cv2.imencode('.jpg', resized, encode_params)
                if not ok:
                    continue
                data = jpeg.tobytes()
                client_sock.sendall(struct.pack("<I", len(data)) + data)

                next_time += frame_interval
                delay = next_time - time.perf_counter()
                if delay > 0:
                    time.sleep(delay)
                else:
                    next_time = time.perf_counter()

        except OSError as e:
            print(f"[monitor] Client disconnected: {e}")
        except Exception as e:
            print(f"[monitor] error: {e}")
            time.sleep(1)
        finally:
            if client_sock:
                try:
                    client_sock.close()
                except Exception:
                    pass
            close_camera(camera)
            camera = None


if __name__ == "__main__":
    run_monitor_server()
