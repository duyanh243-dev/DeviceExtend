//! Chụp màn hình (Python: dxcam trên Windows, mss/X11Camera trên Linux).
//! Một luồng riêng chụp liên tục và giữ khung mới nhất; nơi dùng gọi `latest()` giống `get_latest_frame()`.
use std::io;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

pub struct Shot {
    pub seq: u64,
    pub w: usize,
    pub h: usize,
    pub stride: usize,
    /// BGRA
    pub data: Vec<u8>,
}

impl Shot {
    fn empty() -> Shot {
        Shot { seq: 0, w: 0, h: 0, stride: 0, data: Vec::new() }
    }
    /// Khung có kích thước nhất quán (dữ liệu đủ dài cho w, h, stride). Tránh panic khi màn hình vừa đổi chế độ.
    pub fn valid(&self) -> bool {
        self.w > 0
            && self.h > 0
            && self.stride >= self.w * 4
            && self.data.len() >= self.stride * (self.h - 1) + self.w * 4
    }
    pub fn img(&self) -> crate::convert::Img<'_> {
        crate::convert::Img { data: &self.data, w: self.w, h: self.h, stride: self.stride }
    }
}

struct Shared {
    latest: Mutex<Option<Arc<Shot>>>,
    stop: AtomicBool,
}

pub struct Camera {
    shared: Arc<Shared>,
    join: Option<JoinHandle<()>>,
}

pub struct CameraOpts {
    pub output_idx: usize,
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub fps: u32,
    pub fallback_to_primary: bool,
    pub retry: Duration,
}

impl Camera {
    pub fn open(opts: CameraOpts) -> Camera {
        let shared = Arc::new(Shared { latest: Mutex::new(None), stop: AtomicBool::new(false) });
        let s2 = Arc::clone(&shared);
        let join = std::thread::Builder::new()
            .name("capture".into())
            .spawn(move || capture_loop(s2, opts))
            .expect("spawn capture thread");
        Camera { shared, join: Some(join) }
    }

    /// Khung mới nhất (None nếu chưa chụp được khung nào)
    pub fn latest(&self) -> Option<Arc<Shot>> {
        self.shared.latest.lock().unwrap().clone()
    }
}

