//! tools/keyboard_sv_linux.py - bàn phím Linux/X11 qua XTest (TCP 1214). Mã phím app gửi là Windows VK.
use std::collections::HashMap;
use std::io::Read;
use std::net::TcpStream;
use std::sync::{Mutex, OnceLock};

use crate::linux_common as lc;
use crate::net;
use crate::protocol;

/// Windows VK -> keysym X11 (bảng _NAMED + quy tắc chữ/số/F/numpad của Python)
pub fn vk_to_keysym(vk: u8) -> Option<u32> {
    let vk = vk as u32;
    match vk {
        0x30..=0x39 | 0x41..=0x5A => return Some((vk as u8 as char).to_ascii_lowercase() as u32),
        0x60..=0x69 => return Some(0xffb0 + (vk - 0x60)), // KP_0..KP_9
        0x70..=0x87 => return Some(0xffbe + (vk - 0x70)), // F1..F24
        _ => {}
    }
    Some(match vk {
        0x08 => 0xff08, // BackSpace
        0x09 => 0xff09, // Tab
        0x0D => 0xff0d, // Return
        0x13 => 0xff13, // Pause
        0x14 => 0xffe5, // Caps_Lock
        0x1B => 0xff1b, // Escape
        0x20 => 0x0020, // space
        0x21 => 0xff55, // Prior
        0x22 => 0xff56, // Next
        0x23 => 0xff57, // End
        0x24 => 0xff50, // Home
        0x25 => 0xff51, // Left
        0x26 => 0xff52, // Up
        0x27 => 0xff53, // Right
        0x28 => 0xff54, // Down
        0x2C => 0xff61, // Print
        0x2D => 0xff63, // Insert
        0x2E => 0xffff, // Delete
        0x5B => 0xffeb, // Super_L
        0x5C => 0xffec, // Super_R
        0x5D => 0xff67, // Menu
        0x10 | 0xA0 => 0xffe1, // Shift_L
        0xA1 => 0xffe2,        // Shift_R
        0x11 | 0xA2 => 0xffe3, // Control_L
        0xA3 => 0xffe4,        // Control_R
        0x12 | 0xA4 => 0xffe9, // Alt_L
        0xA5 => 0xffea,        // Alt_R
        0x6A => 0xffaa,        // KP_Multiply
        0x6B => 0xffab,        // KP_Add
        0x6D => 0xffad,        // KP_Subtract
        0x6E => 0xffae,        // KP_Decimal
        0x6F => 0xffaf,        // KP_Divide
        0x90 => 0xff7f,        // Num_Lock
        0x91 => 0xff14,        // Scroll_Lock
        0xBA => 0x3b,          // semicolon
        0xBB => 0x3d,          // equal
        0xBC => 0x2c,          // comma
        0xBD => 0x2d,          // minus
        0xBE => 0x2e,          // period
        0xBF => 0x2f,          // slash
        0xC0 => 0x60,          // grave
        0xDB => 0x5b,          // bracketleft
        0xDC => 0x5c,          // backslash
        0xDD => 0x5d,          // bracketright
        0xDE => 0x27,          // apostrophe
        _ => return None,
    })
}

static KEYCODES: Mutex<Option<HashMap<u8, u8>>> = Mutex::new(None);

fn keycode_for(vk: u8) -> u8 {
    let mut g = KEYCODES.lock().unwrap();
    let map = g.get_or_insert_with(HashMap::new);
    if let Some(&c) = map.get(&vk) {
        return c;
    }
    let sym = vk_to_keysym(vk);
    let code = sym.and_then(|s| lc::keysym_to_keycode(s).ok()).unwrap_or(0);
    if code == 0 {
        println!("[keyboard] no key for VK {vk} ({sym:?}) on the current X keyboard");
    }
    map.insert(vk, code);
    code
}

fn send_key(vk: u8, down: bool) {
    let code = keycode_for(vk);
    if code != 0 {
        let _ = lc::fake_key(code, down);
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
                    send_key(k.vk, k.down);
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
    for vk in held {
        send_key(vk, false);
    }
}

pub fn run_keyboard_server() {
    static PORT: OnceLock<u16> = OnceLock::new();
    let port = *PORT.get_or_init(|| crate::config::get().num("keyboard_sv_linux", "keyboard_port", 1214u16));
    let listener = match net::listen(port, 2) {
        Ok(l) => l,
        Err(e) => {
            println!("[keyboard] cannot listen on {port}: {e}");
            return;
        }
    };
    println!("[keyboard] Listening on TCP {port} (X11/XTest)");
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
    fn keysyms() {
        assert_eq!(vk_to_keysym(65), Some('a' as u32));
        assert_eq!(vk_to_keysym(0x31), Some('1' as u32));
        assert_eq!(vk_to_keysym(0x70), Some(0xffbe)); // F1
        assert_eq!(vk_to_keysym(0x7B), Some(0xffc9)); // F12
        assert_eq!(vk_to_keysym(0x60), Some(0xffb0)); // KP_0
        assert_eq!(vk_to_keysym(0x0D), Some(0xff0d));
        assert_eq!(vk_to_keysym(0xA3), Some(0xffe4));
        assert_eq!(vk_to_keysym(0xFE), None);
    }
}
