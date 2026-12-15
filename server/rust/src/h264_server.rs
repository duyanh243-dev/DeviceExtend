//! tools/h264_server.py - luồng H.264 (TCP 1215).
//! Quy trình giữ nguyên như Python: khung I420 -> ffmpeg (libx264) -> RTP/UDP 127.0.0.1 -> ghép lại thành
//! access unit -> gửi `[u32 LE độ dài][NAL kiểu AVCC]` cho thiết bị.
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpStream, UdpSocket};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::capture::Camera;
use crate::{convert, debug, monitor_server as ms, net, platform, streamcfg};

pub struct Settings {
    pub port: u16,
    pub fps: u32,
    pub bitrate_kbps: u32,
    pub gop: u32,
    pub max_queue: usize,
    pub send_buffer: usize,
    pub print_stats: bool,
    pub ffmpeg_path: Option<String>,
    pub ffmpeg_auto_download: bool,
    pub ffmpeg_url: Option<String>,
    pub preset: String,
    pub tune: String,
    pub rtp_pkt_size: u32,
    pub encoder_mode: String,
    pub nvenc_preset: String,
    pub nvenc_tune: String,
    pub nvenc_profile: String,
}

pub fn settings() -> &'static Settings {
    static S: OnceLock<Settings> = OnceLock::new();
    S.get_or_init(|| {
        let c = crate::config::get();
        let sec = "h264_server";
        Settings {
            port: c.num(sec, "h264_port", 1215u16),
            fps: c.num(sec, "fps", 60u32),
            bitrate_kbps: c.num(sec, "bitrate_kbps", 10000u32),
            gop: c.num(sec, "gop", 30u32),
            max_queue: c.num(sec, "max_queue", 6usize),
            send_buffer: c.num(sec, "send_buffer", 128 * 1024usize),
            print_stats: c.opt_str(sec, "print_stats").map(|_| c.boolean(sec, "print_stats", false)).unwrap_or_else(debug::enabled),
            ffmpeg_path: c.opt_str(sec, "ffmpeg_path"),
            ffmpeg_auto_download: c.boolean(sec, "ffmpeg_auto_download", true),
            ffmpeg_url: c.opt_str(sec, "ffmpeg_url"),
            preset: c.str(sec, "preset", "ultrafast"),
            tune: c.str(sec, "tune", "zerolatency"),
            rtp_pkt_size: c.num(sec, "rtp_pkt_size", 1400u32),
            encoder_mode: c.str(sec, "encoder", "auto").to_lowercase(),
            nvenc_preset: c.str(sec, "nvenc_preset", "p1"),
            nvenc_tune: c.str(sec, "nvenc_tune", "ull"),
            nvenc_profile: c.str(sec, "nvenc_profile", "high"),
        }
    })
}

// ---- Thống kê (debug) ---------------------------------------------------------------------------------
#[derive(Default)]
struct Stats {
    t: Mutex<std::collections::HashMap<&'static str, (f64, u64)>>,
}

fn stats() -> &'static Stats {
    static S: OnceLock<Stats> = OnceLock::new();
    S.get_or_init(Stats::default)
}

impl Stats {
    fn add(&self, key: &'static str, dt: Duration) {
        let mut g = self.t.lock().unwrap();
        let e = g.entry(key).or_insert((0.0, 0));
        e.0 += dt.as_secs_f64();
        e.1 += 1;
    }
    fn take(&self) -> std::collections::HashMap<&'static str, (f64, u64)> {
        std::mem::take(&mut *self.t.lock().unwrap())
    }
}

// ---- ffmpeg ---------------------------------------------------------------------------------------------
fn auto_download() -> Option<PathBuf> {
    crate::paths::prepare();
    let tools = crate::paths::download_dir()?;
    let url = match crate::config::get().opt_str("h264_server", "ffmpeg_url").or_else(crate::ffmpeg_dl::default_url) {
        Some(u) => u,
        None => {
            println!("[h264] No ffmpeg 5.1 download for this system. Install ffmpeg yourself or set ffmpeg_path in config.cfg.");
            return None;
        }
    };
    println!("[h264] ffmpeg not found. Downloading it into {} (one time, may take a minute)...", tools.display());
    println!("[h264] {url}");
    crate::status::plugin_busy(crate::status::Plugin::Ffmpeg, "Downloading ffmpeg ...", None, "—");
    match crate::ffmpeg_dl::download(&url, &tools) {
        Ok(p) => {
            println!("[h264] ffmpeg ready: {}", p.display());
            Some(p)
        }
        Err(e) => {
            crate::status::plugin_error(crate::status::Plugin::Ffmpeg, format!("Could not download ffmpeg: {e}"));
            println!("[h264] Could not download ffmpeg: {e}");
            println!("[h264] Put {} into {} by hand, or set ffmpeg_path in config.cfg.", crate::ffmpeg_dl::bin_name(), tools.display());
            None
        }
    }
}

/// ffmpeg đã tìm/tải được (chỉ nhớ khi THẬT SỰ có, để cài sau đó vẫn được nhận ra).
static FFMPEG_FOUND: Mutex<Option<PathBuf>> = Mutex::new(None);

fn remember(p: &PathBuf) {
    *FFMPEG_FOUND.lock().unwrap_or_else(|e| e.into_inner()) = Some(p.clone());
}