impl Drop for Camera {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

/// Tạm dừng mọi việc chụp màn hình (và giải phóng bộ chụp) khi Windows đổi độ phân giải/hướng xoay:
/// chụp DXGI đúng lúc đổi chế độ là nguyên nhân dễ làm sập tiến trình.
static PAUSED: AtomicBool = AtomicBool::new(false);
static ACTIVE: AtomicUsize = AtomicUsize::new(0);

pub fn with_capture_paused<T>(f: impl FnOnce() -> T) -> T {
    PAUSED.store(true, Ordering::SeqCst);
    let end = std::time::Instant::now() + Duration::from_secs(2);
    while ACTIVE.load(Ordering::SeqCst) > 0 && std::time::Instant::now() < end {
        std::thread::sleep(Duration::from_millis(10));
    }
    let r = f();
    PAUSED.store(false, Ordering::SeqCst);
    r
}

fn sleep_checked(shared: &Shared, total: Duration) {
    let end = std::time::Instant::now() + total;
    while !shared.stop.load(Ordering::Relaxed) {
        let now = std::time::Instant::now();
        if now >= end {
            break;
        }
        std::thread::sleep((end - now).min(Duration::from_millis(50)));
    }
}

fn capture_loop(shared: Arc<Shared>, opts: CameraOpts) {
    let mut ring: Vec<Arc<Shot>> = (0..3).map(|_| Arc::new(Shot::empty())).collect();
    let (mut seq, mut idx) = (0u64, 0usize);
    let mut attempt = 0u32;
    while !shared.stop.load(Ordering::Relaxed) {
        if PAUSED.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(20));
            continue;
        }
        attempt += 1;
        let mut grabber = match backend::Grabber::new(&opts, attempt == 1) {
            Ok(g) => g,
            Err(e) => {
                println!("[monitor] Error creating camera: {e}");
                println!("[monitor] Retrying in {} seconds...", opts.retry.as_secs());
                sleep_checked(&shared, opts.retry);
                continue;
            }
        };
        attempt = 0;
        ACTIVE.fetch_add(1, Ordering::SeqCst);
        loop {
            if shared.stop.load(Ordering::Relaxed) || PAUSED.load(Ordering::SeqCst) {
                break;
            }
            // lấy ô trong vòng đệm mà không ai đang giữ (nếu bị giữ thì cấp ô mới)
            if Arc::get_mut(&mut ring[idx]).is_none() {
                ring[idx] = Arc::new(Shot::empty());
            }
            let slot = Arc::get_mut(&mut ring[idx]).unwrap();
            match grabber.grab(&mut slot.data) {
                Ok(Some((w, h, stride))) => {
                    seq += 1;
                    slot.seq = seq;
                    slot.w = w;
                    slot.h = h;
                    slot.stride = stride;
                    *shared.latest.lock().unwrap() = Some(Arc::clone(&ring[idx]));
                    idx = (idx + 1) % ring.len();
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(1)),
                Err(e) => {
                    println!("[monitor] capture error, reopening: {e}");
                    break;
                }
            }
        }
        drop(grabber); // giải phóng DXGI trước khi báo "đã dừng"
        ACTIVE.fetch_sub(1, Ordering::SeqCst);
        if !shared.stop.load(Ordering::Relaxed) && !PAUSED.load(Ordering::SeqCst) {
            sleep_checked(&shared, Duration::from_millis(500));
        }
    }
}

// ---- Linux: X11 GetImage ------------------------------------------------------------------------------
#[cfg(target_os = "linux")]
mod backend {
    use super::*;
    pub struct Grabber(crate::linux_common::X11Grabber);
    impl Grabber {
        pub fn new(opts: &CameraOpts, _first: bool) -> io::Result<Grabber> {
            crate::linux_common::X11Grabber::new(opts.output_idx, opts.fps).map(Grabber)
        }
        pub fn grab(&mut self, out: &mut Vec<u8>) -> io::Result<Option<(usize, usize, usize)>> {
            self.0.grab(out)
        }
    }
}

// ---- Windows / macOS: crate scrap (DXGI Desktop Duplication / CoreGraphics) ---------------------------
#[cfg(not(target_os = "linux"))]
mod backend {
    use super::*;
    pub struct Grabber {
        cap: scrap::Capturer,
        /// kích thước điểm ảnh của dữ liệu scrap trả về (theo chiều gốc của màn hình)
        nw: usize,
        nh: usize,
        /// chiều cao mà scrap báo (scrap tính độ dài bộ đệm theo số này, có thể lớn hơn vùng nhớ thật khi màn hình xoay)
        sh: usize,
        rot: u32,
        tmp: Vec<u8>,
        logged: bool,
    }

    /// DXGI luôn trả ảnh theo chiều "gốc" của màn hình, nên khi Windows xoay dọc màn hình thì phải xoay lại.
    /// Trả về (độ xoay theo chiều kim đồng hồ, rộng gốc, cao gốc).
    /// capture_rotation trong [monitor_server]: auto | 0 | 90 | 180 | 270. `0` = coi như scrap đã tự xoay.
    fn plan(output_idx: usize, label_w: usize, label_h: usize) -> (u32, usize, usize) {
        let mode = crate::config::get().str("monitor_server", "capture_rotation", "auto").to_lowercase();
        // kích thước màn hình theo Windows (đã xoay) và hướng xoay hiện tại
        #[allow(unused_mut)]
        let (mut lw, mut lh, mut orient) = (label_w, label_h, 0u32);
        #[cfg(windows)]
        {
            if let Some((l, t, r, b)) = crate::winapi::display_rect(output_idx) {
                lw = (r - l) as usize;
                lh = (b - t) as usize;
            }
            orient = crate::winapi::orientation(output_idx).unwrap_or(0);
        }
        let _ = output_idx;
        let rot = match mode.trim() {
            "0" => 0,
            "90" => 90,
            "180" => 180,
            "270" => 270,
            _ => match orient {
                1 => 90,
                2 => 180,
                3 => 270,
                _ => 0,
            },
        };
        let (nw, nh) = if rot == 90 || rot == 270 { (lh, lw) } else { (lw, lh) };
        (rot, nw, nh)
    }

