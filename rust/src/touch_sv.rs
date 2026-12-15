//! tools/touch_sv.py - cảm ứng đa điểm qua Windows Touch Injection (TCP 1216, tối đa 10 ngón).
//! Lệnh mỗi dòng: T,n,id,state,x,y,...  (state 0 = chạm, 1 = di chuyển, 2 = nhấc)
use std::io::Read;
use std::net::TcpStream;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::monitors::DispRect;
use crate::protocol::{self, Contact, TouchState};
use crate::winapi as w;
use crate::{debug, net, platform};

const PT_TOUCH: u32 = 2;
const POINTER_FLAG_INRANGE: u32 = 0x0000_0002;
const POINTER_FLAG_INCONTACT: u32 = 0x0000_0004;
const POINTER_FLAG_DOWN: u32 = 0x0001_0000;
const POINTER_FLAG_UPDATE: u32 = 0x0002_0000;
const POINTER_FLAG_UP: u32 = 0x0004_0000;
const ERROR_INVALID_PARAMETER: u32 = 87;
const ERROR_TIMEOUT: u32 = 1460;
const TOUCH_FEEDBACK_DEFAULT: u32 = 0x1;

const FLAGS_DOWN: u32 = POINTER_FLAG_DOWN | POINTER_FLAG_INRANGE | POINTER_FLAG_INCONTACT;
const FLAGS_UPDATE: u32 = POINTER_FLAG_UPDATE | POINTER_FLAG_INRANGE | POINTER_FLAG_INCONTACT;
const FLAGS_UP: u32 = POINTER_FLAG_UP;

struct Settings {
    port: u16,
    remote_w: i32,
    remote_h: i32,
    max_touches: usize,
    keepalive: Duration,
}

fn settings() -> &'static Settings {
    static S: OnceLock<Settings> = OnceLock::new();
    S.get_or_init(|| {
        let c = crate::config::get();
        let sec = "touch_sv";
        Settings {
            port: c.num(sec, "touch_port", 1216u16),
            remote_w: c.num(sec, "remote_w", 1920i32),
            remote_h: c.num(sec, "remote_h", 1080i32),
            max_touches: c.num(sec, "max_touches", 10usize),
            keepalive: Duration::from_secs_f64(c.num(sec, "keepalive_interval", 0.08f64)),
        }
    })
}

fn make_contact(pid: u32, flags: u32, px: i32, py: i32) -> w::PointerTouchInfo {
    let mut t: w::PointerTouchInfo = unsafe { std::mem::zeroed() };
    t.pointer_info.pointer_type = PT_TOUCH;
    t.pointer_info.pointer_id = pid;
    t.pointer_info.pointer_flags = flags;
    t.pointer_info.pt_pixel_location = w::Point { x: px, y: py };
    t.touch_mask = 0x1 | 0x2 | 0x4; // CONTACTAREA | ORIENTATION | PRESSURE
    t.rc_contact = w::Rect { left: px - 2, top: py - 2, right: px + 2, bottom: py + 2 };
    t.orientation = 90;
    t.pressure = 1024;
    t
}

struct State {
    /// giữ thứ tự chạm như dict của Python: (id, x, y)
    active: Vec<(u32, i32, i32)>,
    last_report: Option<Instant>,
    last_inject: Instant,
}

pub struct Injector {
    st: Mutex<State>,
}

impl Injector {
    fn new() -> Injector {
        Injector { st: Mutex::new(State { active: Vec::new(), last_report: None, last_inject: Instant::now() }) }
    }

    fn init(&self) -> bool {
        let ok = unsafe { w::InitializeTouchInjection(settings().max_touches as u32, TOUCH_FEEDBACK_DEFAULT) } != 0;
        if !ok {
            println!(
                "[touch] InitializeTouchInjection failed (code {}). Requires Windows 8 or later, a real login session (not a service), and the same privileges as the window being controlled.",
                unsafe { w::GetLastError() }
            );
        }
        ok
    }

    /// `contacts`: (id, trạng thái, x, y) đã đổi sang điểm ảnh
    fn inject(&self, contacts: &[(u32, TouchState, i32, i32)]) -> bool {
        let mut st = self.st.lock().unwrap();
        let (mut downs, mut lifts): (Vec<u32>, Vec<u32>) = (Vec::new(), Vec::new());
        let mut changed = false;
        for &(pid, state, px, py) in contacts {
            let pos = st.active.iter().position(|a| a.0 == pid);
            if state == TouchState::Up {
                if let Some(i) = pos {
                    changed = changed || (st.active[i].1, st.active[i].2) != (px, py);
                    st.active[i] = (pid, px, py);
                    lifts.push(pid);
                }
            } else {
                changed = true;
                match pos {
                    Some(i) => st.active[i] = (pid, px, py),
                    None => {
                        downs.push(pid);
                        st.active.push((pid, px, py));
                    }
                }
            }
        }
        let mut ok = true;
        if changed {
            let batch: Vec<_> = st
                .active
                .iter()
                .map(|&(pid, x, y)| make_contact(pid, if downs.contains(&pid) { FLAGS_DOWN } else { FLAGS_UPDATE }, x, y))
                .collect();
            ok = Self::send(&mut st, &batch, false);
        }
        if !lifts.is_empty() && !st.active.is_empty() {
            let frame: Vec<_> = st
                .active
                .iter()
                .map(|&(pid, x, y)| make_contact(pid, if lifts.contains(&pid) { FLAGS_UP } else { FLAGS_UPDATE }, x, y))
                .collect();
            st.active.retain(|a| !lifts.contains(&a.0));
            let r = Self::send(&mut st, &frame, true);
            ok = r && ok;
        }
        ok
    }