/// Tìm ffmpeg có sẵn (không tải). Chỉ tìm cạnh file chạy, tools/, data/cache/download/, rồi PATH; không lên thư mục cha
/// để khỏi lấy nhầm ffmpeg của chương trình khác.
fn locate_ffmpeg() -> Option<PathBuf> {
    // đọc thẳng config (không qua settings() đã nhớ) để không "đóng băng" giá trị trước khi bước thiết lập lần đầu ghi xong
    if let Some(p) = crate::config::get().opt_str("h264_server", "ffmpeg_path") {
        let p = PathBuf::from(p);
        return if p.is_file() || runs(&p) { Some(p) } else { None };
    }
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(d) = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.to_path_buf())) {
        dirs.push(d.clone());
        dirs.push(d.join("tools"));
        crate::paths::prepare();
        if let Some(dl) = crate::paths::download_dir() {
            dirs.push(dl);
        }
    }
    for d in dirs {
        for name in ["ffmpeg.exe", "ffmpeg"] {
            let p = d.join(name);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    let name = PathBuf::from(if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" });
    if runs(&name) {
        return Some(name);
    }
    None
}

fn runs(p: &PathBuf) -> bool {
    let mut cmd = Command::new(p);
    cmd.arg("-version").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    hide_window(&mut cmd);
    cmd.status().is_ok()
}

/// Đã có ffmpeg dùng được chưa (để giao diện nhắc cài). Có kết quả dương thì nhớ luôn.
pub fn ffmpeg_present() -> bool {
    if FFMPEG_FOUND.lock().unwrap_or_else(|e| e.into_inner()).is_some() {
        return true;
    }
    match locate_ffmpeg() {
        Some(p) => {
            remember(&p);
            true
        }
        None => false,
    }
}

/// Luôn đọc thẳng config (không dùng settings() đã nhớ): lựa chọn ở bước thiết lập được ghi SAU khi chương trình khởi động.
fn auto_flag() -> bool {
    crate::config::get().boolean("h264_server", "ffmpeg_auto_download", true)
}

static DOWNLOAD_FAILED: AtomicBool = AtomicBool::new(false);

/// Dành cho giao diện: ffmpeg đã có, HOẶC sắp được tự tải (đang bật tự tải và chưa lỗi) -> chưa cần nhắc cài.
/// Nhờ vậy thanh nhắc không nháy lên trong lúc chờ backend bắt đầu tải.
pub fn ffmpeg_expected() -> bool {
    ffmpeg_present() || (auto_flag() && !DOWNLOAD_FAILED.load(Ordering::Relaxed))
}

/// Người dùng bấm "Install now": tải ffmpeg ngay (bất kể `ffmpeg_auto_download`), tiến độ hiện ở Dashboard.
pub fn install_ffmpeg_async() {
    static RUNNING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if RUNNING.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    let _ = std::thread::Builder::new().name("ffmpeg-install".into()).spawn(|| {
        DOWNLOAD_FAILED.store(false, Ordering::Relaxed);
        if !ffmpeg_present() {
            if let Some(p) = auto_download() {
                remember(&p);
                crate::status::plugin_ready(crate::status::Plugin::Ffmpeg, format!("Ready · {}", p.display()));
            }
        }
        RUNNING.store(false, std::sync::atomic::Ordering::SeqCst);
    });
}

fn find_ffmpeg() -> PathBuf {
    if let Some(p) = FFMPEG_FOUND.lock().unwrap_or_else(|e| e.into_inner()).clone() {
        return p;
    }
    if let Some(p) = locate_ffmpeg() {
        remember(&p);
        return p;
    }
    // chưa có -> tự tải ffmpeg 5.1 vào data/cache/download (tắt bằng ffmpeg_auto_download = false)
    if auto_flag() {
        match auto_download() {
            Some(p) => {
                remember(&p);
                return p;
            }
            None => DOWNLOAD_FAILED.store(true, Ordering::Relaxed),
        }
    }
    PathBuf::from(if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" })
}

#[cfg(windows)]
pub(crate) fn hide_window(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
}
#[cfg(not(windows))]
pub(crate) fn hide_window(_cmd: &mut Command) {}

/// ffmpeg chạy ở mức ưu tiên "Below normal" (mặc định) để khi nó ngốn CPU thì giao diện và các ứng dụng khác vẫn mượt.
/// `ffmpeg_priority = normal` trong [h264_server] để tắt.
#[cfg(windows)]
fn lower_priority(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    if !crate::config::get().str("h264_server", "ffmpeg_priority", "below_normal").trim().eq_ignore_ascii_case("normal") {
        cmd.creation_flags(0x0800_0000 | 0x0000_4000); // CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS
    }
}
#[cfg(not(windows))]
fn lower_priority(_cmd: &mut Command) {}

pub fn ffmpeg_warning() -> Option<String> {
    let path = find_ffmpeg();
    let mut cmd = Command::new(path);
    cmd.args(["-hide_banner", "-encoders"]).stdin(Stdio::null()).stderr(Stdio::null());
    hide_window(&mut cmd);
    let out = match cmd.output() {
        Ok(o) => String::from_utf8_lossy(&o.stdout).to_string(),
        Err(_) => {
            return Some(if cfg!(windows) {
                "ffmpeg.exe not found. Put ffmpeg.exe (with libx264) in data/cache/download/ or next to the program.".into()
            } else {
                "ffmpeg not found. H.264 mode will not work. Install it with: sudo apt install ffmpeg".into()
            })
        }
    };
    if !out.contains("libx264") {
        return Some("This ffmpeg has no libx264 encoder. H.264 mode will not work. Install a build with libx264 (Ubuntu: sudo apt install ffmpeg).".into());
    }
    None
}

// ---- Chọn bộ mã hoá: h264_nvenc (card NVIDIA) hoặc libx264 (CPU) ----------------------------------------------------
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Enc {
    X264,
    Nvenc,
}

impl Enc {
    pub fn name(self) -> &'static str {
        match self {
            Enc::X264 => "libx264",
            Enc::Nvenc => "h264_nvenc",
        }
    }
}

static ENC: Mutex<Option<Enc>> = Mutex::new(None);

/// Tham số riêng của từng bộ mã hoá (dùng chung cho phiên thật và cho bước dò NVENC).
pub fn encoder_args(enc: Enc) -> Vec<String> {
    let s = settings();
    let (kbps, gop) = (s.bitrate_kbps, s.gop);
    let v: Vec<String> = match enc {
        // NVENC: CBR, không B-frame, độ trễ thấp, IDR đúng chu kỳ GOP (tương đương tham số x264)
        Enc::Nvenc => [
            "-c:v", "h264_nvenc", "-preset", &s.nvenc_preset, "-tune", &s.nvenc_tune, "-profile:v", &s.nvenc_profile, "-rc", "cbr",
            "-b:v", &format!("{kbps}k"), "-maxrate", &format!("{kbps}k"), "-bufsize", &format!("{}k", kbps / 10),
            "-g", &gop.to_string(), "-bf", "0", "-zerolatency", "1", "-delay", "0", "-forced-idr", "1", "-no-scenecut", "1",
        ]
        .iter()
        .map(|x| x.to_string())
        .collect(),
        Enc::X264 => [
            "-c:v", "libx264", "-preset", &s.preset, "-tune", &s.tune,
            "-b:v", &format!("{kbps}k"), "-maxrate", &format!("{kbps}k"), "-bufsize", &format!("{}k", kbps / 10),
            "-g", &gop.to_string(), "-x264-params", &format!("keyint={gop}:min-keyint={gop}:scenecut=0"),
        ]
        .iter()
        .map(|x| x.to_string())
        .chain(crate::convert::ffmpeg_threads().into_iter().flat_map(|n| ["-threads".to_string(), n.to_string()]))
        .collect(),
    };
    v
}

pub fn build_args(rtp_port: u16, width: usize, height: usize) -> Vec<String> {
    let s = settings();
    let mut a: Vec<String> = Vec::new();
    let mut add = |items: &[&str]| a.extend(items.iter().map(|x| x.to_string()));
    add(&["-hide_banner", "-loglevel", "warning", "-fflags", "nobuffer", "-flags", "low_delay"]);
    add(&["-f", "rawvideo", "-pix_fmt", "yuv420p", "-video_size", &format!("{width}x{height}")]);
    add(&["-framerate", &s.fps.to_string(), "-i", "pipe:0"]);
    a.extend(encoder_args(current_encoder()));
    let mut add = |items: &[&str]| a.extend(items.iter().map(|x| x.to_string()));
    add(&["-pix_fmt", "yuv420p", "-bsf:v", "dump_extra=freq=keyframe", "-muxdelay", "0", "-flush_packets", "1"]);
    add(&["-f", "rtp", &format!("rtp://127.0.0.1:{rtp_port}?pkt_size={}", s.rtp_pkt_size)]);
    a
}

fn tail_lines(text: &str, n: usize) -> String {
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    if lines.is_empty() {
        "no details from ffmpeg".into()
    } else {
        lines[lines.len().saturating_sub(n)..].join(" | ")
    }
}

/// Chạy thử ffmpeg với h264_nvenc và đúng tham số sẽ dùng.
fn probe_nvenc() -> Result<(), String> {
    let exe = find_ffmpeg();
    let mut cmd = Command::new(&exe);
    cmd.args(["-hide_banner", "-encoders"]).stdin(Stdio::null()).stderr(Stdio::null());
    hide_window(&mut cmd);
    let list = cmd.output().map_err(|e| format!("cannot run ffmpeg: {e}"))?;
    if !String::from_utf8_lossy(&list.stdout).contains("h264_nvenc") {
        return Err("this ffmpeg build has no h264_nvenc encoder".into());
    }
    const W: usize = 640;
    const H: usize = 360;
    let mut args: Vec<String> = ["-hide_banner", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "yuv420p", "-video_size", "640x360", "-framerate", "30", "-i", "pipe:0"]
        .iter()
        .map(|x| x.to_string())
        .collect();
    args.extend(encoder_args(Enc::Nvenc));
    args.extend(["-frames:v", "8", "-f", "null", "-"].iter().map(|x| x.to_string()));
    debug::log(&format!("[h264] probing NVENC: {} {}", exe.display(), args.join(" ")));
    let mut cmd = Command::new(exe);
    cmd.args(&args).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped());
    hide_window(&mut cmd);
    let mut child = cmd.spawn().map_err(|e| format!("cannot run the NVENC test: {e}"))?;
    let mut err_pipe = child.stderr.take();
    let reader = std::thread::spawn(move || {
        let mut t = String::new();
        if let Some(e) = err_pipe.as_mut() {
            let _ = e.read_to_string(&mut t);
        }
        t
    });
    if let Some(mut si) = child.stdin.take() {
        let frame = vec![0u8; W * H * 3 / 2];
        for _ in 0..8 {
            if si.write_all(&frame).is_err() {
                break;
            }
        }
    }
    let end = Instant::now() + Duration::from_secs(20);
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) if Instant::now() < end => std::thread::sleep(Duration::from_millis(50)),
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("NVENC test timed out after 20 seconds".into());
            }
            Err(e) => return Err(e.to_string()),
        }
    };
    let text = reader.join().unwrap_or_default();
    if status.success() {
        Ok(())
    } else {
        Err(tail_lines(&text, 3))
    }
}

