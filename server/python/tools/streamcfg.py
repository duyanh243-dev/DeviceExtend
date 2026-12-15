import cfg
import json
import os
import tempfile

DEFAULT_SIZE = (cfg.get_int("streamcfg", "default_width", 1024), cfg.get_int("streamcfg", "default_height", 768))
_PATH = os.path.join(tempfile.gettempdir(), "iosextend_stream.json")


def _read():
    try:
        with open(_PATH, "r") as f:
            d = json.load(f)
        return int(d["w"]), int(d["h"]), int(d["ver"])
    except Exception:
        return DEFAULT_SIZE[0], DEFAULT_SIZE[1], 0


def get_size():
    w, h, _ = _read()
    return w, h


def version():
    return _read()[2]


def set_size(w, h):
    w, h = max(2, int(w) // 2 * 2), max(2, int(h) // 2 * 2)
    ver = _read()[2] + 1
    tmp = _PATH + ".tmp"
    with open(tmp, "w") as f:
        json.dump({"w": w, "h": h, "ver": ver}, f)
    os.replace(tmp, _PATH)
    return w, h


def reset():
    return set_size(*DEFAULT_SIZE)
