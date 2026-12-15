//! tools/audio_sv.py - âm thanh PCM 16-bit (TCP 1217). Header 8 byte: u32 rate, u16 channels, u16 bits (LE).
//! Windows: WASAPI loopback qua cpal (Python: PyAudioWPatch). Linux: `parec` (PulseAudio/PipeWire), như Python.
use std::collections::VecDeque;
use std::io::{Read, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::Duration;

use crate::net;

struct Settings {
    port: u16,
    chunk_ms: u32,
    max_queue: usize,
}

fn settings() -> &'static Settings {
    static S: OnceLock<Settings> = OnceLock::new();
    S.get_or_init(|| {
        let c = crate::config::get();
        Settings {
            port: c.num("audio_sv", "audio_port", 1217u16),
            chunk_ms: c.num("audio_sv", "chunk_ms", 20u32),
            max_queue: c.num("audio_sv", "max_queue", 8usize),
        }
    })
}

/// Hàng đợi có giới hạn; đầy thì bỏ gói cũ nhất (Python: push() với queue.Full)
struct Queue {
    q: Mutex<VecDeque<Vec<u8>>>,
    cv: Condvar,
    max: usize,
}

impl Queue {
    fn push(&self, data: Vec<u8>) {
        let mut g = self.q.lock().unwrap();
        while g.len() >= self.max {
            g.pop_front();
        }
        g.push_back(data);
        self.cv.notify_one();
    }
    fn pop_timeout(&self, d: Duration) -> Option<Vec<u8>> {
        let mut g = self.q.lock().unwrap();
        if g.is_empty() {
            g = self.cv.wait_timeout(g, d).unwrap().0;
        }
        g.pop_front()
    }
}

type Callback = Box<dyn FnMut(Vec<u8>) + Send>;

trait Source {
    fn rate(&self) -> u32;
    fn channels(&self) -> u16;
    fn start(&mut self, cb: Callback) -> Result<(), String>;
    fn stop(&mut self);
}

/// Gom dữ liệu thành các khối đúng `chunk_bytes` (20 ms) rồi gọi callback
struct Chunker {
    acc: Vec<u8>,
    chunk_bytes: usize,
    cb: Callback,
}

impl Chunker {
    fn feed(&mut self, bytes: &[u8]) {
        self.acc.extend_from_slice(bytes);
        while self.acc.len() >= self.chunk_bytes {
            let rest = self.acc.split_off(self.chunk_bytes);
            let chunk = std::mem::replace(&mut self.acc, rest);
            (self.cb)(chunk);
        }
    }
}

// ---- Windows: WASAPI loopback ---------------------------------------------------------------------------
#[cfg(windows)]
struct Loopback {
    dev: cpal::Device,
    cfg: cpal::SupportedStreamConfig,
    rate: u32,
    channels: u16,
    stream: Option<cpal::Stream>,
}

#[cfg(windows)]
impl Loopback {
    fn new() -> Result<Loopback, String> {
        use cpal::traits::{DeviceTrait, HostTrait};
        let host = cpal::default_host();
        let dev = host.default_output_device().ok_or("no default output device (speakers)")?;
        let cfg = dev.default_output_config().map_err(|e| e.to_string())?;
        let src_channels = cfg.channels();
        let rate = cfg.sample_rate().0;
        println!(
            "[audio] Capturing speakers: {} ({rate} Hz, {src_channels} channels)",
            dev.name().unwrap_or_else(|_| "?".into())
        );
        Ok(Loopback { dev, cfg, rate, channels: if src_channels == 1 { 1 } else { 2 }, stream: None })
    }
}

#[cfg(windows)]
fn build_stream<T>(
    dev: &cpal::Device,
    cfg: &cpal::StreamConfig,
    conv: fn(T) -> i16,
    src_ch: usize,
    out_ch: usize,
    chunk_bytes: usize,
    cb: Callback,
) -> Result<cpal::Stream, String>
where
    T: cpal::SizedSample + Copy + Send + 'static,
{
    use cpal::traits::DeviceTrait;
    let mut chunker = Chunker { acc: Vec::with_capacity(chunk_bytes * 2), chunk_bytes, cb };
    let mut tmp: Vec<u8> = Vec::new();
    dev.build_input_stream(
        cfg,
        move |data: &[T], _| {
            tmp.clear();
            for frame in data.chunks_exact(src_ch) {
                for &s in &frame[..out_ch] {
                    tmp.extend_from_slice(&conv(s).to_le_bytes());
                }
            }
            chunker.feed(&tmp);
        },
        |e| println!("[audio] stream error: {e}"),
        None,
    )
    .map_err(|e| e.to_string())
}

#[cfg(windows)]
impl Source for Loopback {
    fn rate(&self) -> u32 {
        self.rate
    }
    fn channels(&self) -> u16 {
        self.channels
    }
    fn start(&mut self, cb: Callback) -> Result<(), String> {
        use cpal::traits::StreamTrait;
        let chunk_bytes = (self.rate * settings().chunk_ms / 1000) as usize * self.channels as usize * 2;
        let sc: cpal::StreamConfig = self.cfg.clone().into();
        let (src, out) = (self.cfg.channels() as usize, self.channels as usize);
        let stream = match self.cfg.sample_format() {
            cpal::SampleFormat::F32 => {
                build_stream::<f32>(&self.dev, &sc, |x| (x.clamp(-1.0, 1.0) * 32767.0) as i16, src, out, chunk_bytes, cb)?
            }
            cpal::SampleFormat::I16 => build_stream::<i16>(&self.dev, &sc, |x| x, src, out, chunk_bytes, cb)?,
            cpal::SampleFormat::U16 => {
                build_stream::<u16>(&self.dev, &sc, |x| (x as i32 - 32768) as i16, src, out, chunk_bytes, cb)?
            }
            f => return Err(format!("unsupported sample format {f:?}")),
        };
        stream.play().map_err(|e| e.to_string())?;
        self.stream = Some(stream);
        Ok(())
    }
    fn stop(&mut self) {
        self.stream = None; // drop dừng luồng
    }
}