fn parse_encoder_mode(s: &str) -> Option<Enc> {
    match s.trim() {
        "x264" | "libx264" | "cpu" => Some(Enc::X264),
        _ => None, // auto / nvenc / giá trị lạ: thử NVENC rồi lùi về x264
    }
}

/// Chọn bộ mã hoá một lần và ghi log rõ ràng.
pub fn init_encoder() -> Enc {
    let mut g = ENC.lock().unwrap();
    if let Some(e) = *g {
        return e;
    }
    let s = settings();
    let enc = if let Some(e) = parse_encoder_mode(&s.encoder_mode) {
        println!("[h264] Encoder: libx264 (CPU), as set by encoder = {} in config.cfg", s.encoder_mode);
        e
    } else {
        match probe_nvenc() {
            Ok(()) => {
                println!("[h264] Encoder: h264_nvenc (NVIDIA GPU), preset {}, tune {}, profile {}", s.nvenc_preset, s.nvenc_tune, s.nvenc_profile);
                Enc::Nvenc
            }
            Err(why) => {
                println!("[h264] h264_nvenc is not usable: {why}");
                println!("[h264] Falling back to libx264 (CPU).");
                Enc::X264
            }
        }
    };
    *g = Some(enc);
    enc
}

/// Bộ mã hoá đang dùng nếu đã chọn xong (không kích hoạt việc dò NVENC).
pub fn encoder_active() -> Option<Enc> {
    *ENC.lock().unwrap_or_else(|e| e.into_inner())
}

