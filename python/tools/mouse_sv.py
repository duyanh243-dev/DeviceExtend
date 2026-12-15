import cfg
import security
import os
import socket
import sys
import time
import ctypes
import threading
from ctypes import wintypes

try:
    import win32api
except ImportError:
    sys.exit()

MOUSE_PORT = cfg.get_int("mouse_sv", "mouse_port", 1213)          # TCP

# --- Cấu hình toạ độ -------------------------------------------------------------------------
OUTPUT_IDX = cfg.get_int("mouse_sv", "output_idx", 1)             # màn hình ảo/extended đang được stream (cùng số với monitor_server.py)
REMOTE_W, REMOTE_H = cfg.get_int("mouse_sv", "remote_w", 1920), cfg.get_int("mouse_sv", "remote_h", 1080)   # hệ toạ độ app gửi lên, phải khớp res/values/display_data.xml
DISPLAY_RECT_OVERRIDE = cfg.get_rect("mouse_sv", "display_rect_override")      # nếu tự dò sai màn hình: đặt (left, top, right, bottom) của màn hình đó

user32 = ctypes.windll.user32
user32.mouse_event.argtypes = [wintypes.DWORD, wintypes.DWORD, wintypes.DWORD,
                               wintypes.DWORD, ctypes.c_size_t]
user32.SetCursorPos.argtypes = [ctypes.c_int, ctypes.c_int]

# Di chuyển chuột: True = vừa gửi sự kiện chuột tuyệt đối qua luồng input của Windows (game đọc Raw Input /
# DirectInput mới thấy được), vừa chốt SetCursorPos cho đúng từng điểm ảnh. False = chỉ SetCursorPos (cách cũ).
MOVE_VIA_INPUT = cfg.get_bool("mouse_sv", "move_via_input", True)

MOUSEEVENTF_MOVE = 0x0001
MOUSEEVENTF_ABSOLUTE = 0x8000
MOUSEEVENTF_VIRTUALDESK = 0x4000
MOUSEEVENTF_WHEEL = 0x0800
MOUSEEVENTF_HWHEEL = 0x1000
BUTTON_FLAGS = {          # (nhấn xuống, nhả ra)
    'L': (0x0002, 0x0004),
    'R': (0x0008, 0x0010),
    'M': (0x0020, 0x0040),
}


# ================================================================================================
# Mỗi lệnh 1 dòng (kết thúc bằng \n):
#   M,x,y   đặt con trỏ tại toạ độ (x, y) trong hệ REMOTE_W x REMOTE_H
#   D,L|R|M nhấn giữ nút trái/phải/giữa      U,L|R|M  nhả nút
#   W,d     cuộn dọc (d theo đơn vị Windows, 120 = 1 nấc, dương = cuộn lên)
#   H,d     cuộn ngang
# TCP đảm bảo thứ tự và không mất gói nên nút chuột không bị kẹt; app tự gộp các lệnh M liên tiếp.
# ================================================================================================

def enable_dpi_awareness():
    # Để toạ độ SetCursorPos và EnumDisplayMonitors đều là điểm ảnh thật (không bị Windows scale)
    try:
        ctypes.windll.shcore.SetProcessDpiAwareness(2)
    except Exception:
        try:
            user32.SetProcessDPIAware()
        except Exception:
            pass


def list_monitors():
    result = []
    for hmon, _, _ in win32api.EnumDisplayMonitors(None, None):
        info = win32api.GetMonitorInfo(hmon)  # {'Monitor': rect, 'Flags': 1 nếu là màn hình chính, 'Device': tên}
        result.append({
            'rect': tuple(info['Monitor']),
            'primary': bool(info['Flags'] & 1),
            'device': info.get('Device', '?'),
        })
    return result


def get_display_rect():
    """
    Chọn màn hình đang được stream. Không dựa vào thứ tự của Windows (có thể khác thứ tự của dxcam):
    OUTPUT_IDX = 0 -> màn hình chính; OUTPUT_IDX = n > 0 -> màn hình PHỤ thứ n (xếp từ trái sang phải).
    Không có màn hình phụ thì dùng màn hình chính (giống fallback của monitor_server.py).
    """
    if DISPLAY_RECT_OVERRIDE:
        return DISPLAY_RECT_OVERRIDE
    monitors = list_monitors()
    for i, m in enumerate(monitors):
        print(f"[mouse] monitor {i}: {m['rect']} {m['device']}{' PRIMARY' if m['primary'] else ''}")
    primary = next((m for m in monitors if m['primary']), monitors[0])
    chosen = primary
    if OUTPUT_IDX > 0:
        extras = sorted((m for m in monitors if not m['primary']), key=lambda m: m['rect'][:2])
        if OUTPUT_IDX - 1 < len(extras):
            chosen = extras[OUTPUT_IDX - 1]
        else:
            print(f"[mouse] CẢNH BÁO: không có màn hình phụ số {OUTPUT_IDX}, đang dùng màn hình chính. "
                  "Bật màn hình mở rộng/ảo hoặc đặt DISPLAY_RECT_OVERRIDE.")
    print(f"[mouse] using display rect: {chosen['rect']}")
    return chosen['rect']


