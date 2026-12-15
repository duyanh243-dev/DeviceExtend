//! tools/mouse_sv.py - chuột Windows (TCP 1213).
//! Lệnh mỗi dòng: M,x,y | D,L|R|M | U,L|R|M | W,d | H,d   (xem protocol.rs)
use std::io::Read;
use std::net::TcpStream;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use crate::monitors::DispRect;
use crate::protocol::{self, Button, MouseCmd};
use crate::winapi as w;
use crate::{net, platform};

const MOUSEEVENTF_MOVE: u32 = 0x0001;
const MOUSEEVENTF_ABSOLUTE: u32 = 0x8000;
const MOUSEEVENTF_VIRTUALDESK: u32 = 0x4000;
const MOUSEEVENTF_WHEEL: u32 = 0x0800;
const MOUSEEVENTF_HWHEEL: u32 = 0x1000;

struct Settings {
    port: u16,
    remote_w: i32,
    remote_h: i32,
    rect_override: Option<DispRect>,
    move_via_input: bool,
}

fn settings() -> &'static Settings {
    static S: OnceLock<Settings> = OnceLock::new();
    S.get_or_init(|| {
        let c = crate::config::get();
        let sec = "mouse_sv";
        Settings {
            port: c.num(sec, "mouse_port", 1213u16),
            remote_w: c.num(sec, "remote_w", 1920i32),
            remote_h: c.num(sec, "remote_h", 1080i32),
            rect_override: c.rect(sec, "display_rect_override"),
            move_via_input: c.boolean(sec, "move_via_input", true),
        }
    })
}

fn button_flags(b: Button) -> (u32, u32) {
    match b {
        Button::L => (0x0002, 0x0004),
        Button::R => (0x0008, 0x0010),
        Button::M => (0x0020, 0x0040),
    }
}

fn mouse_event(flags: u32, data: i32, dx: i32, dy: i32) {
    unsafe { w::mouse_event(flags, dx as u32, dy as u32, data as u32, 0) }
}

/// Vùng "màn hình ảo" của Windows (gồm mọi màn hình): x, y, rộng, cao
static VIRTUAL: Mutex<Option<(i32, i32, i32, i32)>> = Mutex::new(None);

fn refresh_virtual_screen() {
    let (vx, vy, vw, vh) = unsafe {
        (w::GetSystemMetrics(76), w::GetSystemMetrics(77), w::GetSystemMetrics(78), w::GetSystemMetrics(79))
    };
    if vw > 0 && vh > 0 {
        *VIRTUAL.lock().unwrap() = Some((vx, vy, vw, vh));
    } else {
        println!("[mouse] không đọc được kích thước màn hình ảo");
    }
}

fn move_cursor(px: i32, py: i32) {
    let s = settings();
    if s.move_via_input {
        let (vx, vy, vw, vh) = VIRTUAL.lock().unwrap().unwrap_or((0, 0, s.remote_w, s.remote_h));
        let nx = ((px - vx) as i64 * 65535 / (vw - 1).max(1) as i64) as i32;
        let ny = ((py - vy) as i64 * 65535 / (vh - 1).max(1) as i64) as i32;
        mouse_event(MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK, 0, nx, ny);
    }
    unsafe { w::SetCursorPos(px, py) }; // chốt đúng từng điểm ảnh
}

fn get_display_rect() -> Option<DispRect> {
    let s = settings();
    if let Some(r) = s.rect_override {
        return Some(r);
    }
    let mons = w::list_monitors();
    for (i, m) in mons.iter().enumerate() {
        println!("[mouse] monitor {i}: {:?} {}{}", m.rect, m.device, if m.primary { " PRIMARY" } else { "" });
    }
    let (idx, fell_back) = crate::monitors::pick(&mons, crate::platform::output_idx())?;
    if fell_back {
        println!(
            "[mouse] CẢNH BÁO: không có màn hình phụ số {}, đang dùng màn hình chính. Bật màn hình mở rộng/ảo hoặc đặt display_rect_override.",
            crate::platform::output_idx()
        );
    }
    println!("[mouse] using display rect: {:?}", mons[idx].rect);
    Some(mons[idx].rect)
}

// ---- Quyền Admin: Windows (UIPI) lặng lẽ bỏ input giả lập gửi vào cửa sổ chạy quyền cao hơn ---------------------
/// (pid, tên exe, elevated: Some/None nếu không đọc được)
fn foreground_info() -> (u32, String, Option<bool>) {
    unsafe {
        let hwnd = w::GetForegroundWindow();
        if hwnd.is_null() {
            return (0, String::new(), None);
        }
        let mut pid = 0u32;
        w::GetWindowThreadProcessId(hwnd, &mut pid);
        let h = w::OpenProcess(0x1000, 0, pid); // PROCESS_QUERY_LIMITED_INFORMATION
        if h.is_null() {
            return (pid, String::new(), None);
        }
        let mut buf = [0u16; 520];
        let mut size = buf.len() as u32;
        let name = if w::QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut size) != 0 {
            let full = w::from_wide(&buf);
            full.rsplit(['\\', '/']).next().unwrap_or("").to_string()
        } else {
            String::new()
        };
        let mut token: w::Handle = std::ptr::null_mut();
        let elevated = if w::OpenProcessToken(h, 0x0008, &mut token) == 0 {
            None // thường do tiến trình đó chạy quyền cao hơn mình
        } else {
            let (mut e, mut ret) = (0u32, 0u32);
            let ok = w::GetTokenInformation(token, 20, &mut e as *mut u32 as *mut _, 4, &mut ret) != 0;
            w::CloseHandle(token);
            if ok { Some(e != 0) } else { None }
        };
        w::CloseHandle(h);
        (pid, name, elevated)
    }
}

