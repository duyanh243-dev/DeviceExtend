//! tools/mouse_sv_linux.py - chuột Linux/X11 qua XTest (TCP 1213).
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::OnceLock;

use crate::linux_common as lc;
use crate::monitors::DispRect;
use crate::protocol::{self, Button, MouseCmd};
use crate::net;

struct Settings {
    port: u16,
    remote_w: i32,
    remote_h: i32,
    rect_override: Option<DispRect>,
    output_idx: usize,
}

fn settings() -> &'static Settings {
    static S: OnceLock<Settings> = OnceLock::new();
    S.get_or_init(|| {
        let c = crate::config::get();
        let sec = "mouse_sv_linux";
        Settings {
            port: c.num(sec, "mouse_port", 1213u16),
            remote_w: c.num(sec, "remote_w", 1920i32),
            remote_h: c.num(sec, "remote_h", 1080i32),
            rect_override: c.rect(sec, "display_rect_override"),
            output_idx: c.num("linux_common", "output_idx", 0usize),
        }
    })
}

fn x_button(b: Button) -> u8 {
    match b {
        Button::L => 1,
        Button::M => 2,
        Button::R => 3,
    }
}

/// Cuộn: gom delta kiểu Windows (120 = 1 nấc) rồi bấm nút 4/5 (dọc), 7/6 (ngang)
#[derive(Default)]
struct Wheel {
    v: i32,
    h: i32,
}

impl Wheel {
    /// Trả về danh sách nút X cần bấm
    fn add(&mut self, vertical: bool, delta: i32) -> Vec<u8> {
        let (acc, up, down) = if vertical { (&mut self.v, 4u8, 5u8) } else { (&mut self.h, 7u8, 6u8) };
        *acc += delta;
        let mut clicks = Vec::new();
        while *acc >= 120 {
            clicks.push(up);
            *acc -= 120;
        }
        while *acc <= -120 {
            clicks.push(down);
            *acc += 120;
        }
        clicks
    }
}

fn click(btn: u8) {
    let _ = lc::fake_button(btn, true);
    let _ = lc::fake_button(btn, false);
}

fn handle_command(line: &str, rect: DispRect, held: &mut Vec<Button>, wheel: &mut Wheel) -> Result<(), String> {
    let s = settings();
    let e = |r: std::io::Result<()>| r.map_err(|e| e.to_string());
    match protocol::parse_mouse(line)? {
        Some(MouseCmd::Move(x, y)) => {
            let (px, py) = protocol::map_to_rect(x, y, s.remote_w, s.remote_h, rect);
            e(lc::fake_motion(px, py))?;
        }
        Some(MouseCmd::Rel(dx, dy)) => {
            if dx != 0 || dy != 0 {
                e(lc::fake_motion_rel(dx, dy))?;
            }
        }
        Some(MouseCmd::Down(b)) => {
            e(lc::fake_button(x_button(b), true))?;
            if !held.contains(&b) {
                held.push(b);
            }
        }
        Some(MouseCmd::Up(b)) => {
            e(lc::fake_button(x_button(b), false))?;
            held.retain(|x| *x != b);
        }
        Some(MouseCmd::Wheel(d)) => wheel.add(true, d).into_iter().for_each(click),
        Some(MouseCmd::HWheel(d)) => wheel.add(false, d).into_iter().for_each(click),
        None => {}
    }
    Ok(())
}

fn handle_client(mut conn: TcpStream, rect: DispRect) {
    let mut held: Vec<Button> = Vec::new();
    let mut wheel = Wheel::default();
    let mut buf: Vec<u8> = Vec::new();
    let _ = conn.write_all(b"LOCK,0\n");
    let mut chunk = [0u8; 4096];
    loop {
        let n = match conn.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        let lines = protocol::split_lines(&mut buf, &chunk[..n]);
        for i in 0..lines.len() {
            if protocol::skip_redundant_move(&lines, i) {
                continue;
            }
            let text = String::from_utf8_lossy(&lines[i]).to_string();
            if let Err(e) = handle_command(&text, rect, &mut held, &mut wheel) {
                println!("[mouse] bad command {text:?}: {e}");
            }
        }
    }
    for b in held {
        let _ = lc::fake_button(x_button(b), false);
    }
}

pub fn run_mouse_server() {
    let s = settings();
    let listener = match net::listen(s.port, 2) {
        Ok(l) => l,
        Err(e) => {
            println!("[mouse] cannot listen on {}: {e}", s.port);
            return;
        }
    };
    println!(
        "[mouse] Listening on TCP {} (X11/XTest, DISPLAY={})",
        s.port,
        std::env::var("DISPLAY").unwrap_or_default()
    );
    let mut rect: DispRect = (0, 0, s.remote_w, s.remote_h);
    for conn in listener.incoming() {
        match conn {
            Ok(c) => {
                if !crate::security::allow(&c, "[mouse]") {
                    continue;
                }
                net::tune(&c, true, None);
                println!("[mouse] client connected: {:?}", c.peer_addr().ok());
                match s.rect_override.map(Ok).unwrap_or_else(|| lc::get_display_rect(s.output_idx)) {
                    Ok(r) => {
                        rect = r;
                        println!("[mouse] using display rect: {rect:?}");
                    }
                    Err(e) => println!("[mouse] could not detect display, reusing old position: {e}"),
                }
                std::thread::spawn(move || handle_client(c, rect));
            }
            Err(e) => println!("[mouse] tcp error: {e}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wheel_accumulates_like_python() {
        let mut w = Wheel::default();
        assert!(w.add(true, 60).is_empty());
        assert_eq!(w.add(true, 60), vec![4]);
        assert_eq!(w.add(true, -250), vec![5, 5]);
        assert_eq!(w.v, -10);
        assert_eq!(w.add(false, 240), vec![7, 7]);
        assert_eq!(w.add(false, -120), vec![6]);
    }
}