def mouse_event(flags, data=0, dx=0, dy=0):
    user32.mouse_event(flags, dx & 0xFFFFFFFF, dy & 0xFFFFFFFF, data & 0xFFFFFFFF, 0)


# Vùng "màn hình ảo" của Windows (gồm mọi màn hình), dùng để đổi điểm ảnh sang toạ độ tuyệt đối 0..65535
_VIRTUAL = (0, 0, REMOTE_W, REMOTE_H)


def refresh_virtual_screen():
    global _VIRTUAL
    try:
        vx, vy = user32.GetSystemMetrics(76), user32.GetSystemMetrics(77)   # SM_X/YVIRTUALSCREEN
        vw, vh = user32.GetSystemMetrics(78), user32.GetSystemMetrics(79)   # SM_CX/CYVIRTUALSCREEN
        if vw > 0 and vh > 0:
            _VIRTUAL = (vx, vy, vw, vh)
    except Exception as e:
        print(f"[mouse] không đọc được kích thước màn hình ảo: {e}")


def move_cursor(px, py):
    if MOVE_VIA_INPUT:
        vx, vy, vw, vh = _VIRTUAL
        nx = (px - vx) * 65535 // max(1, vw - 1)
        ny = (py - vy) * 65535 // max(1, vh - 1)
        mouse_event(MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK, 0, nx, ny)
    user32.SetCursorPos(px, py)  # chốt đúng từng điểm ảnh (sự kiện tuyệt đối có thể lệch 1px do làm tròn)


# ---- Quyền Admin -------------------------------------------------------------------------------
# Windows (UIPI) lặng lẽ BỎ input giả lập gửi vào cửa sổ chạy quyền cao hơn. Nhiều game chạy bằng Admin,
# nên server cũng phải chạy Admin thì game mới nhận chuột/phím.

def is_admin():
    try:
        return bool(ctypes.windll.shell32.IsUserAnAdmin())
    except Exception:
        return False


def foreground_info():
    """(pid, tên file exe, elevated) của cửa sổ đang ở phía trước. elevated: True / False / None (không đọc được)."""
    kernel32, advapi32 = ctypes.windll.kernel32, ctypes.windll.advapi32
    kernel32.OpenProcess.restype = wintypes.HANDLE
    kernel32.OpenProcess.argtypes = [wintypes.DWORD, wintypes.BOOL, wintypes.DWORD]
    kernel32.CloseHandle.argtypes = [wintypes.HANDLE]
    advapi32.OpenProcessToken.argtypes = [wintypes.HANDLE, wintypes.DWORD, ctypes.POINTER(wintypes.HANDLE)]
    advapi32.GetTokenInformation.argtypes = [wintypes.HANDLE, ctypes.c_int, ctypes.c_void_p,
                                             wintypes.DWORD, ctypes.POINTER(wintypes.DWORD)]
    kernel32.QueryFullProcessImageNameW.argtypes = [wintypes.HANDLE, wintypes.DWORD,
                                                    wintypes.LPWSTR, ctypes.POINTER(wintypes.DWORD)]

    hwnd = user32.GetForegroundWindow()
    if not hwnd:
        return 0, '', None
    pid = wintypes.DWORD()
    user32.GetWindowThreadProcessId(hwnd, ctypes.byref(pid))
    h = kernel32.OpenProcess(0x1000, False, pid.value)  # PROCESS_QUERY_LIMITED_INFORMATION
    if not h:
        return pid.value, '', None
    try:
        buf = ctypes.create_unicode_buffer(520)
        size = wintypes.DWORD(len(buf))
        name = os.path.basename(buf.value) if kernel32.QueryFullProcessImageNameW(h, 0, buf, ctypes.byref(size)) else ''
        token = wintypes.HANDLE()
        if not advapi32.OpenProcessToken(h, 0x0008, ctypes.byref(token)):  # TOKEN_QUERY
            return pid.value, name, None  # thường là do tiến trình đó chạy quyền cao hơn mình
        try:
            elevated, ret = wintypes.DWORD(), wintypes.DWORD()
            if not advapi32.GetTokenInformation(token, 20, ctypes.byref(elevated),  # TokenElevation
                                                ctypes.sizeof(elevated), ctypes.byref(ret)):
                return pid.value, name, None
            return pid.value, name, bool(elevated.value)
        finally:
            kernel32.CloseHandle(token)
    finally:
        kernel32.CloseHandle(h)


