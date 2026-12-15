import cfg
import security
import socket
import sys
import ctypes
import threading
import time
from ctypes import wintypes

KEYBOARD_PORT = cfg.get_int("keyboard_sv", "keyboard_port", 1214)       # TCP

# True = gửi phím theo scancode (tương thích game). False = gửi theo Virtual-Key (cách cũ).
USE_SCANCODES = cfg.get_bool("keyboard_sv", "use_scancodes", True)

# ================================================================================================
# Mỗi lệnh 1 dòng (kết thúc bằng \n), mã phím là Virtual-Key code của Windows (số thập phân):
#   D,65    nhấn xuống phím A (gửi lặp lại D khi giữ phím = phím tự lặp như bàn phím thật)
#   U,65    nhả phím A
# App chỉ cần gửi thêm mã mới là có phím mới, server không phải sửa.
# ================================================================================================

KEYEVENTF_EXTENDEDKEY = 0x0001
KEYEVENTF_KEYUP = 0x0002
KEYEVENTF_SCANCODE = 0x0008
INPUT_KEYBOARD = 1

# Các phím "extended" (phải gửi kèm cờ này để Windows phân biệt với phím cùng vị trí bên trái / bàn phím số)
EXTENDED_VKS = {
    0xA3,  # Ctrl phải
    0xA5,  # Alt phải
    0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x28,  # PgUp PgDn End Home và 4 mũi tên
    0x2D, 0x2E,  # Insert Delete
    0x6F, 0x90,  # Chia (numpad), NumLock
}


class MOUSEINPUT(ctypes.Structure):
    _fields_ = (("dx", wintypes.LONG), ("dy", wintypes.LONG), ("mouseData", wintypes.DWORD),
                ("dwFlags", wintypes.DWORD), ("time", wintypes.DWORD), ("dwExtraInfo", ctypes.c_size_t))

class KEYBDINPUT(ctypes.Structure):
    _fields_ = (("wVk", wintypes.WORD), ("wScan", wintypes.WORD), ("dwFlags", wintypes.DWORD),
                ("time", wintypes.DWORD), ("dwExtraInfo", ctypes.c_size_t))

class HARDWAREINPUT(ctypes.Structure):
    _fields_ = (("uMsg", wintypes.DWORD), ("wParamL", wintypes.WORD), ("wParamH", wintypes.WORD))

class _INPUT_UNION(ctypes.Union):
    _fields_ = (("mi", MOUSEINPUT), ("ki", KEYBDINPUT), ("hi", HARDWAREINPUT))

class INPUT(ctypes.Structure):
    _fields_ = (("type", wintypes.DWORD), ("u", _INPUT_UNION))


user32 = ctypes.windll.user32
user32.SendInput.argtypes = [wintypes.UINT, ctypes.POINTER(INPUT), ctypes.c_int]
user32.SendInput.restype = wintypes.UINT
user32.MapVirtualKeyW.argtypes = [wintypes.UINT, wintypes.UINT]
user32.MapVirtualKeyW.restype = wintypes.UINT


def build_key_input(vk, down):
    flags = 0 if down else KEYEVENTF_KEYUP
    if vk in EXTENDED_VKS:
        flags |= KEYEVENTF_EXTENDEDKEY
    scan = user32.MapVirtualKeyW(vk, 0)  # MAPVK_VK_TO_VSC
    wvk = vk
    if USE_SCANCODES and scan:
        # Gửi theo scancode (giống phím cứng) - game đọc Raw Input/DirectInput chỉ thấy kiểu này
        flags |= KEYEVENTF_SCANCODE
        wvk = 0
    inp = INPUT()
    inp.type = INPUT_KEYBOARD
    inp.u.ki = KEYBDINPUT(wvk, scan, flags, 0, 0)
    return inp


_last_fail = 0.0


def send_key(vk, down):
    global _last_fail
    inp = build_key_input(vk, down)
    if user32.SendInput(1, ctypes.byref(inp), ctypes.sizeof(INPUT)) == 0:
        now = time.time()
        if now - _last_fail > 5:  # tránh spam log
            _last_fail = now
            print(f"[keyboard] SendInput bị chặn (lỗi {ctypes.GetLastError()}). "
                  "Thử chạy server bằng 'Run as administrator'.")


def handle_command(line, held):
    parts = line.strip().split(',')
    cmd = parts[0]
    if cmd not in ('D', 'U'):
        return
    vk = int(parts[1])
    if not 1 <= vk <= 254:
        raise ValueError(f"vk ngoài phạm vi: {vk}")
    if cmd == 'D':
        send_key(vk, True)   # gửi cả khi đang giữ: đây chính là phím tự lặp
        held.add(vk)
    else:
        send_key(vk, False)
        held.discard(vk)


def handle_client(conn):
    held = set()
    buf = b''
    try:
        while True:
            data = conn.recv(4096)
            if not data:
                break
            buf += data
            lines = buf.split(b'\n')
            buf = lines.pop()  # phần chưa đủ 1 dòng, chờ lần recv sau
            for line in lines:
                try:
                    handle_command(line.decode('ascii', 'ignore'), held)
                except (ValueError, IndexError) as e:
                    print(f"[keyboard] bad command {line!r}: {e}")
    except OSError:
        pass
    finally:
        # Mất kết nối khi đang giữ phím -> nhả hết để Windows không bị kẹt Shift/Ctrl...
        for vk in list(held):
            send_key(vk, False)
        try:
            conn.close()
        except Exception:
            pass


def run_keyboard_server():
    srv = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    srv.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    srv.bind(("0.0.0.0", KEYBOARD_PORT))
    srv.listen(2)
    print(f"[keyboard] Listening on TCP {KEYBOARD_PORT}")
    while True:
        try:
            conn, addr = srv.accept()
            if not security.allow(conn, "[keyboard]"):
                continue
            conn.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
            conn.setsockopt(socket.SOL_SOCKET, socket.SO_KEEPALIVE, 1)
            print(f"[keyboard] client connected: {addr}")
            threading.Thread(target=handle_client, args=(conn,), daemon=True).start()
        except Exception as e:
            print(f"[keyboard] tcp error: {e}")


if __name__ == "__main__":
    run_keyboard_server()