// ---- Linux (và macOS nếu có parec): PulseAudio monitor ---------------------------------------------------------
#[cfg(not(windows))]
struct PulseMonitor {
    child: Option<std::process::Child>,
}

#[cfg(not(windows))]
impl Source for PulseMonitor {
    fn rate(&self) -> u32 {
        48000
    }
    fn channels(&self) -> u16 {
        2
    }
    fn start(&mut self, mut cb: Callback) -> Result<(), String> {
        use std::process::{Command, Stdio};
        let chunk_ms = settings().chunk_ms;
        let mut child = Command::new("parec")
            .args([
                "--device=@DEFAULT_MONITOR@",
                "--format=s16le",
                "--rate=48000",
                "--channels=2",
                &format!("--latency-msec={chunk_ms}"),
                "--raw",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("cannot run parec ({e}). Install pulseaudio-utils."))?;
        let mut out = child.stdout.take().ok_or("no stdout")?;
        let size = (48000 * chunk_ms / 1000) as usize * 2 * 2;
        std::thread::spawn(move || {
            let mut buf = vec![0u8; size];
            while out.read_exact(&mut buf).is_ok() {
                cb(buf.clone());
            }
        });
        self.child = Some(child);
        Ok(())
    }
    fn stop(&mut self) {
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

fn create_source() -> Result<Box<dyn Source>, String> {
    #[cfg(windows)]
    {
        Ok(Box::new(Loopback::new()?))
    }
    #[cfg(not(windows))]
    {
        Ok(Box::new(PulseMonitor { child: None }))
    }
}

// ---- Phục vụ một client ------------------------------------------------------------------------------------------
fn serve_client(mut conn: TcpStream, tag: &str) {
    let queue = Arc::new(Queue { q: Mutex::new(VecDeque::new()), cv: Condvar::new(), max: settings().max_queue });
    let stop = Arc::new(AtomicBool::new(false));
    let _ = conn.set_read_timeout(Some(Duration::from_secs(5)));

    let result: Result<(), String> = (|| {
        let mut source = create_source()?;
        let mut header = Vec::with_capacity(8);
        header.extend_from_slice(&source.rate().to_le_bytes());
        header.extend_from_slice(&source.channels().to_le_bytes());
        header.extend_from_slice(&16u16.to_le_bytes());
        conn.write_all(&header).map_err(|e| e.to_string())?;

        // luồng canh client: client đóng kết nối thì dừng
        let (mut rd, stop2) = (conn.try_clone().map_err(|e| e.to_string())?, Arc::clone(&stop));
        std::thread::spawn(move || {
            let mut b = [0u8; 1024];
            while !stop2.load(Ordering::Relaxed) {
                match rd.read(&mut b) {
                    Ok(0) => break,
                    Ok(_) => {}
                    Err(e) if net::is_timeout(&e) => continue,
                    Err(_) => break,
                }
            }
            stop2.store(true, Ordering::SeqCst);
        });

        let q2 = Arc::clone(&queue);
        if let Err(e) = source.start(Box::new(move |d| q2.push(d))) {
            source.stop();
            return Err(e);
        }
        let mut res = Ok(());
        while !stop.load(Ordering::Relaxed) {
            if let Some(data) = queue.pop_timeout(Duration::from_millis(200)) {
                if conn.write_all(&data).is_err() {
                    break;
                }
            }
        }
        source.stop();
        res = res.and(Ok(()));
        res
    })();
    if let Err(e) = result {
        println!("{tag} error: {e}");
    }
    stop.store(true, Ordering::SeqCst);
    let _ = conn.shutdown(Shutdown::Both);
    println!("{tag} Client disconnected");
}

pub fn run_audio_server() {
    crate::winpower::init_process("[audio]");
    let port = settings().port;
    let listener = match net::listen(port, 2) {
        Ok(l) => l,
        Err(e) => {
            println!("[audio] cannot listen on {port}: {e}");
            return;
        }
    };
    println!("[audio] Listening on TCP {port} (PCM 16-bit, 8-byte header)");
    for conn in listener.incoming() {
        match conn {
            Ok(c) => {
                if !crate::security::allow(&c, "[audio]") {
                    continue;
                }
                net::tune(&c, false, None);
                println!("[audio] client connected: {:?}", c.peer_addr().ok());
                std::thread::spawn(move || serve_client(c, "[audio]"));
            }
            Err(e) => println!("[audio] tcp error: {e}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn chunker_emits_exact_chunks() {
        let got: Arc<Mutex<Vec<usize>>> = Arc::new(Mutex::new(Vec::new()));
        let g2 = Arc::clone(&got);
        let mut c = Chunker { acc: Vec::new(), chunk_bytes: 8, cb: Box::new(move |d| g2.lock().unwrap().push(d.len())) };
        c.feed(&[0; 5]);
        c.feed(&[0; 14]);
        assert_eq!(*got.lock().unwrap(), vec![8, 8]);
        assert_eq!(c.acc.len(), 3);
    }
    #[test]
    fn queue_drops_oldest() {
        let q = Queue { q: Mutex::new(VecDeque::new()), cv: Condvar::new(), max: 2 };
        q.push(vec![1]);
        q.push(vec![2]);
        q.push(vec![3]);
        assert_eq!(q.pop_timeout(Duration::from_millis(1)), Some(vec![2]));
    }
}