fn watch_foreground() {
    let mut last = 0u32;
    let me = std::process::id();
    loop {
        let (pid, name, elevated) = foreground_info();
        if pid != 0 && pid != last && pid != me {
            last = pid;
            if elevated != Some(false) {
                let n = if name.is_empty() { format!("pid {pid}") } else { name };
                println!(
                    "[mouse] CẢNH BÁO: cửa sổ đang mở ({n}) có vẻ chạy bằng quyền Admin còn server thì không -> Windows sẽ bỏ qua chuột/phím từ app. Hãy đóng server rồi chạy lại bằng 'Run as administrator'."
                );
            }
        }
        std::thread::sleep(Duration::from_secs(3));
    }
}

fn handle_command(line: &str, rect: DispRect, held: &mut Vec<Button>) -> Result<(), String> {
    let s = settings();
    match protocol::parse_mouse(line)? {
        Some(MouseCmd::Move(x, y)) => {
            let (px, py) = protocol::map_to_rect(x, y, s.remote_w, s.remote_h, rect);
            move_cursor(px, py);
        }
        Some(MouseCmd::Down(b)) => {
            mouse_event(button_flags(b).0, 0, 0, 0);
            if !held.contains(&b) {
                held.push(b);
            }
        }
        Some(MouseCmd::Up(b)) => {
            mouse_event(button_flags(b).1, 0, 0, 0);
            held.retain(|x| *x != b);
        }
        Some(MouseCmd::Wheel(d)) => mouse_event(MOUSEEVENTF_WHEEL, d, 0, 0),
        Some(MouseCmd::HWheel(d)) => mouse_event(MOUSEEVENTF_HWHEEL, d, 0, 0),
        Some(MouseCmd::Rel(..)) | None => {} // Python Windows không xử lý 'R'
    }
    Ok(())
}

fn handle_client(mut conn: TcpStream, rect: DispRect) {
    let mut held: Vec<Button> = Vec::new();
    let mut buf: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        let n = match conn.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        let lines = protocol::split_lines(&mut buf, &chunk[..n]);
        for i in 0..lines.len() {
            // nhiều lệnh M dồn lại thì chỉ cần vị trí cuối: bỏ M thừa để không bị trễ
            if protocol::skip_redundant_move(&lines, i) {
                continue;
            }
            if let Err(e) = handle_command(&String::from_utf8_lossy(&lines[i]), rect, &mut held) {
                println!("[mouse] bad command {:?}: {e}", String::from_utf8_lossy(&lines[i]));
            }
        }
    }
    // mất kết nối khi đang giữ nút -> nhả hết để chuột Windows không bị kẹt
    for b in held {
        mouse_event(button_flags(b).1, 0, 0, 0);
    }
}

pub fn run_mouse_server() {
    platform::enable_dpi_awareness();
    let s = settings();
    let mut rect: DispRect = (0, 0, s.remote_w, s.remote_h);
    let listener = match net::listen(s.port, 2) {
        Ok(l) => l,
        Err(e) => {
            println!("[mouse] cannot listen on {}: {e}", s.port);
            return;
        }
    };
    println!("[mouse] Listening on TCP {}", s.port);
    if w::is_admin() {
        println!("[mouse] Đang chạy với quyền Admin.");
    } else {
        println!("[mouse] CHƯA có quyền Admin: game chạy bằng Admin sẽ bỏ qua chuột/phím. Nếu trong game không nhận input, hãy chạy server bằng 'Run as administrator'.");
        std::thread::spawn(watch_foreground);
    }
    refresh_virtual_screen();
    for conn in listener.incoming() {
        match conn {
            Ok(c) => {
                if !crate::security::allow(&c, "[mouse]") {
                    continue;
                }
                net::tune(&c, true, None);
                println!("[mouse] client connected: {:?}", c.peer_addr().ok());
                refresh_virtual_screen(); // màn hình ảo có thể vừa được bật/đổi
                match get_display_rect() {
                    Some(r) => rect = r,
                    None => println!("[mouse] không dò được màn hình, dùng lại vị trí cũ"),
                }
                std::thread::spawn(move || handle_client(c, rect));
            }
            Err(e) => println!("[mouse] tcp error: {e}"),
        }
    }
}
