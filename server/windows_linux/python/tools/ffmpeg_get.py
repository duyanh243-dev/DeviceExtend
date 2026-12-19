"""Locate ffmpeg; if missing, download ffmpeg 5.1 (ffbinaries-prebuilt v5.1) into tools/ and extract it.
Standard library only. A progress bar is always printed (independent of debug mode).
ensure() is called early at startup (main.py, right after the pip step); h264_server only calls find()."""
import os
import sys
import time

import cfg

BASE_URL = "https://github.com/ffbinaries/ffbinaries-prebuilt/releases/download/v5.1/"
TOOLS_DIR = os.path.dirname(os.path.abspath(__file__))
BIN_NAME = "ffmpeg.exe" if os.name == "nt" else "ffmpeg"

PATH_SETTING = cfg.get_str("h264_server", "ffmpeg_path", "")
AUTO_DOWNLOAD = cfg.get_bool("h264_server", "ffmpeg_auto_download", True)
URL_SETTING = cfg.get_str("h264_server", "ffmpeg_url", "")

_cache = [None]
_tried = [False]


def asset_tag(system=None, machine=None):
    """Zip file suffix in the v5.1 release (no macOS, win-32 or 32-bit linux-arm)."""
    import platform
    system = (system or platform.system()).lower()
    machine = (machine or platform.machine()).lower()
    if machine in ("amd64", "x86_64", "x64"):
        arch = "64"
    elif machine in ("i386", "i686", "x86"):
        arch = "32"
    elif machine in ("aarch64", "arm64"):
        arch = "arm-64"
    else:
        return None
    return {("windows", "64"): "win-64", ("linux", "64"): "linux-64",
            ("linux", "32"): "linux-32", ("linux", "arm-64"): "linux-arm-64"}.get((system, arch))


def _mb(n):
    return f"{n / 1048576:.1f}"


def format_bar(label, got, total, elapsed, width=24):
    speed = got / elapsed if elapsed > 0 else 0
    if total > 0:
        frac = min(1.0, got / total)
        filled = int(frac * width)
        return (f"[h264] {label} [{'#' * filled}{'-' * (width - filled)}] {int(frac * 100):3d}%  "
                f"{_mb(got)}/{_mb(total)} MB  {_mb(speed)} MB/s")
    return f"[h264] {label} {_mb(got)} MB  {_mb(speed)} MB/s"


class Progress:
    """One-line progress bar (\\r) on the console; when redirected to a file, prints every 10%."""

    def __init__(self, label):
        self.label = label
        self.tty = sys.stdout.isatty()
        self.t0 = time.time()
        self.last_draw = 0.0
        self.last_step = -1
        self.width = 0

    def update(self, got, total, force=False):
        now = time.time()
        if self.tty:
            if not force and now - self.last_draw < 0.1:
                return
            self.last_draw = now
            line = format_bar(self.label, got, total, now - self.t0)
            self.width = max(self.width, len(line))
            sys.stdout.write("\r" + line.ljust(self.width))
            sys.stdout.flush()
        else:
            step = int(got * 10 // total) if total > 0 else int((now - self.t0) // 5)
            if force or step != self.last_step:
                self.last_step = step
                print(format_bar(self.label, got, total, now - self.t0), flush=True)

    def done(self, got, total):
        self.update(got, total, force=True)
        if self.tty:
            sys.stdout.write("\n")
            sys.stdout.flush()


def download(url, tools_dir=TOOLS_DIR):
    """Download the zip and extract the ffmpeg file into tools_dir. Returns the path; raises Exception on failure."""
    import urllib.request
    import zipfile
    os.makedirs(tools_dir, exist_ok=True)
    tmp = os.path.join(tools_dir, "ffmpeg-download.zip")
    dest = os.path.join(tools_dir, BIN_NAME)
    try:
        print("[h264] Connecting to github.com ...", flush=True)
        req = urllib.request.Request(url, headers={"User-Agent": "DevicesExtend"})
        with urllib.request.urlopen(req, timeout=60) as r, open(tmp, "wb") as f:
            total = int(r.headers.get("Content-Length") or 0)
            bar, got = Progress("Downloading ffmpeg"), 0
            bar.update(0, total, force=True)
            while True:
                chunk = r.read(256 * 1024)
                if not chunk:
                    break
                f.write(chunk)
                got += len(chunk)
                bar.update(got, total)
            bar.done(got, total or got)
        with zipfile.ZipFile(tmp) as z:
            info = next((i for i in z.infolist() if os.path.basename(i.filename) == BIN_NAME), None)
            if info is None:
                raise RuntimeError(f"the zip did not contain {BIN_NAME}")
            bar, done = Progress("Extracting ffmpeg  "), 0
            bar.update(0, info.file_size, force=True)
            with z.open(info) as src, open(dest, "wb") as out:
                while True:
                    chunk = src.read(1 << 20)
                    if not chunk:
                        break
                    out.write(chunk)
                    done += len(chunk)
                    bar.update(done, info.file_size)
            bar.done(done, info.file_size)
    finally:
        try:
            os.remove(tmp)
        except OSError:
            pass
    if os.name != "nt":
        os.chmod(dest, 0o755)
    return dest


def _local():
    parent = os.path.dirname(TOOLS_DIR)
    for folder in (TOOLS_DIR, parent):
        for name in ("ffmpeg.exe", "ffmpeg"):
            p = os.path.join(folder, name)
            if os.path.exists(p):
                return p
    return None


def find():
    """ffmpeg path: ffmpeg_path > tools/ or the main.py folder > downloaded 5.1 > ffmpeg in PATH."""
    if PATH_SETTING:
        return PATH_SETTING
    if _cache[0]:
        return _cache[0]
    p = _local()
    if p:
        _cache[0] = p
        return p
    if AUTO_DOWNLOAD and not _tried[0]:
        _tried[0] = True
        tag = asset_tag()
        url = URL_SETTING or (f"{BASE_URL}ffmpeg-5.1-{tag}.zip" if tag else "")
        if not url:
            print("[h264] No ffmpeg 5.1 download for this system. Install ffmpeg yourself or set ffmpeg_path in config.cfg.")
        else:
            print(f"[h264] ffmpeg not found. Downloading it into {TOOLS_DIR} (one time) ...")
            print(f"[h264] {url}", flush=True)
            try:
                _cache[0] = download(url)
                print(f"[h264] ffmpeg ready: {_cache[0]}")
                return _cache[0]
            except Exception as e:
                print(f"\n[h264] Could not download ffmpeg: {e}")
                print(f"[h264] Put {BIN_NAME} into {TOOLS_DIR} by hand, or set ffmpeg_path in config.cfg.")
    return "ffmpeg.exe" if os.name == "nt" else "ffmpeg"


def ensure():
    """Call early at startup: check for ffmpeg now and download it if missing."""
    print("[app] Checking ffmpeg ...", flush=True)
    p = find()
    if _cache[0] or PATH_SETTING:
        print(f"[app] ffmpeg: {p}")
    return p
