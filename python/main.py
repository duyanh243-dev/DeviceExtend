import ctypes
import multiprocessing
import os
import subprocess
import sys

ROOT = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(ROOT, "tools"))
import cfg


def ask_use_venv(missing):
    print(f"[app] Missing Python packages: {' '.join(missing)}")
    try:
        answer = input("[app] Install them into the ./pips virtual environment? [y/n]: ").strip().lower()
    except EOFError:
        return None
    return answer in ("y", "yes")


def bootstrap():
    import setup
    setup.ensure_config()
    if os.environ.get("IOSEXTEND_VENV") == "1":
        return
    use = setup.read_use_venv()
    if use is False:
        return
    python = setup.venv_python()
    missing = setup.missing_packages(python)
    if missing:
        if use is None:
            use = ask_use_venv(missing)
            if use is None:
                return
            setup.write_use_venv(use)
            if not use:
                print("[app] Continuing without a virtual environment (saved in config.cfg: use_venv = no).")
                return
        if not setup.install():
            print("[app] Setup failed. Fix the error above, or set use_venv = no in config.cfg to use the system Python.")
            sys.exit(1)
    elif use is None:
        setup.write_use_venv(True)
    env = dict(os.environ, IOSEXTEND_VENV="1")
    proc = subprocess.Popen([python, os.path.abspath(__file__)] + sys.argv[1:], env=env)
    while True:
        try:
            sys.exit(proc.wait())
        except KeyboardInterrupt:
            continue


if __name__ == "__main__":
    bootstrap()
    # kiểm tra ffmpeg ngay sau bước pip (trước khi nạp các module nặng và trước khi xin quyền Admin); thiếu thì tự tải
    try:
        import ffmpeg_get
        ffmpeg_get.ensure()
    except Exception as e:
        print(f"[app] WARNING: ffmpeg check failed: {type(e).__name__}: {e}")

try:
    from info import show_info
except ImportError:
    def show_info():
        pass

try:
    from monitor_server import run_monitor_server, OUTPUT_IDX
    import debug
    import winpower
    import display_mode
    import session_ctl
    import discovery
    from h264_server import run_h264_server, ffmpeg_warning
    from audio_sv import run_audio_server
    if os.name == "nt":
        from mouse_sv import run_mouse_server
        from keyboard_sv import run_keyboard_server
        from touch_sv import run_touch_server
    else:
        from mouse_sv_linux import run_mouse_server
        from keyboard_sv_linux import run_keyboard_server
except ImportError as e:
    print(f"[app] ERROR: {type(e).__name__}: {e}")
    print("[app] A required Python package or file is missing. Delete config.cfg to be asked about the virtual environment again, or install the package manually.")
    sys.exit(1)

AUTO_ELEVATE = cfg.get_bool("main", "auto_elevate", True)


def is_admin():
    try:
        return bool(ctypes.windll.shell32.IsUserAnAdmin())
    except Exception:
        return False


def main():
    show_info()
    print("-" * 50)
    if debug.ENABLED:
        print("[app] Debug mode is ON (debug = True in config.cfg)")

    if os.name == "nt" and not is_admin():
        if AUTO_ELEVATE:
            args = " ".join('"%s"' % a for a in sys.argv)
            if ctypes.windll.shell32.ShellExecuteW(None, "runas", sys.executable, args, None, 1) > 32:
                sys.exit(0)
            print("[app] Could not get Admin rights, continuing in normal mode.")
        print("[app] WARNING: not running as Admin. Games running as Admin will ignore mouse/keyboard from the app.")
        print("[app] Please rerun with 'Run as administrator' (or set auto_elevate = true in config.cfg).")
        print("-" * 50)

    warning = ffmpeg_warning()
    if warning:
        print(f"[app] WARNING: {warning}")

    session_ctl.start(OUTPUT_IDX)
    discovery.start()

    winpower.keep_awake()

    processes = [
        multiprocessing.Process(target=run_monitor_server, name="monitor_server"),
        multiprocessing.Process(target=run_mouse_server, name="mouse_server"),
        multiprocessing.Process(target=run_keyboard_server, name="keyboard_server"),
        multiprocessing.Process(target=run_h264_server, name="h264_server"),
        multiprocessing.Process(target=run_audio_server, name="audio_server"),
    ]

    if os.name == "nt":
        processes.append(multiprocessing.Process(target=run_touch_server, name="touch_server"))

    for p in processes:
        p.start()
        print(f"[app] Running {p.name} (pid={p.pid})")

    try:
        for p in processes:
            p.join()
    except KeyboardInterrupt:
        print("\n[app] Stopping")
        for p in processes:
            p.terminate()
        for p in processes:
            p.join()
        display_mode.restore()
        sys.exit(0)
    display_mode.restore()


if __name__ == "__main__":
    main()