    impl Grabber {
        pub fn new(opts: &CameraOpts, first: bool) -> io::Result<Grabber> {
            let mut displays = scrap::Display::all()?;
            let n = displays.len();
            if n == 0 {
                return Err(io::Error::new(io::ErrorKind::NotFound, "no display found"));
            }
            let i = if opts.output_idx < n {
                opts.output_idx
            } else {
                if first {
                    println!("[monitor] Screen number {} not found ({} screen(s) visible).", opts.output_idx, n);
                    println!("[monitor] Enable the extended/virtual screen (Win+P -> Extend) or change output_idx.");
                }
                if !opts.fallback_to_primary {
                    if first {
                        println!("{}", crate::output::ERR_NO_DISPLAY);
                    }
                    return Err(io::Error::new(io::ErrorKind::NotFound, "screen not found"));
                }
                println!("[monitor] WARNING: capturing the PRIMARY SCREEN (output 0) instead of screen number {}.", opts.output_idx);
                0
            };
            let d = displays.swap_remove(i);
            let (w, h) = (d.width(), d.height());
            let cap = scrap::Capturer::new(d)?;
            let (rot, nw, nh) = plan(opts.output_idx, w, h);
            println!("[monitor] Capturing screen {i}: scrap reports {w}x{h}, raw frame {nw}x{nh}, rotating {rot} degrees");
            Ok(Grabber { cap, nw, nh, sh: h, rot, tmp: Vec::new(), logged: false })
        }

        pub fn grab(&mut self, out: &mut Vec<u8>) -> io::Result<Option<(usize, usize, usize)>> {
            let (w, h) = (self.nw, self.nh);
            match self.cap.frame() {
                Ok(f) => {
                    let all: &[u8] = &f;
                    let len = all.len();
                    // KHÔNG đọc cả `len` byte: khi màn hình xoay, scrap có thể báo độ dài lớn hơn vùng nhớ DXGI thật,
                    // đọc quá sẽ gây access violation. Chỉ đọc đúng h hàng, với pitch suy từ chiều cao scrap báo.
                    let s1 = if self.sh > 0 { len / self.sh } else { 0 };
                    let s2 = if h > 0 { len / h } else { 0 };
                    let stride = if s1 >= w * 4 && s1 * h <= len {
                        s1
                    } else if s2 >= w * 4 {
                        s2
                    } else {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidData,
                            format!("frame of {len} bytes does not fit {w}x{h}"),
                        ));
                    };
                    if !self.logged {
                        self.logged = true;
                        println!("[monitor] first frame: {len} bytes, pitch {stride}, reading {h} rows of {w} px");
                    }
                    let data: &[u8] = &all[..stride * h];
                    if self.rot == 0 {
                        out.clear();
                        out.extend_from_slice(data);
                        return Ok(Some((w, h, stride)));
                    }
                    self.tmp.clear();
                    self.tmp.extend_from_slice(data);
                    let img = crate::convert::Img { data: &self.tmp, w, h, stride };
                    let (nw, nh) = crate::convert::rotate_bgra(&img, self.rot, out);
                    Ok(Some((nw, nh, nw * 4)))
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => Ok(None),
                Err(e) => Err(e),
            }
        }
    }
}