/// Đường dẫn ffmpeg đang dùng (có thể tự tải về nếu chưa có).
pub fn ffmpeg_path() -> PathBuf {
    find_ffmpeg()
}

pub fn current_encoder() -> Enc {
    let cur = *ENC.lock().unwrap();
    cur.unwrap_or_else(init_encoder)
}

/// NVENC hỏng giữa chừng: chuyển hẳn sang libx264 cho phiên này và các phiên sau.
fn fall_back_to_x264(tag: &str, why: &str) {
    let mut g = ENC.lock().unwrap();
    if *g == Some(Enc::X264) {
        return;
    }
    *g = Some(Enc::X264);
    println!("{tag} h264_nvenc failed while streaming: {why}");
    println!("{tag} Switching to libx264 (CPU) for this and later sessions. (set encoder = x264 in config.cfg to skip NVENC)");
}

// ---- Ghép gói RTP (H.264, packetization-mode 1) thành access unit -------------------------------------------
#[derive(Default)]
pub struct Depacketizer {
    nals: Vec<Vec<u8>>,
    fu: Option<Vec<u8>>,
    expect: Option<u16>,
    broken: bool,
}

impl Depacketizer {
    pub fn new() -> Self {
        Self::default()
    }

    /// Trả về Some((các NAL, nguyên vẹn?)) khi gặp gói có marker (hết một access unit)
    pub fn feed(&mut self, pkt: &[u8]) -> Option<(Vec<Vec<u8>>, bool)> {
        if pkt.len() < 13 {
            return None;
        }
        let seq = ((pkt[2] as u16) << 8) | pkt[3] as u16;
        if let Some(e) = self.expect {
            if seq != e {
                self.broken = true;
                self.fu = None;
            }
        }
        self.expect = Some(seq.wrapping_add(1));
        let b0 = pkt[0];
        let marker = pkt[1] >> 7;
        let mut off = 12 + 4 * (b0 & 0x0F) as usize;
        if b0 & 0x10 != 0 {
            if pkt.len() < off + 4 {
                return None;
            }
            off += 4 + 4 * (((pkt[off + 2] as usize) << 8) | pkt[off + 3] as usize);
        }
        let mut end = pkt.len();
        if b0 & 0x20 != 0 && end > off {
            end -= pkt[pkt.len() - 1] as usize;
        }
        if off > end {
            return None;
        }
        let payload = &pkt[off..end];
        if !payload.is_empty() {
            let t = payload[0] & 0x1F;
            if (1..=23).contains(&t) {
                self.nals.push(payload.to_vec());
            } else if t == 24 {
                let mut p = 1;
                while p + 2 <= payload.len() {
                    let n = ((payload[p] as usize) << 8) | payload[p + 1] as usize;
                    p += 2;
                    let e = (p + n).min(payload.len());
                    self.nals.push(payload[p..e].to_vec());
                    p += n;
                }
            } else if t == 28 && payload.len() >= 2 {
                let fu = payload[1];
                if fu & 0x80 != 0 {
                    let mut v = vec![(payload[0] & 0xE0) | (fu & 0x1F)];
                    v.extend_from_slice(&payload[2..]);
                    self.fu = Some(v);
                } else if let Some(v) = self.fu.as_mut() {
                    v.extend_from_slice(&payload[2..]);
                }
                if fu & 0x40 != 0 {
                    if let Some(v) = self.fu.take() {
                        self.nals.push(v);
                    }
                }
            }
        }
        if marker != 0 {
            let res = (std::mem::take(&mut self.nals), !self.broken);
            self.fu = None;
            self.broken = false;
            return Some(res);
        }
        None
    }
}

pub fn to_avcc(nals: &[Vec<u8>]) -> Vec<u8> {
    let mut out = Vec::with_capacity(nals.iter().map(|n| n.len() + 4).sum());
    for n in nals.iter().filter(|n| !n.is_empty()) {
        out.extend_from_slice(&(n.len() as u32).to_be_bytes());
        out.extend_from_slice(n);
    }
    out
}

pub fn has_idr(nals: &[Vec<u8>]) -> bool {
    nals.iter().any(|n| !n.is_empty() && (n[0] & 0x1F) == 5)
}

// ---- Hàng đợi gửi đi: giữ độ trễ thấp bằng cách bỏ khung cũ ----------------------------------------------------
struct OutboxInner {
    q: VecDeque<Vec<u8>>,
    need_idr: bool,
    closed: bool,
}

pub struct Outbox {
    inner: Mutex<OutboxInner>,
    cv: Condvar,
    max_queue: usize,
    pub drops: AtomicU64,
}

impl Outbox {
    pub fn new(max_queue: usize) -> Self {
        Outbox {
            inner: Mutex::new(OutboxInner { q: VecDeque::new(), need_idr: true, closed: false }),
            cv: Condvar::new(),
            max_queue,
            drops: AtomicU64::new(0),
        }
    }

