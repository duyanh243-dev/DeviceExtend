import cfg
import security
import ctypes
import os
import socket
import struct
import subprocess
import threading
import time
from collections import deque

import debug
import ffmpeg_get
import streamcfg

H264_PORT = cfg.get_int("h264_server", "h264_port", 1215)
FPS = cfg.get_int("h264_server", "fps", 60)
BITRATE_KBPS = cfg.get_int("h264_server", "bitrate_kbps", 10000)
GOP = cfg.get_int("h264_server", "gop", 30)
MAX_QUEUE = cfg.get_int("h264_server", "max_queue", 6)
RETRY_SECONDS = cfg.get_num("h264_server", "retry_seconds", 3)
# để trống = theo [python] debug; true/false = ép bật/tắt
PRINT_STATS = cfg.get_bool("h264_server", "print_stats", debug.ENABLED)
SEND_BUFFER = cfg.get_int("h264_server", "send_buffer", 128 * 1024)
PRESET = cfg.get_str("h264_server", "preset", "ultrafast") or "ultrafast"
TUNE = cfg.get_str("h264_server", "tune", "zerolatency") or "zerolatency"
RTP_PKT_SIZE = cfg.get_int("h264_server", "rtp_pkt_size", 1400)
# encoder: auto = thử h264_nvenc (card NVIDIA) trước, không chạy được thì tự dùng libx264; nvenc = như auto; x264 = luôn dùng CPU
ENCODER_MODE = cfg.get_str("h264_server", "encoder", "auto").lower()
NVENC_PRESET = cfg.get_str("h264_server", "nvenc_preset", "p1") or "p1"
NVENC_TUNE = cfg.get_str("h264_server", "nvenc_tune", "ull") or "ull"
NVENC_PROFILE = cfg.get_str("h264_server", "nvenc_profile", "high") or "high"


class Stats:

    def __init__(self):
        self.t, self.n = {}, {}

    def add(self, key, dt):
        self.t[key] = self.t.get(key, 0.0) + dt
        self.n[key] = self.n.get(key, 0) + 1

    def take(self):
        t, n = self.t, self.n
        self.t, self.n = {}, {}
        return t, n


STATS = Stats()


def ffmpeg_warning():
    path = find_ffmpeg()
    try:
        out = subprocess.run([path, "-hide_banner", "-encoders"], capture_output=True, text=True, timeout=15).stdout
    except Exception:
        if os.name == "nt":
            return "ffmpeg.exe not found. Put ffmpeg.exe (with libx264) in tools/ or next to main.py."
        return "ffmpeg not found. H.264 mode will not work. Install it with: sudo apt install ffmpeg"
    if "libx264" not in out:
        return "This ffmpeg has no libx264 encoder. H.264 mode will not work. Install a build with libx264 (Ubuntu: sudo apt install ffmpeg)."
    return None


def find_ffmpeg():
    return ffmpeg_get.find()


NVENC = "h264_nvenc"
X264 = "libx264"
_enc = {"name": None}
_PROBE_W, _PROBE_H = 640, 360


def encoder_args(name):
    kbps = BITRATE_KBPS
    if name == NVENC:
        # NVENC: CBR, không B-frame, độ trễ thấp, IDR đúng chu kỳ GOP (tương đương tham số x264 bên dưới)
        return ["-c:v", NVENC, "-preset", NVENC_PRESET, "-tune", NVENC_TUNE, "-profile:v", NVENC_PROFILE,
                "-rc", "cbr", "-b:v", f"{kbps}k", "-maxrate", f"{kbps}k", "-bufsize", f"{kbps // 10}k",
                "-g", str(GOP), "-bf", "0", "-zerolatency", "1", "-delay", "0", "-forced-idr", "1", "-no-scenecut", "1"]
    return ["-c:v", X264, "-preset", PRESET, "-tune", TUNE,
            "-b:v", f"{kbps}k", "-maxrate", f"{kbps}k", "-bufsize", f"{kbps // 10}k",
            "-g", str(GOP), "-x264-params", f"keyint={GOP}:min-keyint={GOP}:scenecut=0"]