def watch_foreground():
    """Chỉ chạy khi server KHÔNG có quyền Admin: báo ngay khi cửa sổ phía trước có vẻ chạy Admin."""
    last = None
    while True:
        try:
            pid, name, elevated = foreground_info()
            if pid and pid != last and pid != os.getpid():
                last = pid
                if elevated is not False:
                    print(f"[mouse] CẢNH BÁO: cửa sổ đang mở ({name or 'pid ' + str(pid)}) có vẻ chạy bằng quyền Admin "
                          "còn server thì không -> Windows sẽ bỏ qua chuột/phím từ app. "
                          "Hãy đóng server rồi chạy lại bằng 'Run as administrator'.")
        except Exception:
            pass
        time.sleep(3)


def handle_command(line, rect, held):
    parts = line.strip().split(',')
    cmd = parts[0]
    left, top, right, bottom = rect

    if cmd == 'M':
        x = max(0, min(REMOTE_W - 1, int(parts[1])))
        y = max(0, min(REMOTE_H - 1, int(parts[2])))
        px = left + x * (right - left - 1) // (REMOTE_W - 1)
        py = top + y * (bottom - top - 1) // (REMOTE_H - 1)
        move_cursor(px, py)

    elif cmd == 'D':
        down, _ = BUTTON_FLAGS[parts[1]]
        mouse_event(down)
        held.add(parts[1])

    elif cmd == 'U':
        _, up = BUTTON_FLAGS[parts[1]]
        mouse_event(up)
        held.discard(parts[1])

    elif cmd == 'W':
        mouse_event(MOUSEEVENTF_WHEEL, int(parts[1]))

    elif cmd == 'H':
        mouse_event(MOUSEEVENTF_HWHEEL, int(parts[1]))


def handle_client(conn, rect):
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
            for i, line in enumerate(lines):
                # Nhiều lệnh M dồn lại thì chỉ cần vị trí cuối: bỏ M thừa để không bị trễ
                if line.startswith(b'M,') and i + 1 < len(lines) and lines[i + 1].startswith(b'M,'):
                    continue
                try:
                    handle_command(line.decode('ascii', 'ignore'), rect, held)
                except (ValueError, IndexError, KeyError) as e:
                    print(f"[mouse] bad command {line!r}: {e}")
    except OSError:
        pass
    finally:
        # Mất kết nối khi đang giữ nút -> nhả hết để chuột Windows không bị kẹt
        for b in list(held):
            mouse_event(BUTTON_FLAGS[b][1])
        try:
            conn.close()
        except Exception:
            pass


def run_mouse_server():
    enable_dpi_awareness()
    rect = (0, 0, REMOTE_W, REMOTE_H)
    srv = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    srv.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    srv.bind(("0.0.0.0", MOUSE_PORT))
    srv.listen(2)
    print(f"[mouse] Listening on TCP {MOUSE_PORT}")
    if is_admin():
        print("[mouse] Đang chạy với quyền Admin.")
    else:
        print("[mouse] CHƯA có quyền Admin: game chạy bằng Admin sẽ bỏ qua chuột/phím. "
              "Nếu trong game không nhận input, hãy chạy server bằng 'Run as administrator'.")
        threading.Thread(target=watch_foreground, daemon=True).start()
    refresh_virtual_screen()
    while True:
        try:
            conn, addr = srv.accept()
            if not security.allow(conn, "[mouse]"):
                continue
            conn.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
            conn.setsockopt(socket.SOL_SOCKET, socket.SO_KEEPALIVE, 1)
            print(f"[mouse] client connected: {addr}")
            refresh_virtual_screen()  # màn hình ảo có thể vừa được bật/đổi
            # Dò lại màn hình mỗi lần có client: màn hình ảo có thể xuất hiện/đổi sau khi server đã khởi động
            try:
                rect = get_display_rect()
            except Exception as e:
                print(f"[mouse] không dò được màn hình, dùng lại vị trí cũ: {e}")
            threading.Thread(target=handle_client, args=(conn, rect), daemon=True).start()
        except Exception as e:
            print(f"[mouse] tcp error: {e}")


if __name__ == "__main__":
    run_mouse_server()