    pub fn reset(&self) {
        let mut g = self.inner.lock().unwrap();
        g.q.clear();
        g.need_idr = true;
    }

    pub fn push(&self, nals: &[Vec<u8>], ok: bool) {
        let mut g = self.inner.lock().unwrap();
        if !ok {
            self.drops.fetch_add(1 + g.q.len() as u64, Ordering::Relaxed);
            g.q.clear();
            g.need_idr = true;
            return;
        }
        let idr = has_idr(nals);
        if g.need_idr {
            if !idr {
                self.drops.fetch_add(1, Ordering::Relaxed);
                return;
            }
            g.need_idr = false;
        }
        if g.q.len() >= self.max_queue {
            self.drops.fetch_add(g.q.len() as u64, Ordering::Relaxed);
            g.q.clear();
            if !idr {
                self.drops.fetch_add(1, Ordering::Relaxed);
                g.need_idr = true;
                return;
            }
        }
        g.q.push_back(to_avcc(nals));
        self.cv.notify_one();
    }

    pub fn pop(&self) -> Option<Vec<u8>> {
        let mut g = self.inner.lock().unwrap();
        while g.q.is_empty() && !g.closed {
            g = self.cv.wait(g).unwrap();
        }
        g.q.pop_front()
    }

    pub fn close(&self) {
        self.inner.lock().unwrap().closed = true;
        self.cv.notify_all();
    }
}

// ---- Một phiên: 1 client + 1 tiến trình ffmpeg ----------------------------------------------------------------------
pub trait FrameSource {
    /// Khung I420 mới nhất, None nếu chưa có
    fn get_frame(&mut self) -> Option<&[u8]>;
    /// Some((w, h)) khi app báo đổi độ phân giải
    fn poll_resize(&mut self) -> Option<(usize, usize)>;
}

struct Session {
    stop: AtomicBool,
    paused: AtomicBool,
    client_gone: AtomicBool,
    aus: AtomicU64,
    sent: AtomicU64,
    dp: Mutex<Depacketizer>,
}

fn start_ffmpeg(port: u16, w: usize, h: usize) -> std::io::Result<Child> {
    let mut cmd = Command::new(find_ffmpeg());
    cmd.args(build_args(port, w, h)).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped());
    hide_window(&mut cmd);
    lower_priority(&mut cmd);
    cmd.spawn()
}

fn log_ffmpeg_stderr(tag: &str, stderr: impl Read) {
    let mut shown = 0;
    for line in BufReader::new(stderr).lines().map_while(Result::ok) {
        if shown < 15 {
            println!("{tag} ffmpeg: {}", line.trim_end());
            shown += 1;
        }
    }
}