def build_cmd(rtp_port, width, height):
    cmd = [find_ffmpeg(), "-hide_banner", "-loglevel", "warning",
           "-fflags", "nobuffer", "-flags", "low_delay",
           "-f", "rawvideo", "-pix_fmt", "yuv420p", "-video_size", f"{width}x{height}",
           "-framerate", str(FPS), "-i", "pipe:0"]
    cmd += encoder_args(current_encoder())
    cmd += ["-pix_fmt", "yuv420p", "-bsf:v", "dump_extra=freq=keyframe",
            "-muxdelay", "0", "-flush_packets", "1",
            "-f", "rtp", f"rtp://127.0.0.1:{rtp_port}?pkt_size={RTP_PKT_SIZE}"]
    return cmd


def _tail(text, n=3):
    lines = [l.strip() for l in (text or "").splitlines() if l.strip()]
    return " | ".join(lines[-n:]) if lines else "no details from ffmpeg"


def probe_nvenc():
    """Chạy thử ffmpeg với h264_nvenc và đúng tham số sẽ dùng. Trả về (ok, lý do)."""
    flags = 0x08000000 if os.name == "nt" else 0
    exe = find_ffmpeg()
    try:
        enc = subprocess.run([exe, "-hide_banner", "-encoders"], capture_output=True, text=True,
                             timeout=15, creationflags=flags).stdout
    except Exception as e:
        return False, f"cannot run ffmpeg: {e}"
    if NVENC not in enc:
        return False, "this ffmpeg build has no h264_nvenc encoder"
    cmd = [exe, "-hide_banner", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "yuv420p",
           "-video_size", f"{_PROBE_W}x{_PROBE_H}", "-framerate", "30", "-i", "pipe:0"]
    cmd += encoder_args(NVENC) + ["-frames:v", "8", "-f", "null", "-"]
    debug.log(f"[h264] probing NVENC: {' '.join(cmd)}")
    try:
        r = subprocess.run(cmd, input=bytes(_PROBE_W * _PROBE_H * 3 // 2 * 8), capture_output=True,
                           timeout=20, creationflags=flags)
    except subprocess.TimeoutExpired:
        return False, "NVENC test timed out after 20 seconds"
    except Exception as e:
        return False, f"cannot run the NVENC test: {e}"
    if r.returncode != 0:
        return False, _tail(r.stderr.decode("utf-8", "replace"))
    return True, ""


def choose_encoder():
    """Chọn bộ mã hóa một lần cho tiến trình này và ghi log rõ ràng."""
    if ENCODER_MODE in ("x264", "libx264", "cpu"):
        _enc["name"] = X264
        print(f"[h264] Encoder: {X264} (CPU), as set by encoder = {ENCODER_MODE} in config.cfg")
        return X264
    ok, why = probe_nvenc()
    if ok:
        _enc["name"] = NVENC
        print(f"[h264] Encoder: {NVENC} (NVIDIA GPU), preset {NVENC_PRESET}, tune {NVENC_TUNE}, profile {NVENC_PROFILE}")
    else:
        _enc["name"] = X264
        print(f"[h264] {NVENC} is not usable: {why}")
        print(f"[h264] Falling back to {X264} (CPU).")
    return _enc["name"]


def current_encoder():
    return _enc["name"] or choose_encoder()


def fall_back_to_x264(tag, why):
    """NVENC hỏng giữa chừng: chuyển hẳn sang libx264 cho phiên này và các phiên sau."""
    if _enc["name"] == X264:
        return
    _enc["name"] = X264
    print(f"{tag} {NVENC} failed while streaming: {why}")
    print(f"{tag} Switching to {X264} (CPU) for this and later sessions. (set encoder = x264 in config.cfg to skip NVENC)")


# ---------------------------------------------------------------------------------------------
# Reassemble RTP packets (H.264, packetization-mode 1) into access units
# ---------------------------------------------------------------------------------------------
class Depacketizer:
    def __init__(self):
        self.nals = []
        self.fu = None
        self.expect = None
        self.broken = False

    def feed(self, pkt):
        if len(pkt) < 13:
            return None
        seq = (pkt[2] << 8) | pkt[3]
        if self.expect is not None and seq != self.expect:
            self.broken = True
            self.fu = None
        self.expect = (seq + 1) & 0xFFFF
        b0 = pkt[0]
        marker = pkt[1] >> 7
        off = 12 + 4 * (b0 & 0x0F)
        if b0 & 0x10:
            if len(pkt) < off + 4:
                return None
            off += 4 + 4 * ((pkt[off + 2] << 8) | pkt[off + 3])
        end = len(pkt)
        if b0 & 0x20 and end > off:
            end -= pkt[-1]
        payload = pkt[off:end]
        if payload:
            t = payload[0] & 0x1F
            if 1 <= t <= 23:
                self.nals.append(bytes(payload))
            elif t == 24:
                p = 1
                while p + 2 <= len(payload):
                    n = (payload[p] << 8) | payload[p + 1]
                    p += 2
                    self.nals.append(bytes(payload[p:p + n]))
                    p += n
            elif t == 28 and len(payload) >= 2:
                fu = payload[1]
                if fu & 0x80:
                    self.fu = bytearray([(payload[0] & 0xE0) | (fu & 0x1F)])
                    self.fu += payload[2:]
                elif self.fu is not None:
                    self.fu += payload[2:]
                if (fu & 0x40) and self.fu is not None:
                    self.nals.append(bytes(self.fu))
                    self.fu = None
        if marker:
            result = (self.nals, not self.broken)
            self.nals, self.fu, self.broken = [], None, False
            return result
        return None


def to_avcc(nals):
    return b"".join(struct.pack(">I", len(n)) + n for n in nals if n)


def has_idr(nals):
    return any(n and (n[0] & 0x1F) == 5 for n in nals)


class Outbox:

    def __init__(self):
        self.q = deque()
        self.cv = threading.Condition()
        self.need_idr = True
        self.closed = False
        self.drops = 0

    def reset(self):
        with self.cv:
            self.q.clear()
            self.need_idr = True

    def push(self, nals, ok=True):
        with self.cv:
            if not ok:
                self.drops += 1 + len(self.q)
                self.q.clear()
                self.need_idr = True
                return
            idr = has_idr(nals)
            if self.need_idr:
                if not idr:
                    self.drops += 1
                    return
                self.need_idr = False
            if len(self.q) >= MAX_QUEUE:
                self.drops += len(self.q)
                self.q.clear()
                if not idr:
                    self.drops += 1
                    self.need_idr = True
                    return
            self.q.append(to_avcc(nals))
            self.cv.notify()

    def pop(self):
        with self.cv:
            while not self.q and not self.closed:
                self.cv.wait()
            return self.q.popleft() if self.q else None

    def close(self):
        with self.cv:
            self.closed = True
            self.cv.notify_all()


# ---------------------------------------------------------------------------------------------
# One session: 1 client + 1 ffmpeg process
# ---------------------------------------------------------------------------------------------
def run_session(conn, get_frame, width, height, poll_resize=None, tag="[h264]"):
    udp = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    udp.setsockopt(socket.SOL_SOCKET, socket.SO_RCVBUF, 4 * 1024 * 1024)
    udp.bind(("127.0.0.1", 0))
    udp.settimeout(0.5)
    conn.settimeout(5.0)
    port = udp.getsockname()[1]

    flags = 0x08000000 if os.name == "nt" else 0
    debug.log(f"{tag} ffmpeg in use: {find_ffmpeg()}")

    def start_ffmpeg(w, h):
        return subprocess.Popen(build_cmd(port, w, h), stdin=subprocess.PIPE,
                                stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, creationflags=flags)

    try:
        proc = start_ffmpeg(width, height)
    except OSError as e:
        print(f"{tag} cannot run ffmpeg ({e}). Put ffmpeg.exe in tools/ (or next to main.py) or in PATH.")
        udp.close()
        return "encoder"

    out = Outbox()
    st = {"aus": 0, "sent": 0, "client_gone": False, "stop": False, "paused": False, "dp": Depacketizer()}

    def read_err(p=None):
        p = p or proc
        shown = 0
        for line in p.stderr:
            if shown < 15:
                print(f"{tag} ffmpeg: {line.decode('utf-8', 'replace').rstrip()}")
                shown += 1

    def watch_client():
        while not st["stop"]:
            try:
                data = conn.recv(1024)
            except socket.timeout:
                continue
            except OSError:
                data = b""
            if not data:
                st["client_gone"] = True
                st["stop"] = True
                out.close()
                return
            for b in data:
                if b == 0x50:
                    if not st["paused"]:
                        st["paused"] = True
                        out.reset()
                        print(f"{tag} Client screen off -> pausing video")
                elif b == 0x52:
                    if st["paused"]:
                        out.reset()
                        st["paused"] = False
                        print(f"{tag} Client screen on -> resuming video")

    def read_udp():
        while not st["stop"]:
            try:
                pkt, _ = udp.recvfrom(65535)
            except socket.timeout:
                continue
            except OSError:
                return
            res = st["dp"].feed(pkt)
            if res is not None:
                nals, ok = res
                st["aus"] += 1
                out.push(nals, ok)

    def send_loop():
        while True:
            data = out.pop()
            if data is None:
                return
            try:
                t0 = time.perf_counter()
                conn.sendall(struct.pack("<I", len(data)) + data)
                STATS.add("tcp_send", time.perf_counter() - t0)
                st["sent"] += len(data)
            except OSError:
                st["client_gone"] = True
                st["stop"] = True
                return

    def print_stats():
        last_aus, last_sent, last_drops = 0, 0, 0
        while not st["stop"]:
            time.sleep(1.0)
            t, n = STATS.take()
            aus, sent, drops = st["aus"], st["sent"], out.drops
            parts = []
            for k in ("capture", "prep", "pipe_write", "tcp_send"):
                if n.get(k):
                    parts.append(f"{k} {t[k] / n[k] * 1000:.1f}ms")
            debug.log(f"{tag} fed={n.get('pipe_write', 0)}/s  encoded={aus - last_aus}/s  "
                      f"sent={(sent - last_sent) // 1024}KB/s  drops={drops - last_drops}  | " + "  ".join(parts))
            last_aus, last_sent, last_drops = aus, sent, drops

    workers = [read_err, watch_client, read_udp, send_loop] + ([print_stats] if PRINT_STATS else [])
    threads = [threading.Thread(target=f, daemon=True) for f in workers]
    for t in threads:
        t.start()

    def restart_encoder(w, h, msg=None):
        nonlocal proc
        old = proc
        try:
            old.stdin.close()
        except Exception:
            pass
        try:
            old.kill()
        except Exception:
            pass
        old.wait()
        st["dp"] = Depacketizer()
        out.reset()
        proc = start_ffmpeg(w, h)
        threading.Thread(target=read_err, args=(proc,), daemon=True).start()
        print(msg or f"{tag} Frame size changed -> {w}x{h} (connection kept)")

    cur_size = [width, height]
    first_write = [None]
    NVENC_NO_VIDEO_TIMEOUT = 6.0
    interval = 1.0 / FPS
    next_t = time.perf_counter()
    last_poll = 0.0
    try:
        while not st["stop"]:
            if poll_resize is not None and time.perf_counter() - last_poll > 0.2:
                last_poll = time.perf_counter()
                new_size = poll_resize()
                if new_size is not None:
                    cur_size[0], cur_size[1] = new_size
                    restart_encoder(*new_size)
                    first_write[0] = None
                    next_t = time.perf_counter()
            if st["paused"]:
                time.sleep(0.05)
                next_t = time.perf_counter()
                continue
            frame = get_frame()
            if frame is None:
                time.sleep(0.002)
                continue
            t0 = time.perf_counter()
            if first_write[0] is None:
                first_write[0] = t0
            if (current_encoder() == NVENC and st["aus"] == 0 and not st["stop"]
                    and t0 - first_write[0] > NVENC_NO_VIDEO_TIMEOUT):
                fall_back_to_x264(tag, f"no video produced within {NVENC_NO_VIDEO_TIMEOUT:.0f} seconds")
                restart_encoder(*cur_size, msg=f"{tag} Restarted the encoder with {X264} (connection kept)")
                first_write[0] = None
                next_t = time.perf_counter()
                continue
            try:
                proc.stdin.write(frame)
            except (BrokenPipeError, OSError):
                if current_encoder() == NVENC and st["aus"] == 0 and not st["stop"]:
                    time.sleep(0.3)  # để các dòng lỗi của ffmpeg kịp in ra phía trên
                    fall_back_to_x264(tag, "ffmpeg stopped before producing any video (see the ffmpeg lines above)")
                    restart_encoder(*cur_size, msg=f"{tag} Restarted the encoder with {X264} (connection kept)")
                    first_write[0] = None
                    next_t = time.perf_counter()
                    continue
                raise
            STATS.add("pipe_write", time.perf_counter() - t0)
            next_t += interval
            delay = next_t - time.perf_counter()
            if delay > 0:
                time.sleep(delay)
            else:
                next_t = time.perf_counter()
    except (BrokenPipeError, OSError):
        pass
    finally:
        st["stop"] = True
        out.close()
        try:
            proc.stdin.close()
        except Exception:
            pass
        try:
            proc.kill()
        except Exception:
            pass
        proc.wait()
        udp.close()

    if st["client_gone"] or st["aus"] > 0:
        return "client"
    return "encoder"


# ---------------------------------------------------------------------------------------------
# TCP server (Windows: dxcam; Ubuntu: mss via linux_common.py; uses functions in monitor_server.py)
# ---------------------------------------------------------------------------------------------
def run_h264_server():
    import cv2
    import monitor_server as ms
    import winpower
    winpower.init_process("[h264]")
    choose_encoder()

    if os.name == "nt":
        try:
            ctypes.windll.winmm.timeBeginPeriod(1)
        except Exception:
            pass
    ms.enable_dpi_awareness()

    server_sock = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    server_sock.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    server_sock.bind(("0.0.0.0", H264_PORT))
    server_sock.listen(1)
    camera = None
    w0, h0 = streamcfg.get_size()
    print(f"[h264] Listening on TCP {H264_PORT}  (default {w0}x{h0} @ {FPS}fps, {BITRATE_KBPS} kbps; actual size follows what the app reports)")

    while True:
        conn = None
        try:
            conn, addr = server_sock.accept()
            if not security.allow(conn, "[h264]"):
                continue
            print(f"[h264] Client connected: {addr}")
            conn.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
            conn.setsockopt(socket.SOL_SOCKET, socket.SO_SNDBUF, SEND_BUFFER)
            camera = ms.open_camera()
            width, height = streamcfg.get_size()
            print(f"[h264] Sending frames at {width}x{height}")
            dims = [width, height]
            cursor_rect = [ms.get_display_rect() if ms.SHOW_CURSOR else None]
            seen_ver = [streamcfg.version()]
            camera.start(target_fps=FPS, video_mode=True)

            def get_frame():
                t0 = time.perf_counter()
                frame = camera.get_latest_frame()
                t1 = time.perf_counter()
                STATS.add("capture", t1 - t0)
                if frame is None:
                    return None
                small = cv2.resize(frame, (dims[0], dims[1]), interpolation=cv2.INTER_AREA)
                if cursor_rect[0] is not None:
                    pos = ms.get_cursor_pos()
                    if pos is not None:
                        ms.draw_cursor(small, cursor_rect[0], pos[0], pos[1])
                data = cv2.cvtColor(small, cv2.COLOR_BGR2YUV_I420).tobytes()
                STATS.add("prep", time.perf_counter() - t1)
                return data

            def poll_resize():
                nonlocal camera
                v = streamcfg.version()
                if v == seen_ver[0]:
                    return None
                seen_ver[0] = v
                ms.close_camera(camera)
                camera = ms.open_camera()
                camera.start(target_fps=FPS, video_mode=True)
                dims[0], dims[1] = streamcfg.get_size()
                if ms.SHOW_CURSOR:
                    cursor_rect[0] = ms.get_display_rect()
                return dims[0], dims[1]

            run_session(conn, get_frame, width, height, poll_resize)
            print("[h264] Client disconnected")
        except OSError as e:
            print(f"[h264] Client disconnected: {e}")
        except Exception as e:
            print(f"[h264] error: {e}")
            time.sleep(1)
        finally:
            if conn:
                try:
                    conn.close()
                except Exception:
                    pass
            ms.close_camera(camera)
            camera = None
            print("[h264] Waiting for client...")


if __name__ == "__main__":
    run_h264_server()
