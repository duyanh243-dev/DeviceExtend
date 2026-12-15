import cfg
import getpass
import os
import socket
import threading

DISCOVERY_PORT = cfg.get_int("discovery", "discovery_port", 1219)


def display_name():
    host = socket.gethostname()
    try:
        user = getpass.getuser()
    except Exception:
        user = os.environ.get("USERNAME") or os.environ.get("USER") or ""
    if os.name == "nt":
        osname = "Windows"
    else:
        osname = "Linux"
        try:
            with open("/etc/os-release") as f:
                for line in f:
                    if line.startswith("NAME="):
                        osname = line.split("=", 1)[1].strip().strip('"') or osname
                        break
        except OSError:
            pass
    return f"{osname} for {user}" if user else host


def _serve(name):
    srv = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    srv.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    srv.bind(("0.0.0.0", DISCOVERY_PORT))
    reply = f"DEVICEEXTEND,1,{name}".encode("utf-8")
    print(f"[discovery] Listening on UDP {DISCOVERY_PORT} (display name: {name})")
    while True:
        try:
            data, addr = srv.recvfrom(256)
            if data.startswith(b"DEVICEEXTEND?"):
                srv.sendto(reply, addr)
        except OSError as e:
            print(f"[discovery] error: {e}")


def start():
    def run():
        try:
            _serve(display_name())
        except Exception as e:
            print(f"[discovery] Could not open UDP {DISCOVERY_PORT}: {e} (the app can still connect by manual IP)")
    threading.Thread(target=run, daemon=True).start()