pub fn run_session(conn: TcpStream, source: &mut dyn FrameSource, width: usize, height: usize, tag: &str) {
    let cfg = settings();
    let stats = stats();
    let udp: UdpSocket = match net::udp_loopback(4 * 1024 * 1024) {
        Ok(u) => u,
        Err(e) => {
            println!("{tag} cannot open UDP socket: {e}");
            return;
        }
    };
    let _ = udp.set_read_timeout(Some(Duration::from_millis(100)));
    let _ = conn.set_read_timeout(Some(Duration::from_secs(5)));
    let port = udp.local_addr().map(|a| a.port()).unwrap_or(0);
    debug::log(&format!("{tag} ffmpeg in use: {}", find_ffmpeg().display()));

    let mut proc = match start_ffmpeg(port, width, height) {
        Ok(p) => p,
        Err(e) => {
            println!("{tag} cannot run ffmpeg ({e}). Put ffmpeg.exe in data/cache/download/ (or next to the program) or in PATH.");
            return;
        }
    };
    let out = Outbox::new(cfg.max_queue);
    let st = Session {
        stop: AtomicBool::new(false),
        paused: AtomicBool::new(false),
        client_gone: AtomicBool::new(false),
        aus: AtomicU64::new(0),
        sent: AtomicU64::new(0),
        dp: Mutex::new(Depacketizer::new()),
    };

    std::thread::scope(|scope| {
        if let Some(e) = proc.stderr.take() {
            scope.spawn(move || log_ffmpeg_stderr(tag, e));
        }
        // nhận lệnh từ app: 0x50 = tắt màn hình (tạm dừng), 0x52 = bật lại
        scope.spawn(|| {
            let mut rd = &conn;
            let mut buf = [0u8; 1024];
            while !st.stop.load(Ordering::Relaxed) {
                match rd.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        for &b in &buf[..n] {
                            if b == 0x50 {
                                if !st.paused.swap(true, Ordering::SeqCst) {
                                    out.reset();
                                    println!("{tag} Client screen off -> pausing video");
                                }
                            } else if b == 0x52 && st.paused.swap(false, Ordering::SeqCst) {
                                out.reset();
                                println!("{tag} Client screen on -> resuming video");
                            }
                        }
                    }
                    Err(e) if net::is_timeout(&e) => continue,
                    Err(_) => break,
                }
            }
            st.client_gone.store(true, Ordering::SeqCst);
            st.stop.store(true, Ordering::SeqCst);
            out.close();
        });
        // RTP -> access unit
        scope.spawn(|| {
            let mut buf = vec![0u8; 65535];
            while !st.stop.load(Ordering::Relaxed) {
                match udp.recv_from(&mut buf) {
                    Ok((n, _)) => {
                        let res = st.dp.lock().unwrap().feed(&buf[..n]);
                        if let Some((nals, ok)) = res {
                            st.aus.fetch_add(1, Ordering::Relaxed);
                            out.push(&nals, ok);
                        }
                    }
                    Err(e) if net::is_timeout(&e) => continue,
                    Err(_) => break,
                }
            }
        });
        // gửi cho thiết bị
        scope.spawn(|| {
            let mut wr = &conn;
            let mut pkt: Vec<u8> = Vec::new();
            while let Some(data) = out.pop() {
                pkt.clear();
                pkt.extend_from_slice(&(data.len() as u32).to_le_bytes());
                pkt.extend_from_slice(&data);
                let t0 = Instant::now();
                if wr.write_all(&pkt).is_err() {
                    st.client_gone.store(true, Ordering::SeqCst);
                    st.stop.store(true, Ordering::SeqCst);
                    return;
                }
                stats.add("tcp_send", t0.elapsed());
                st.sent.fetch_add(data.len() as u64, Ordering::Relaxed);
            }
        });
        if cfg.print_stats {
            scope.spawn(|| {
                let (mut last_aus, mut last_sent, mut last_drops) = (0u64, 0u64, 0u64);
                while !st.stop.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_secs(1));
                    let t = stats.take();
                    let (aus, sent, drops) =
                        (st.aus.load(Ordering::Relaxed), st.sent.load(Ordering::Relaxed), out.drops.load(Ordering::Relaxed));
                    let mut parts = Vec::new();
                    for k in ["capture", "prep", "pipe_write", "tcp_send"] {
                        if let Some(&(sum, n)) = t.get(k) {
                            if n > 0 {
                                parts.push(format!("{k} {:.1}ms", sum / n as f64 * 1000.0));
                            }
                        }
                    }
                    debug::log(&format!(
                        "{tag} fed={}/s  encoded={}/s  sent={}KB/s  drops={}  | {}",
                        t.get("pipe_write").map(|x| x.1).unwrap_or(0),
                        aus - last_aus,
                        (sent - last_sent) / 1024,
                        drops - last_drops,
                        parts.join("  ")
                    ));
                    last_aus = aus;
                    last_sent = sent;
                    last_drops = drops;
                }
            });
        }

        // vòng chính: đưa khung vào ffmpeg theo nhịp FPS
        let mut stdin = proc.stdin.take();
        let interval = Duration::from_secs_f64(1.0 / cfg.fps.max(1) as f64);
        let mut next_t = Instant::now();
        let mut last_poll = Instant::now() - Duration::from_secs(1);
        let mut cur_size = (width, height);
        let mut first_write: Option<Instant> = None;
        const NVENC_NO_VIDEO_TIMEOUT: Duration = Duration::from_secs(6);
        // tắt ffmpeg hiện tại và mở lại với kích thước (w, h); false nếu không mở được
        macro_rules! respawn {
            ($w:expr, $h:expr) => {{
                drop(stdin.take());
                let _ = proc.kill();
                let _ = proc.wait();
                *st.dp.lock().unwrap() = Depacketizer::new();
                out.reset();
                match start_ffmpeg(port, $w, $h) {
                    Ok(mut p) => {
                        stdin = p.stdin.take();
                        if let Some(e) = p.stderr.take() {
                            scope.spawn(move || log_ffmpeg_stderr(tag, e));
                        }
                        proc = p;
                        true
                    }
                    Err(e) => {
                        println!("{tag} cannot restart ffmpeg: {e}");
                        false
                    }
                }
            }};
        }
        'main: while !st.stop.load(Ordering::Relaxed) {
            if last_poll.elapsed() > Duration::from_millis(200) {
                last_poll = Instant::now();
                if let Some((w, h)) = source.poll_resize() {
                    // khởi động lại bộ mã hoá với kích thước mới (giữ nguyên kết nối)
                    cur_size = (w, h);
                    if respawn!(w, h) {
                        println!("{tag} Frame size changed -> {w}x{h} (connection kept)");
                    } else {
                        break 'main;
                    }
                    first_write = None;
                    next_t = Instant::now();
                }
            }
            if st.paused.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(50));
                next_t = Instant::now();
                continue;
            }
            // NVENC đang chạy nhưng sau 6 giây vẫn chưa ra được hình nào -> lùi về libx264
            if let Some(t) = first_write {
                if current_encoder() == Enc::Nvenc && st.aus.load(Ordering::Relaxed) == 0 && t.elapsed() > NVENC_NO_VIDEO_TIMEOUT {
                    fall_back_to_x264(tag, "no video produced within 6 seconds");
                    if !respawn!(cur_size.0, cur_size.1) {
                        break 'main;
                    }
                    println!("{tag} Restarted the encoder with libx264 (connection kept)");
                    first_write = None;
                    next_t = Instant::now();
                    continue;
                }
            }
            let frame = match source.get_frame() {
                Some(f) => f,
                None => {
                    std::thread::sleep(Duration::from_millis(2));
                    continue;
                }
            };
            let t1 = Instant::now();
            first_write.get_or_insert(t1);
            let wrote = match stdin.as_mut() {
                Some(w) => w.write_all(frame).is_ok(),
                None => false,
            };
            if !wrote {
                // ffmpeg (NVENC) chết trước khi ra được hình nào -> lùi về libx264 và mở lại
                if current_encoder() == Enc::Nvenc && st.aus.load(Ordering::Relaxed) == 0 && !st.stop.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(300)); // để các dòng lỗi của ffmpeg kịp in ra phía trên
                    fall_back_to_x264(tag, "ffmpeg stopped before producing any video (see the ffmpeg lines above)");
                    if respawn!(cur_size.0, cur_size.1) {
                        println!("{tag} Restarted the encoder with libx264 (connection kept)");
                        first_write = None;
                        next_t = Instant::now();
                        continue;
                    }
                }
                break 'main;
            }
            stats.add("pipe_write", t1.elapsed());
            next_t += interval;
            let now = Instant::now();
            if next_t > now {
                std::thread::sleep(next_t - now);
            } else {
                next_t = Instant::now();
            }
        }

        // dọn dẹp
        st.stop.store(true, Ordering::SeqCst);
        out.close();
        drop(stdin.take());
        let _ = proc.kill();
        let _ = proc.wait();
        let _ = conn.shutdown(Shutdown::Both);
    });
    let _ = (st.client_gone.load(Ordering::SeqCst), st.aus.load(Ordering::SeqCst));
}

