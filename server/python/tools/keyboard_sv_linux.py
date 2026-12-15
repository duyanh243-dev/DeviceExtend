import cfg
import security
import socket
import threading

import linux_common as lc

KEYBOARD_PORT = cfg.get_int("keyboard_sv_linux", "keyboard_port", 1214)

_NAMED = {
    0x08: "BackSpace", 0x09: "Tab", 0x0D: "Return", 0x13: "Pause", 0x14: "Caps_Lock", 0x1B: "Escape",
    0x20: "space", 0x21: "Prior", 0x22: "Next", 0x23: "End", 0x24: "Home",
    0x25: "Left", 0x26: "Up", 0x27: "Right", 0x28: "Down", 0x2C: "Print", 0x2D: "Insert", 0x2E: "Delete",
    0x5B: "Super_L", 0x5C: "Super_R", 0x5D: "Menu",
    0x10: "Shift_L", 0xA0: "Shift_L", 0xA1: "Shift_R",
    0x11: "Control_L", 0xA2: "Control_L", 0xA3: "Control_R",
    0x12: "Alt_L", 0xA4: "Alt_L", 0xA5: "Alt_R",
    0x6A: "KP_Multiply", 0x6B: "KP_Add", 0x6D: "KP_Subtract", 0x6E: "KP_Decimal", 0x6F: "KP_Divide",
    0x90: "Num_Lock", 0x91: "Scroll_Lock",
    0xBA: "semicolon", 0xBB: "equal", 0xBC: "comma", 0xBD: "minus", 0xBE: "period", 0xBF: "slash",
    0xC0: "grave", 0xDB: "bracketleft", 0xDC: "backslash", 0xDD: "bracketright", 0xDE: "apostrophe",
}


def vk_to_keysym_name(vk):
    if 0x30 <= vk <= 0x39 or 0x41 <= vk <= 0x5A:
        return chr(vk).lower()
    if 0x60 <= vk <= 0x69:
        return "KP_%d" % (vk - 0x60)
    if 0x70 <= vk <= 0x87:
        return "F%d" % (vk - 0x6F)
    return _NAMED.get(vk)


_keycodes = {}


def keycode_for(vk):
    if vk not in _keycodes:
        name = vk_to_keysym_name(vk)
        _keycodes[vk] = lc.keysym_to_keycode(name) if name else 0
        if not _keycodes[vk]:
            print(f"[keyboard] no key for VK {vk} ({name}) on the current X keyboard")
    return _keycodes[vk]


def send_key(vk, down):
    code = keycode_for(vk)
    if code:
        lc.fake_key(code, down)


def handle_command(line, held):
    parts = line.strip().split(',')
    if parts[0] not in ('D', 'U'):
        return
    vk = int(parts[1])
    if not 1 <= vk <= 254:
        raise ValueError(f"vk out of range: {vk}")
    if parts[0] == 'D':
        send_key(vk, True)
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
            buf = lines.pop()
            for line in lines:
                try:
                    handle_command(line.decode('ascii', 'ignore'), held)
                except (ValueError, IndexError) as e:
                    print(f"[keyboard] bad command {line!r}: {e}")
    except OSError:
        pass
    finally:
        for vk in list(held):
            try:
                send_key(vk, False)
            except Exception:
                pass
        try:
            conn.close()
        except Exception:
            pass


def run_keyboard_server():
    srv = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    srv.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    srv.bind(("0.0.0.0", KEYBOARD_PORT))
    srv.listen(2)
    print(f"[keyboard] Listening on TCP {KEYBOARD_PORT} (X11/XTest)")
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
