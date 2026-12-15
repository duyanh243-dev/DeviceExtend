import cfg
import os
import subprocess
import sys
import venv

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
PIPS = os.path.join(ROOT, "pips")
CONFIG = cfg.PATH

REQUIRED = {
    "nt": [
        ("numpy", "numpy"),
        ("opencv-python-headless", "cv2"),
        ("dxcam", "dxcam"),
        ("pywin32", "win32api"),
        ("PyAudioWPatch", "pyaudiowpatch"),
    ],
    "posix": [
        ("numpy", "numpy"),
        ("opencv-python-headless", "cv2"),
        ("mss", "mss"),
        ("python-xlib", "Xlib"),
    ],
}


def requirements():
    return REQUIRED["nt" if os.name == "nt" else "posix"]


def venv_python():
    if os.name == "nt":
        return os.path.join(PIPS, "Scripts", "python.exe")
    return os.path.join(PIPS, "bin", "python")


def missing_packages(python):
    reqs = requirements()
    if not os.path.exists(python):
        return [pip_name for pip_name, _ in reqs]
    code = ("import importlib.util, sys; "
            "print(' '.join(n for n in sys.argv[1:] if importlib.util.find_spec(n) is None))")
    try:
        out = subprocess.run([python, "-c", code] + [mod for _, mod in reqs],
                             capture_output=True, text=True, timeout=60)
    except Exception:
        return [pip_name for pip_name, _ in reqs]
    if out.returncode != 0:
        return [pip_name for pip_name, _ in reqs]
    absent = set(out.stdout.split())
    return [pip_name for pip_name, mod in reqs if mod in absent]


def read_debug():
    return cfg.get_bool("python", "debug", False)


def ensure_config():
    # chỉ thêm khóa còn thiếu, giữ nguyên chú thích trong config.cfg
    try:
        cfg.ensure_keys("python", {"use_venv": "", "debug": "false"})
    except OSError:
        pass


def read_use_venv():
    value = cfg.get_str("python", "use_venv", "").lower()
    if value in ("yes", "true", "1"):
        return True
    if value in ("no", "false", "0"):
        return False
    return None


def write_use_venv(use):
    cfg.set_value("python", "use_venv", "yes" if use else "no")


def install():
    print(f"[setup] Creating virtual environment in {PIPS}")
    try:
        venv.EnvBuilder(with_pip=True, clear=True).create(PIPS)
    except Exception as e:
        print(f"[setup] ERROR: cannot create the virtual environment: {e}")
        if os.name != "nt":
            print("[setup] Install the venv module first, e.g.: sudo apt install python3-venv")
        return False
    python = venv_python()
    names = [pip_name for pip_name, _ in requirements()]
    print(f"[setup] Installing: {' '.join(names)}")
    rc = subprocess.call([python, "-m", "pip", "install", "--disable-pip-version-check"] + names)
    if rc != 0:
        print(f"[setup] ERROR: pip install failed (exit code {rc}). Check the network connection and run again.")
        return False
    still = missing_packages(python)
    if still:
        print(f"[setup] ERROR: still missing after install: {' '.join(still)}")
        return False
    print("[setup] Done.")
    return True


if __name__ == "__main__":
    sys.exit(0 if install() else 1)