    fn send(st: &mut State, batch: &[w::PointerTouchInfo], releasing: bool) -> bool {
        let ok = unsafe { w::InjectTouchInput(batch.len() as u32, batch.as_ptr()) } != 0;
        st.last_inject = Instant::now();
        if ok {
            return true;
        }
        let err = unsafe { w::GetLastError() };
        let detail: Vec<_> = batch
            .iter()
            .map(|c| {
                let p = &c.pointer_info;
                (p.pointer_id, format!("{:#x}", p.pointer_flags), p.pt_pixel_location.x, p.pt_pixel_location.y)
            })
            .collect();
        let tracked: Vec<u32> = st.active.iter().map(|a| a.0).collect();
        let message = format!("[touch] InjectTouchInput failed (code {err}) contacts(id, flags, x, y)={detail:?} tracked ids={tracked:?}");
        if releasing && err == ERROR_INVALID_PARAMETER {
            debug::log(&format!("{message} (Windows no longer tracks this contact, ignored)"));
            return false;
        }
        if debug::enabled() {
            println!("{message}");
        } else if st.last_report.map_or(true, |t| st.last_inject.duration_since(t) > Duration::from_secs(1)) {
            st.last_report = Some(st.last_inject);
            println!("[touch] InjectTouchInput failed (code {err}). Set debug = True in config.cfg for details.");
        }
        if err == ERROR_INVALID_PARAMETER || err == ERROR_TIMEOUT {
            let ups: Vec<_> = batch.iter().map(|c| make_contact(c.pointer_info.pointer_id, FLAGS_UP, 0, 0)).collect();
            unsafe { w::InjectTouchInput(ups.len() as u32, ups.as_ptr()) };
            st.active.clear();
        }
        false
    }

    /// Windows tự coi ngón tay đang giữ là "mất" nếu lâu không có cập nhật -> gửi lại vị trí định kỳ
    fn keepalive(&self) {
        let mut st = self.st.lock().unwrap();
        if st.active.is_empty() || st.last_inject.elapsed() < settings().keepalive {
            return;
        }
        let batch: Vec<_> = st.active.iter().map(|&(pid, x, y)| make_contact(pid, FLAGS_UPDATE, x, y)).collect();
        Self::send(&mut st, &batch, false);
    }

    fn release_all(&self) {
        let mut st = self.st.lock().unwrap();
        let batch: Vec<_> = st.active.iter().map(|&(pid, x, y)| make_contact(pid, FLAGS_UP, x, y)).collect();
        st.active.clear();
        if !batch.is_empty() {
            Self::send(&mut st, &batch, true);
        }
    }
}

fn only_moves(contacts: &[Contact]) -> bool {
    contacts.iter().all(|c| c.state == TouchState::Move)
}

fn handle_client(mut conn: TcpStream, inj: &'static Injector, rect: DispRect) {
    let s = settings();
    let mut buf: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        let n = match conn.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        let mut frames: Vec<Vec<Contact>> = Vec::new();
        for line in protocol::split_lines(&mut buf, &chunk[..n]) {
            let text = String::from_utf8_lossy(&line).to_string();
            match protocol::parse_touch(&text, s.max_touches) {
                Ok(f) => frames.push(f),
                Err(e) => println!("[touch] bad command {text:?}: {e}"),
            }
        }
        for i in 0..frames.len() {
            if only_moves(&frames[i]) && i + 1 < frames.len() {
                continue; // chỉ cần khung di chuyển cuối cùng
            }
            let px: Vec<_> = frames[i]
                .iter()
                .map(|c| {
                    let (x, y) = protocol::map_to_rect(c.x, c.y, s.remote_w, s.remote_h, rect);
                    (c.id, c.state, x, y)
                })
                .collect();
            inj.inject(&px);
        }
    }
    inj.release_all();
}

pub fn run_touch_server() {
    crate::winpower::init_process("[touch]");
    platform::enable_dpi_awareness();
    let s = settings();
    static INJ: OnceLock<Injector> = OnceLock::new();
    let inj = INJ.get_or_init(Injector::new);
    if !inj.init() {
        return;
    }
    let listener = match net::listen(s.port, 2) {
        Ok(l) => l,
        Err(e) => {
            println!("[touch] cannot listen on {}: {e}", s.port);
            return;
        }
    };
    println!("[touch] Listening on TCP {} (Touch Injection, max {} fingers)", s.port, s.max_touches);
    std::thread::spawn(move || loop {
        std::thread::sleep(s.keepalive / 2);
        inj.keepalive();
    });
    let mut rect: DispRect = (0, 0, s.remote_w, s.remote_h);
    for conn in listener.incoming() {
        match conn {
            Ok(c) => {
                if !crate::security::allow(&c, "[touch]") {
                    continue;
                }
                net::tune(&c, true, None);
                println!("[touch] client connected: {:?}", c.peer_addr().ok());
                inj.release_all();
                match platform::get_display_rect(platform::output_idx()) {
                    Some(r) => {
                        rect = r;
                        debug::log(&format!("[touch] using display rect: {rect:?}"));
                    }
                    None => println!("[touch] could not detect display, reusing old position"),
                }
                std::thread::spawn(move || handle_client(c, inj, rect));
            }
            Err(e) => println!("[touch] tcp error: {e}"),
        }
    }
}
