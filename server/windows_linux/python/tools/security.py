"""Connection security: PIN (HMAC-SHA256 challenge) and approval on the computer. Same protocol and same [security]
section of config.cfg as the Rust build.

The handshake runs on the control channel (session_ctl.py). Once a device is accepted, its IP is recorded and the other
ports (video, audio, mouse, keyboard, touch) only accept connections from that IP (allow()). The Python build has no
window: approval is asked on the console."""
import hashlib
import hmac
import os
import re
import sys
import threading
import time

import cfg

_lock = threading.Lock()
ENABLED = cfg.get_bool("security", "enabled", True)
PIN = cfg.get_str("security", "pin", "")
APPROVE_TIMEOUT = max(5, min(300, cfg.get_int("security", "approve_timeout", 30)))
_trusted = {t.strip() for t in cfg.get_str("security", "trusted_devices", "").split(",") if t.strip()}
_rejected = {t.strip() for t in cfg.get_str("security", "rejected_devices", "").split(",") if t.strip()}
_names = {}
for _p in cfg.get_str("security", "device_names", "").split("|"):
    _i, _, _n = _p.partition("=")
    if _i.strip():
        _names[_i.strip()] = _n.strip()
_authorized = {}
_fails = {}
STRICT_LOOPBACK = False

MAX_FAILS = 5
LOCK_SECS = 60


def clean(s, limit):
    return "".join(c for c in s if c.isprintable() and c != ",")[:limit].strip()


def _valid_id(i):
    return 8 <= len(i) <= 64 and re.fullmatch(r"[A-Za-z0-9_-]+", i) is not None


def parse_hello(line):
    """'HELLO,<device_id>,<device_name>' -> (id, name) or None"""
    parts = line.strip().split(",", 2)
    if len(parts) < 2 or parts[0] != "HELLO":
        return None
    did = parts[1].strip()
    if not _valid_id(did):
        return None
    name = clean(parts[2] if len(parts) > 2 else "", 40)
    return did, (name or "Unknown device")


def parse_auth(line):
    """'AUTH,<mac>' -> mac (lowercase; empty when there is no PIN) or None"""
    parts = line.strip().split(",", 1)
    if parts[0] != "AUTH":
        return None
    return (parts[1] if len(parts) > 1 else "").strip().lower()


def new_nonce():
    return os.urandom(16).hex()


def expected_mac(pin, nonce, device_id):
    return hmac.new(pin.encode("utf-8"), f"{nonce}:{device_id}".encode("utf-8"), hashlib.sha256).hexdigest()


def verify(pin, nonce, device_id, mac):
    if not pin:
        return True
    return hmac.compare_digest(expected_mac(pin, nonce, device_id), mac)


def pin():
    return PIN


def needs_auth(ip):
    if not ENABLED:
        return False
    if ip is not None and (ip.startswith("127.") or ip == "::1"):
        return STRICT_LOOPBACK
    return True


def is_trusted(device_id):
    with _lock:
        return device_id in _trusted


def is_rejected(device_id):
    with _lock:
        return device_id in _rejected


def _clean_name(n):
    return "".join(" " if (c in "|=,#;" or not c.isprintable()) else c for c in n).strip()


def trust(device_id, name=""):
    with _lock:
        _rejected.discard(device_id)
        _trusted.add(device_id)
        if _clean_name(name):
            _names[device_id] = _clean_name(name)
        values = {
            "trusted_devices": ",".join(sorted(_trusted)),
            "rejected_devices": ",".join(sorted(_rejected)),
            "device_names": "|".join(f"{i}={n}" for i, n in _names.items()),
        }
    for k, v in values.items():
        try:
            cfg.set_value("security", k, v)
        except OSError as e:
            print(f"[security] could not save {k} to config.cfg: {e}")


def authorize(ip):
    with _lock:
        _authorized[ip] = _authorized.get(ip, 0) + 1


def revoke(ip):
    with _lock:
        n = _authorized.get(ip, 0)
        if n <= 1:
            _authorized.pop(ip, None)
        else:
            _authorized[ip] = n - 1


def is_authorized(ip):
    if ip.startswith("127.") or ip == "::1":
        return True
    with _lock:
        return ip in _authorized


def allow(conn, tag):
    """Use right after accept() on the data ports: True = let in; False = connection closed."""
    if not ENABLED:
        return True
    try:
        ip = conn.getpeername()[0]
    except OSError:
        return False
    if is_authorized(ip):
        return True
    print(f"{tag} Rejected {ip}: this device has not been approved (connect through the control port first)")
    try:
        conn.close()
    except OSError:
        pass
    return False


def locked(ip):
    with _lock:
        e = _fails.get(ip)
        return bool(e and e[1] > time.time())


def fail(ip):
    """Record a wrong PIN attempt. True if the IP was just locked out."""
    with _lock:
        e = _fails.setdefault(ip, [0, 0.0])
        e[0] += 1
        if e[0] >= MAX_FAILS:
            _fails[ip] = [0, time.time() + LOCK_SECS]
            return True
        return False


def succeeded(ip):
    with _lock:
        _fails.pop(ip, None)


_ask_lock = threading.Lock()
_answers = []
_waiting = [False]
_reader_started = [False]


def _reader():
    while True:
        try:
            line = sys.stdin.readline()
        except Exception:
            return
        if line == "":
            return
        with _lock:
            if _waiting[0]:
                _answers.append(line.strip().lower())


def ask_connect(name, ip, closed, timeout):
    """Returns 'allow' | 'always' | 'deny' | 'timeout' | 'cancelled' | 'no_ui'."""
    if not sys.stdin or not sys.stdin.isatty():
        return "no_ui"
    with _ask_lock:
        if not _reader_started[0]:
            _reader_started[0] = True
            threading.Thread(target=_reader, daemon=True).start()
        with _lock:
            _answers.clear()
            _waiting[0] = True
        print(f"\n[security] {name} wants to connect from {ip}.")
        print("[security]   a = Allow   l = Always allow   d (or Enter) = Deny")
        deadline = time.time() + timeout
        try:
            while True:
                with _lock:
                    ans = _answers.pop(0) if _answers else None
                if ans is not None:
                    return {"a": "allow", "allow": "allow", "l": "always", "always": "always"}.get(ans, "deny")
                if closed():
                    print("[security] The device disconnected before you answered.")
                    return "cancelled"
                if time.time() >= deadline:
                    print("[security] No answer in time, denied.")
                    return "timeout"
                time.sleep(0.25)
        finally:
            with _lock:
                _waiting[0] = False