// ---- Nguồn khung: chụp màn hình -> co ảnh -> vẽ chuột -> I420 ----------------------------------------------------------
struct ScreenSource {
    camera: Camera,
    dims: (usize, usize),
    cursor_rect: Option<crate::monitors::DispRect>,
    seen_ver: u64,
    scaled: Vec<u8>,
    i420: Vec<u8>,
    last_key: Option<(u64, Option<(i32, i32)>, (usize, usize))>,
}

impl FrameSource for ScreenSource {
    fn get_frame(&mut self) -> Option<&[u8]> {
        let mc = ms::settings();
        let t0 = Instant::now();
        let shot = self.camera.latest()?;
        stats().add("capture", t0.elapsed());
        if !shot.valid() {
            return None;
        }
        let pos = self.cursor_rect.and_then(|_| platform::get_cursor_pos());
        let key = (shot.seq, pos, self.dims);
        if self.last_key == Some(key) {
            return Some(&self.i420); // màn hình và chuột không đổi: gửi lại khung trước
        }
        let t1 = Instant::now();
        convert::scale_area(&shot.img(), self.dims.0, self.dims.1, &mut self.scaled);
        if let (Some(rect), Some((px, py))) = (self.cursor_rect, pos) {
            convert::draw_cursor(&mut self.scaled, self.dims.0, self.dims.1, rect, px, py, mc.cursor_scale);
        }
        convert::bgra_to_i420(&self.scaled, self.dims.0, self.dims.1, &mut self.i420);
        stats().add("prep", t1.elapsed());
        self.last_key = Some(key);
        Some(&self.i420)
    }

    fn poll_resize(&mut self) -> Option<(usize, usize)> {
        let v = streamcfg::version();
        if v == self.seen_ver {
            return None;
        }
        self.seen_ver = v;
        let fps = settings().fps;
        let mc = ms::settings();
        // đóng camera cũ rồi mở lại (độ phân giải màn hình PC có thể vừa đổi)
        self.camera = ms::open_camera(fps);
        self.dims = streamcfg::get_size();
        if mc.show_cursor {
            self.cursor_rect = platform::get_display_rect(platform::output_idx());
        }
        self.last_key = None;
        Some(self.dims)
    }
}

fn handle_client(conn: TcpStream) {
    let cfg = settings();
    let mc = ms::settings();
    net::tune(&conn, false, Some(cfg.send_buffer));
    let camera = ms::open_camera(cfg.fps);
    let (width, height) = streamcfg::get_size();
    println!("[h264] Sending frames at {width}x{height}");
    let mut src = ScreenSource {
        camera,
        dims: (width, height),
        cursor_rect: if mc.show_cursor { platform::get_display_rect(platform::output_idx()) } else { None },
        seen_ver: streamcfg::version(),
        scaled: Vec::new(),
        i420: Vec::new(),
        last_key: None,
    };
    run_session(conn, &mut src, width, height, "[h264]");
}

pub fn run_h264_server() {
    init_encoder();
    crate::winpower::init_process("[h264]");
    platform::enable_dpi_awareness();
    let cfg = settings();
    let listener = match net::listen(cfg.port, 1) {
        Ok(l) => l,
        Err(e) => {
            println!("[h264] cannot listen on {}: {e}", cfg.port);
            return;
        }
    };
    let (w0, h0) = streamcfg::get_size();
    println!(
        "[h264] Listening on TCP {}  (default {w0}x{h0} @ {}fps, {} kbps; actual size follows what the app reports)",
        cfg.port, cfg.fps, cfg.bitrate_kbps
    );
    loop {
        match listener.accept() {
            Ok((conn, addr)) => {
                if !crate::security::allow(&conn, "[h264]") {
                    continue;
                }
                println!("[h264] Client connected: {addr}");
                handle_client(conn);
                println!("[h264] Client disconnected");
            }
            Err(e) => {
                println!("[h264] error: {e}");
                std::thread::sleep(Duration::from_secs(1));
            }
        }
        println!("[h264] Waiting for client...");
    }
}

