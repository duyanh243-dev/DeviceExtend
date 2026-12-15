import cfg
import security
import queue
import socket
import struct
import subprocess
import threading

AUDIO_PORT = cfg.get_int("audio_sv", "audio_port", 1217)
CHUNK_MS = cfg.get_int("audio_sv", "chunk_ms", 20)
MAX_QUEUE = cfg.get_int("audio_sv", "max_queue", 8)


# ---- Audio sources: each source has .rate, .channels, .start(callback(bytes)), .stop() -------------------------------
class WindowsLoopback:
    def __init__(self):
        import pyaudiowpatch as pyaudio
        self.pa = pyaudio.PyAudio()
        self.pyaudio = pyaudio
        wasapi = self.pa.get_host_api_info_by_type(pyaudio.paWASAPI)
        dev = self.pa.get_device_info_by_index(wasapi["defaultOutputDevice"])
        if not dev.get("isLoopbackDevice"):
            for lb in self.pa.get_loopback_device_info_generator():
                if dev["name"] in lb["name"]:
                    dev = lb
                    break
            else:
                raise RuntimeError("no loopback device found for the default speakers: " + dev["name"])
        self.dev = dev
        self.src_channels = int(dev["maxInputChannels"])
        self.rate = int(dev["defaultSampleRate"])
        self.channels = 1 if self.src_channels == 1 else 2
        self.stream = None
        print(f"[audio] Capturing speakers: {dev['name']} ({self.rate} Hz, {self.src_channels} channels)")

    def start(self, callback):
        pyaudio = self.pyaudio
        src, out = self.src_channels, self.channels

        def cb(in_data, frame_count, time_info, status):
            if src > 2:
                import numpy as np
                in_data = np.frombuffer(in_data, dtype=np.int16).reshape(-1, src)[:, :2].tobytes()
            callback(in_data)
            return (None, pyaudio.paContinue)

        self.stream = self.pa.open(format=pyaudio.paInt16, channels=src, rate=self.rate, input=True,
                                   input_device_index=self.dev["index"],
                                   frames_per_buffer=self.rate * CHUNK_MS // 1000, stream_callback=cb)

    def stop(self):
        try:
            if self.stream is not None:
                self.stream.stop_stream()
                self.stream.close()
        except Exception:
            pass
        try:
            self.pa.terminate()
        except Exception:
            pass


class PulseMonitor:

    def __init__(self):
        self.rate, self.channels = 48000, 2
        self.proc = None
        self.thread = None

    def start(self, callback):
        cmd = ["parec", "--device=@DEFAULT_MONITOR@", "--format=s16le", f"--rate={self.rate}",
               f"--channels={self.channels}", f"--latency-msec={CHUNK_MS}", "--raw"]
        self.proc = subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
        size = self.rate * CHUNK_MS // 1000 * self.channels * 2

        def pump():
            while True:
                data = self.proc.stdout.read(size)
                if not data:
                    break
                callback(data)

        self.thread = threading.Thread(target=pump, daemon=True)
        self.thread.start()

    def stop(self):
        if self.proc is not None:
            try:
                self.proc.kill()
            except Exception:
                pass


def create_source():
    import os
    return WindowsLoopback() if os.name == "nt" else PulseMonitor()


# ---- Serving one client ---------------------------------------------------------------------------------------
def serve_client(conn, make_source=create_source, tag="[audio]"):
    q = queue.Queue(maxsize=MAX_QUEUE)
    stop = threading.Event()
    conn.settimeout(5.0)

    def push(data):
        while True:
            try:
                q.put_nowait(data)
                return
            except queue.Full:
                try:
                    q.get_nowait()
                except queue.Empty:
                    pass

    def watch():
        while not stop.is_set():
            try:
                if not conn.recv(1024):
                    break
            except socket.timeout:
                continue
            except OSError:
                break
        stop.set()

    source = None
    try:
        source = make_source()
        conn.sendall(struct.pack("<IHH", source.rate, source.channels, 16))
        threading.Thread(target=watch, daemon=True).start()
        source.start(push)
        while not stop.is_set():
            try:
                data = q.get(timeout=0.2)
            except queue.Empty:
                continue
            conn.sendall(data)
    except OSError:
        pass
    except Exception as e:
        print(f"{tag} error: {e}")
    finally:
        stop.set()
        if source is not None:
            source.stop()
        try:
            conn.close()
        except Exception:
            pass
        print(f"{tag} Client disconnected")


def run_audio_server():
    import winpower
    winpower.init_process("[audio]")
    srv = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    srv.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    srv.bind(("0.0.0.0", AUDIO_PORT))
    srv.listen(2)
    print(f"[audio] Listening on TCP {AUDIO_PORT} (PCM 16-bit, 8-byte header)")
    while True:
        try:
            conn, addr = srv.accept()
            if not security.allow(conn, "[audio]"):
                continue
            conn.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
            print(f"[audio] client connected: {addr}")
            threading.Thread(target=serve_client, args=(conn,), daemon=True).start()
        except Exception as e:
            print(f"[audio] tcp error: {e}")


if __name__ == "__main__":
    run_audio_server()
