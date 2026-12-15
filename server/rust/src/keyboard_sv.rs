//! tools/keyboard_sv.py - bàn phím Windows (TCP 1214). Lệnh: D,<vk> nhấn (gửi lặp lại = tự lặp phím) | U,<vk> nhả.
use std::io::Read;
use std::net::TcpStream;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::protocol;
use crate::winapi as w;
use crate::net;

const KEYEVENTF_EXTENDEDKEY: u32 = 0x0001;
const KEYEVENTF_KEYUP: u32 = 0x0002;
const KEYEVENTF_SCANCODE: u32 = 0x0008;
const INPUT_KEYBOARD: u32 = 1;

/// Phím "extended": Ctrl/Alt phải, PgUp PgDn End Home + 4 mũi tên, Insert Delete, chia numpad, NumLock
fn is_extended(vk: u8) -> bool {
    matches!(vk, 0xA3 | 0xA5 | 0x21..=0x28 | 0x2D | 0x2E | 0x6F | 0x90)
}

struct Settings {
    port: u16,
    use_scancodes: bool,
}

fn settings() -> &'static Settings {
    static S: OnceLock<Settings> = OnceLock::new();
    S.get_or_init(|| {
        let c = crate::config::get();
        Settings {
            port: c.num("keyboard_sv", "keyboard_port", 1214u16),
            use_scancodes: c.boolean("keyboard_sv", "use_scancodes", true),
        }
    })
}

/// (wVk, wScan, dwFlags) cho một sự kiện phím
pub fn key_fields(vk: u8, down: bool, scan: u32, use_scancodes: bool) -> (u16, u16, u32) {
    let mut flags = if down { 0 } else { KEYEVENTF_KEYUP };
    if is_extended(vk) {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    let mut wvk = vk as u16;
    if use_scancodes && scan != 0 {
        // Gửi theo scancode (giống phím cứng) - game đọc Raw Input/DirectInput chỉ thấy kiểu này
        flags |= KEYEVENTF_SCANCODE;
        wvk = 0;
    }
    (wvk, scan as u16, flags)
}

static LAST_FAIL: AtomicU64 = AtomicU64::new(0);

fn send_key(vk: u8, down: bool) {
    let scan = unsafe { w::MapVirtualKeyW(vk as u32, 0) }; // MAPVK_VK_TO_VSC
    let (wvk, wscan, flags) = key_fields(vk, down, scan, settings().use_scancodes);
    let input = w::Input {
        kind: INPUT_KEYBOARD,
        u: w::InputUnion { ki: w::KeybdInput { vk: wvk, scan: wscan, flags, time: 0, extra: 0 } },
    };
    let sent = unsafe { w::SendInput(1, &input, std::mem::size_of::<w::Input>() as i32) };
    if sent == 0 {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        if now.saturating_sub(LAST_FAIL.load(Ordering::Relaxed)) > 5 {
            LAST_FAIL.store(now, Ordering::Relaxed);
            println!(
                "[keyboard] SendInput bị chặn (lỗi {}). Thử chạy server bằng 'Run as administrator'.",
                unsafe { w::GetLastError() }
            );
        }
    }
}

fn handle_client(mut conn: TcpStream) {
    let mut held: Vec<u8> = Vec::new();
    let mut buf: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        let n = match conn.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        for line in protocol::split_lines(&mut buf, &chunk[..n]) {
            let text = String::from_utf8_lossy(&line).to_string();
            match protocol::parse_key(&text) {
                Ok(Some(k)) => {
                    send_key(k.vk, k.down); // gửi cả khi đang giữ: đây chính là phím tự lặp
                    if k.down {
                        if !held.contains(&k.vk) {
                            held.push(k.vk);
                        }
                    } else {
                        held.retain(|v| *v != k.vk);
                    }
                }
                Ok(None) => {}
                Err(e) => println!("[keyboard] bad command {text:?}: {e}"),
            }
        }
    }
    // mất kết nối khi đang giữ phím -> nhả hết để Windows không bị kẹt Shift/Ctrl...
    for vk in held {
        send_key(vk, false);
    }
}

pub fn run_keyboard_server() {
    let port = settings().port;
    let listener = match net::listen(port, 2) {
        Ok(l) => l,
        Err(e) => {
            println!("[keyboard] cannot listen on {port}: {e}");
            return;
        }
    };
    println!("[keyboard] Listening on TCP {port}");
    for conn in listener.incoming() {
        match conn {
            Ok(c) => {
                if !crate::security::allow(&c, "[keyboard]") {
                    continue;
                }
                net::tune(&c, true, None);
                println!("[keyboard] client connected: {:?}", c.peer_addr().ok());
                std::thread::spawn(move || handle_client(c));
            }
            Err(e) => println!("[keyboard] tcp error: {e}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn key_flags() {
        // chữ A (vk 65, scan 0x1E): scancode, không extended
        assert_eq!(key_fields(65, true, 0x1E, true), (0, 0x1E, KEYEVENTF_SCANCODE));
        assert_eq!(key_fields(65, false, 0x1E, true), (0, 0x1E, KEYEVENTF_SCANCODE | KEYEVENTF_KEYUP));
        // mũi tên trái là extended
        assert_eq!(key_fields(0x25, true, 0x4B, true).2, KEYEVENTF_SCANCODE | KEYEVENTF_EXTENDEDKEY);
        // tắt scancode hoặc không có scancode -> dùng VK
        assert_eq!(key_fields(65, true, 0x1E, false), (65, 0x1E, 0));
        assert_eq!(key_fields(0xFE, true, 0, true), (0xFE, 0, 0));
    }
}