#[cfg(test)]
mod tests {
    /// Cần ffmpeg thật: `REAL_FFMPEG=/đường/dẫn/ffmpeg cargo test -- --ignored nvenc_runtime_fallback`.
    /// Dùng ffmpeg "giả": dò NVENC qua, nhưng phiên thật với h264_nvenc thì chết ngay -> phải tự sang libx264 và vẫn ra hình.
    #[test]
    #[ignore]
    fn nvenc_runtime_fallback() {
        use std::io::Read;
        use std::net::{TcpListener, TcpStream};
        let real = std::env::var("REAL_FFMPEG").expect("set REAL_FFMPEG");
        let dir = std::env::temp_dir().join("devicesextend-fallback-test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let fake = dir.join("fakeff.sh");
        std::fs::write(
            &fake,
            format!(
                "#!/bin/bash\ncase \" $* \" in\n  *\" -encoders \"*) echo \" V....D h264_nvenc  NVIDIA NVENC\"; exit 0;;\n  *\" -frames:v \"*) exit 0;;\n  *h264_nvenc*) echo \"[h264_nvenc @ 0x1] Cannot load nvcuda.dll\" >&2; exit 1;;\nesac\nexec {real} \"$@\"\n"
            ),
        )
        .unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        let cfg = dir.join("t.cfg");
        std::fs::write(&cfg, format!("[h264_server]\nffmpeg_path = {}\nencoder = auto\n", fake.display())).unwrap();
        std::env::set_var("DEVICESEXTEND_CONFIG", &cfg);

        assert_eq!(init_encoder(), Enc::Nvenc); // dò giả: qua

        struct Src(Vec<u8>);
        impl FrameSource for Src {
            fn get_frame(&mut self) -> Option<&[u8]> {
                Some(&self.0)
            }
            fn poll_resize(&mut self) -> Option<(usize, usize)> {
                None
            }
        }
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let client = TcpStream::connect(addr).unwrap();
        let (server_side, _) = listener.accept().unwrap();
        let th = std::thread::spawn(move || {
            let mut src = Src(vec![0u8; 320 * 240 * 3 / 2]);
            run_session(server_side, &mut src, 320, 240, "[h264]");
        });
        let mut rd = client.try_clone().unwrap();
        rd.set_read_timeout(Some(Duration::from_millis(200))).unwrap();
        let end = Instant::now() + Duration::from_secs(5);
        let (mut got, mut buf) = (0usize, vec![0u8; 65536]);
        while Instant::now() < end {
            if let Ok(n) = rd.read(&mut buf) {
                got += n;
            }
        }
        let _ = client.shutdown(std::net::Shutdown::Both);
        th.join().unwrap();
        assert!(got > 0, "no video after fallback");
        assert_eq!(current_encoder(), Enc::X264);
    }

    #[test]
    fn encoder_arg_sets() {
        let n = encoder_args(Enc::Nvenc);
        assert!(n.windows(2).any(|w| w == ["-c:v", "h264_nvenc"]) && n.contains(&"p1".to_string()) && n.contains(&"-bf".to_string()));
        let x = encoder_args(Enc::X264);
        assert!(x.windows(2).any(|w| w == ["-c:v", "libx264"]) && x.iter().any(|a| a.starts_with("keyint=")));
        assert_eq!(parse_encoder_mode("x264"), Some(Enc::X264));
        assert_eq!(parse_encoder_mode("CPU ".to_lowercase().as_str()), Some(Enc::X264));
        assert_eq!(parse_encoder_mode("auto"), None);
        assert_eq!(parse_encoder_mode("nvenc"), None);
    }

    #[test]
    fn tail_of_stderr() {
        assert_eq!(tail_lines("a\n\n b \nc\nd\n", 3), "b | c | d");
        assert_eq!(tail_lines("", 3), "no details from ffmpeg");
    }

    use super::*;

    fn rtp(seq: u16, marker: bool, payload: &[u8]) -> Vec<u8> {
        let mut p = vec![0x80, if marker { 0xE0 } else { 0x60 }, (seq >> 8) as u8, seq as u8];
        p.extend_from_slice(&[0; 8]);
        p.extend_from_slice(payload);
        p
    }

    #[test]
    fn single_nal_and_stap_a() {
        let mut d = Depacketizer::new();
        assert!(d.feed(&rtp(1, false, &[0x67, 1, 2])).is_none()); // SPS
        // STAP-A với 2 NAL: [24][len=2][0x68,9][len=3][0x65,7,7]
        let stap = [24, 0, 2, 0x68, 9, 0, 3, 0x65, 7, 7];
        let (nals, ok) = d.feed(&rtp(2, true, &stap)).unwrap();
        assert!(ok);
        assert_eq!(nals, vec![vec![0x67, 1, 2], vec![0x68, 9], vec![0x65, 7, 7]]);
        assert!(has_idr(&nals));
        assert_eq!(to_avcc(&nals[1..2]), vec![0, 0, 0, 2, 0x68, 9]);
    }

    #[test]
    fn fu_a_reassembly_and_gap() {
        let mut d = Depacketizer::new();
        // NAL type 5, NRI 3 => header 0x65; FU indicator = 0x60 | 28 = 0x7C
        assert!(d.feed(&rtp(10, false, &[0x7C, 0x85, 1, 2])).is_none()); // start
        assert!(d.feed(&rtp(11, false, &[0x7C, 0x05, 3])).is_none());
        let (nals, ok) = d.feed(&rtp(12, true, &[0x7C, 0x45, 4])).unwrap(); // end
        assert!(ok);
        assert_eq!(nals, vec![vec![0x65, 1, 2, 3, 4]]);
        // mất gói -> không nguyên vẹn
        assert!(d.feed(&rtp(13, false, &[0x7C, 0x85, 1])).is_none());
        let (nals, ok) = d.feed(&rtp(15, true, &[0x7C, 0x45, 2])).unwrap();
        assert!(!ok);
        assert!(nals.is_empty());
        // sau đó phục hồi
        let (_, ok) = d.feed(&rtp(16, true, &[0x41, 1])).unwrap();
        assert!(ok);
    }

    #[test]
    fn seq_wraps_and_short_packets_ignored() {
        let mut d = Depacketizer::new();
        assert!(d.feed(&[1, 2, 3]).is_none());
        d.feed(&rtp(65535, false, &[0x41, 1]));
        let (_, ok) = d.feed(&rtp(0, true, &[0x41, 2])).unwrap();
        assert!(ok);
    }

    #[test]
    fn outbox_waits_for_idr_and_drops_when_full() {
        let o = Outbox::new(2);
        o.push(&[vec![0x41, 1]], true); // P-frame trước IDR: bỏ
        assert_eq!(o.drops.load(Ordering::Relaxed), 1);
        o.push(&[vec![0x65, 1]], true);
        o.push(&[vec![0x41, 2]], true);
        o.push(&[vec![0x41, 3]], true); // đầy: xoá hàng đợi, P-frame -> cần IDR mới
        assert!(o.inner.lock().unwrap().q.is_empty());
        o.push(&[vec![0x41, 4]], true);
        o.push(&[vec![0x65, 5]], true);
        assert_eq!(o.pop().unwrap(), vec![0, 0, 0, 2, 0x65, 5]);
        o.close();
        assert!(o.pop().is_none());
    }
}
