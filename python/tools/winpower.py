import cfg
import ctypes
import os
import threading
import time

import debug

HEALTH_INTERVAL = cfg.get_float("winpower", "health_interval", 60.0)

_ES_CONTINUOUS = 0x80000000
_ES_SYSTEM_REQUIRED = 0x00000001
_ES_DISPLAY_REQUIRED = 0x00000002


def keep_awake():
    if os.name != "nt":
        return False
    try:
        fn = ctypes.windll.kernel32.SetThreadExecutionState
        fn.argtypes = [ctypes.c_uint32]
        fn.restype = ctypes.c_uint32
        ok = fn(_ES_CONTINUOUS | _ES_SYSTEM_REQUIRED | _ES_DISPLAY_REQUIRED) != 0
        if ok:
            print("[power] Keeping the PC from turning off the screen / sleeping while the server runs.")
        return ok
    except Exception as e:
        print(f"[power] Could not set keep-awake mode: {e}")
        return False


class _PowerThrottlingState(ctypes.Structure):
    _fields_ = (("Version", ctypes.c_uint32), ("ControlMask", ctypes.c_uint32), ("StateMask", ctypes.c_uint32))


def disable_power_throttling():
    if os.name != "nt":
        return False
    try:
        k32 = ctypes.windll.kernel32
        k32.GetCurrentProcess.restype = ctypes.c_void_p
        k32.SetProcessInformation.argtypes = [ctypes.c_void_p, ctypes.c_int, ctypes.c_void_p, ctypes.c_uint32]
        k32.SetProcessInformation.restype = ctypes.c_int
        st = _PowerThrottlingState(1, 0x1 | 0x4, 0)
        return bool(k32.SetProcessInformation(k32.GetCurrentProcess(), 4, ctypes.byref(st), ctypes.sizeof(st)))
    except Exception:
        return False


def _health_windows():
    class COUNTERS(ctypes.Structure):
        _fields_ = (("cb", ctypes.c_uint32), ("PageFaultCount", ctypes.c_uint32),
                    ("PeakWorkingSetSize", ctypes.c_size_t), ("WorkingSetSize", ctypes.c_size_t),
                    ("QuotaPeakPagedPoolUsage", ctypes.c_size_t), ("QuotaPagedPoolUsage", ctypes.c_size_t),
                    ("QuotaPeakNonPagedPoolUsage", ctypes.c_size_t), ("QuotaNonPagedPoolUsage", ctypes.c_size_t),
                    ("PagefileUsage", ctypes.c_size_t), ("PeakPagefileUsage", ctypes.c_size_t),
                    ("PrivateUsage", ctypes.c_size_t))
    k32 = ctypes.windll.kernel32
    k32.GetCurrentProcess.restype = ctypes.c_void_p
    proc = k32.GetCurrentProcess()
    c = COUNTERS()
    c.cb = ctypes.sizeof(c)
    ctypes.windll.psapi.GetProcessMemoryInfo.argtypes = [ctypes.c_void_p, ctypes.c_void_p, ctypes.c_uint32]
    ctypes.windll.psapi.GetProcessMemoryInfo(proc, ctypes.byref(c), c.cb)
    handles = ctypes.c_uint32(0)
    k32.GetProcessHandleCount.argtypes = [ctypes.c_void_p, ctypes.POINTER(ctypes.c_uint32)]
    k32.GetProcessHandleCount(proc, ctypes.byref(handles))
    return c.PrivateUsage / 1048576.0, handles.value


def _health_linux():
    mem = 0.0
    with open("/proc/self/status") as f:
        for line in f:
            if line.startswith("VmRSS:"):
                mem = int(line.split()[1]) / 1024.0
    return mem, len(os.listdir("/proc/self/fd"))


def start_health_log(tag, interval=HEALTH_INTERVAL):
    if not debug.ENABLED:
        return

    def loop():
        while True:
            time.sleep(interval)
            try:
                mem, handles = _health_windows() if os.name == "nt" else _health_linux()
                debug.log(f"{tag} health: memory {mem:.1f} MB  handles/fds {handles}  threads {threading.active_count()}")
            except Exception:
                return
    threading.Thread(target=loop, daemon=True).start()


def init_process(tag):
    disable_power_throttling()
    start_health_log(tag)
