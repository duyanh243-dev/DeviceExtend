import cfg
import security
import socket
import threading

import display_mode
import streamcfg

CTRL_PORT = cfg.get_int("session_ctl", "ctrl_port", 1218)
MAX_STREAM_LONG = cfg.get_int("session_ctl", "max_stream_long", 1920)

_lock = threading.Lock()
_owner = [None]
_output_idx = [0]


def compute_stream_size(pc_w, pc_h, dev_w, dev_h):
    if abs(pc_w / pc_h - dev_w / dev_h) / (dev_w / dev_h) <= 0.02 and max(dev_w, dev_h) <= MAX_STREAM_LONG:
        return dev_w // 2 * 2, dev_h // 2 * 2
    scale = min(1.0, dev_w / pc_w, dev_h / pc_h, MAX_STREAM_LONG / max(pc_w, pc_h))
    return max(2, int(pc_w * scale) // 2 * 2), max(2, int(pc_h * scale) // 2 * 2)


def _pc_size():
    size = display_mode.current_size(_output_idx[0])
    if size:
        return size
    try:
        import monitor_server as ms
        r = ms.get_display_rect()
        if r:
            return r[2] - r[0], r[3] - r[1]
    except Exception:
        pass
    return None


def _apply(dev_w, dev_h):
    if dev_w <= 0 or dev_h <= 0:
        _reset()
        return streamcfg.get_size()
    portrait = dev_h > dev_w
    land_w, land_h = max(dev_w, dev_h), min(dev_w, dev_h)
    pc = display_mode.adapt(_output_idx[0], land_w, land_h, portrait) or _pc_size()
    if not pc:
        size = streamcfg.set_size(min(dev_w, MAX_STREAM_LONG), min(dev_h, MAX_STREAM_LONG))
    else:
        size = streamcfg.set_size(*compute_stream_size(pc[0], pc[1], dev_w, dev_h))
    print(f"[ctl] Device {dev_w}x{dev_h} ({'portrait' if portrait else 'landscape'}), "
          f"PC {pc[0] if pc else '?'}x{pc[1] if pc else '?'} -> frame sent {size[0]}x{size[1]}")
    return size


def _reset():
    display_mode.restore()
    streamcfg.reset()


def _lines(conn):
    buf = b""
    while True:
        try:
            data = conn.recv(64)
        except socket.timeout:
            yield None
            continue
        if not data:
            return
        buf += data
        while b"\n" in buf:
            line, buf = buf.split(b"\n", 1)
            yield line.decode("utf-8", "replace").strip()
        if len(buf) > 256:
            return


def _send(conn, line):
    conn.sendall((line + "\n").encode("utf-8"))


def _peer_closed(conn):
    """Thiết bị đã đóng kết nối chưa? (dùng khi đang chờ người dùng bấm đồng ý)"""
    try:
        conn.setblocking(False)
        return conn.recv(1, socket.MSG_PEEK) == b""
    except BlockingIOError:
        return False
    except OSError:
        return True
    finally:
        conn.settimeout(10.0)


def _handle(conn, addr):
    conn.settimeout(10.0)
    ip = addr[0] if addr else None
    state = "hello" if security.needs_auth(ip) else "done"
    challenge = None          # (nonce, device_id, name)
    authorized = False
    try:
        for line in _lines(conn):
            if line is None:
                continue
            if state == "hello":
                hello = security.parse_hello(line)
                if hello is None:
                    print(f"[ctl] Rejected {ip}: this PC requires a PIN/approval handshake (HELLO). Update the app.")
                    _send(conn, "DENY,AUTH_REQUIRED")
                    return
                if security.locked(ip):
                    _send(conn, "DENY,LOCKED")
                    return
                nonce = security.new_nonce()
                _send(conn, f"CHALLENGE,{nonce},{1 if security.pin() else 0}")
                challenge = (nonce, hello[0], hello[1])
                state = "auth"
                continue
            if state == "auth":
                nonce, did, name = challenge
                mac = security.parse_auth(line)
                if mac is None:
                    _send(conn, "DENY,AUTH_REQUIRED")
                    return
                if not security.verify(security.pin(), nonce, did, mac):
                    locked = security.fail(ip)
                    print(f"[ctl] {name} ({ip}): wrong PIN" + (", locked for 60 seconds" if locked else ""))
                    _send(conn, "DENY,LOCKED" if locked else "DENY,PIN")
                    return
                security.succeeded(ip)
                if security.is_rejected(did):
                    print(f"[ctl] {name} ({ip}) is on the rejected list")
                    _send(conn, "DENY,USER")
                    return
                if security.is_trusted(did):
                    decision = "allow"
                else:
                    _send(conn, "WAIT")
                    print(f"[ctl] {name} ({ip}) is asking to connect, waiting for you to allow it")
                    decision = security.ask_connect(name, ip, lambda: _peer_closed(conn), security.APPROVE_TIMEOUT)
                if decision in ("allow", "always"):
                    if decision == "always":
                        security.trust(did, name)
                    _send(conn, "ALLOW")
                    security.authorize(ip)
                    authorized = True
                    print(f"[ctl] {name} ({ip}) allowed")
                    state = "done"
                    continue
                if decision == "cancelled":
                    return
                why = {"timeout": "TIMEOUT", "no_ui": "NO_UI"}.get(decision, "USER")
                print(f"[ctl] {name} ({ip}) denied ({why})")
                _send(conn, f"DENY,{why}")
                return
            if line.startswith("BATTERY"):
                continue  # app báo pin (bản Rust hiện trong Dashboard); bản Python bỏ qua
            parts = line.split(",")
            if len(parts) != 3 or parts[0] != "RES":
                return
            dev_w, dev_h = int(parts[1]), int(parts[2])
            with _lock:
                _owner[0] = conn
                w, h = _apply(dev_w, dev_h)
            conn.sendall(f"OK,{w},{h}\n".encode("ascii"))
    except (OSError, ValueError) as e:
        print(f"[ctl] error: {e}")
    finally:
        if authorized:
            security.revoke(ip)
        with _lock:
            if _owner[0] is conn:
                _owner[0] = None
                print("[ctl] App disconnected -> restoring the PC resolution")
                _reset()
        try:
            conn.close()
        except Exception:
            pass


def _serve():
    srv = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    srv.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    srv.bind(("0.0.0.0", CTRL_PORT))
    srv.listen(2)
    print(f"[ctl] Listening on TCP {CTRL_PORT} (app reports device resolution)")
    while True:
        try:
            conn, addr = srv.accept()
            threading.Thread(target=_handle, args=(conn, addr), daemon=True).start()
        except Exception as e:
            print(f"[ctl] tcp error: {e}")


def start(output_idx):
    _output_idx[0] = output_idx
    streamcfg.reset()
    threading.Thread(target=_serve, daemon=True).start()
