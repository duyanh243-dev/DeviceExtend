//! tools/linux_common.py - X11: dò màn hình (xrandr), chụp màn hình, XTest chuột/phím.
use std::cell::RefCell;
use std::io;
use std::sync::Mutex;
use std::time::Duration;

use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::xproto::{self, ConnectionExt as _};
use x11rb::protocol::xtest::{self, ConnectionExt as _};
use x11rb::rust_connection::RustConnection;

use crate::monitors::{self, DispRect, Mon};

fn err<E: std::fmt::Display>(e: E) -> io::Error {
    io::Error::new(io::ErrorKind::Other, e.to_string())
}

pub fn setup_display_env() {
    if std::env::var_os("DISPLAY").is_none() {
        std::env::set_var("DISPLAY", ":0");
    }
    if std::env::var_os("XAUTHORITY").is_none() {
        if let Some(home) = std::env::var_os("HOME") {
            let p = std::path::Path::new(&home).join(".Xauthority");
            if p.exists() {
                std::env::set_var("XAUTHORITY", p);
            }
        }
    }
}

pub struct XConn {
    pub conn: RustConnection,
    pub root: u32,
}

pub fn connect() -> io::Result<XConn> {
    setup_display_env();
    let (conn, screen) = RustConnection::connect(None).map_err(err)?;
    let root = conn.setup().roots[screen].root;
    Ok(XConn { conn, root })
}

thread_local! {
    static TL: RefCell<Option<XConn>> = const { RefCell::new(None) };
}

/// Kết nối riêng cho từng luồng (Python: threading.local)
fn with_tl<T>(f: impl FnOnce(&XConn) -> io::Result<T>) -> io::Result<T> {
    TL.with(|c| {
        let mut c = c.borrow_mut();
        if c.is_none() {
            *c = Some(connect()?);
        }
        f(c.as_ref().unwrap())
    })
}

// ---- Màn hình ---------------------------------------------------------------------------------
/// Một dòng của `xrandr --listmonitors`:  ` 0: +*HDMI-1 1920/527x1080/296+0+0  HDMI-1`
pub fn parse_xrandr_line(line: &str) -> Option<Mon> {
    let (num, rest) = line.trim_start().split_once(':')?;
    if num.is_empty() || !num.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let rest = rest.trim_start();
    let flags_len = rest.chars().take_while(|c| *c == '+' || *c == '*').count();
    let (flags, rest) = rest.split_at(flags_len);
    let mut it = rest.split_whitespace();
    let name = it.next()?;
    let geo = it.next()?; // 1920/527x1080/296+0+0
    let (w, rest) = geo.split_once('/')?;
    let (_, rest) = rest.split_once('x')?;
    let (h, rest) = rest.split_once('/')?;
    let off_at = rest.find('+')?;
    let off = &rest[off_at + 1..]; // "0+0" hoặc "-1920+0"
    let (x, y) = off.split_once('+')?;
    let (w, h, x, y): (i32, i32, i32, i32) = (w.parse().ok()?, h.parse().ok()?, x.parse().ok()?, y.parse().ok()?);
    Some(Mon { rect: (x, y, x + w, y + h), primary: flags.contains('*'), device: name.to_string() })
}

pub fn list_monitors() -> Vec<Mon> {
    let out = std::process::Command::new("xrandr")
        .arg("--listmonitors")
        .stderr(std::process::Stdio::null())
        .output();
    match out {
        Ok(o) => String::from_utf8_lossy(&o.stdout).lines().filter_map(parse_xrandr_line).collect(),
        Err(_) => Vec::new(),
    }
}

pub fn get_display_rect(idx: usize) -> io::Result<DispRect> {
    let mons = list_monitors();
    match monitors::pick(&mons, idx) {
        None => with_tl(|x| {
            let g = x.conn.get_geometry(x.root).map_err(err)?.reply().map_err(err)?;
            Ok((0, 0, g.width as i32, g.height as i32))
        }),
        Some((i, fell_back)) => {
            if fell_back {
                println!("[x11] WARNING: no secondary display number {idx}, using the primary display.");
            }
            Ok(mons[i].rect)
        }
    }
}

pub fn get_cursor_pos() -> Option<(i32, i32)> {
    with_tl(|x| {
        let q = x.conn.query_pointer(x.root).map_err(err)?.reply().map_err(err)?;
        Ok((q.root_x as i32, q.root_y as i32))
    })
    .ok()
}

// ---- Chụp màn hình (X11Camera dùng mss; ở đây dùng GetImage) ----------------------------------------
pub struct X11Grabber {
    xc: XConn,
    rect: (i16, i16, u16, u16),
    interval: Duration,
    next: std::time::Instant,
}

impl X11Grabber {
    pub fn new(idx: usize, fps: u32) -> io::Result<X11Grabber> {
        let xc = connect()?;
        let (l, t, r, b) = get_display_rect(idx)?;
        Ok(X11Grabber {
            xc,
            rect: (l as i16, t as i16, (r - l) as u16, (b - t) as u16),
            interval: Duration::from_secs_f64(1.0 / fps.max(1) as f64),
            next: std::time::Instant::now(),
        })
    }

    /// Ghi khung BGRA vào `out`; trả về (w, h, stride)
    pub fn grab(&mut self, out: &mut Vec<u8>) -> io::Result<Option<(usize, usize, usize)>> {
        let now = std::time::Instant::now();
        if self.next > now {
            std::thread::sleep(self.next - now);
        }
        self.next = (self.next + self.interval).max(std::time::Instant::now() - self.interval);
        let (x, y, w, h) = self.rect;
        let reply = self
            .xc
            .conn
            .get_image(xproto::ImageFormat::Z_PIXMAP, self.xc.root, x, y, w, h, !0)
            .map_err(err)?
            .reply()
            .map_err(err)?;
        let stride = w as usize * 4;
        if reply.data.len() < stride * h as usize {
            return Err(err("unexpected image size (is the X screen 24/32-bit?)"));
        }
        out.clear();
        out.extend_from_slice(&reply.data[..stride * h as usize]);
        Ok(Some((w as usize, h as usize, stride)))
    }
}

// ---- XTest: chuột / phím ----------------------------------------------------------------------------
struct XTest {
    xc: XConn,
    min_keycode: u8,
    max_keycode: u8,
}

static XT: Mutex<Option<XTest>> = Mutex::new(None);

fn with_xt<T>(f: impl FnOnce(&mut XTest) -> io::Result<T>) -> io::Result<T> {
    let mut g = XT.lock().unwrap();
    if g.is_none() {
        let xc = connect()?;
        if xc.conn.extension_information(xtest::X11_EXTENSION_NAME).map_err(err)?.is_none() {
            return Err(err("X server has no XTEST extension"));
        }
        let (min_keycode, max_keycode) = (xc.conn.setup().min_keycode, xc.conn.setup().max_keycode);
        *g = Some(XTest { xc, min_keycode, max_keycode });
    }
    f(g.as_mut().unwrap())
}

fn fake(x: &XTest, kind: u8, detail: u8, rx: i16, ry: i16) -> io::Result<()> {
    x.xc.conn.xtest_fake_input(kind, detail, 0, x.xc.root, rx, ry, 0).map_err(err)?;
    x.xc.conn.flush().map_err(err)
}

pub fn fake_motion(px: i32, py: i32) -> io::Result<()> {
    with_xt(|x| fake(x, xproto::MOTION_NOTIFY_EVENT, 0, px as i16, py as i16))
}

pub fn fake_motion_rel(dx: i32, dy: i32) -> io::Result<()> {
    with_xt(|x| fake(x, xproto::MOTION_NOTIFY_EVENT, 1, dx as i16, dy as i16))
}

pub fn fake_button(button: u8, down: bool) -> io::Result<()> {
    let kind = if down { xproto::BUTTON_PRESS_EVENT } else { xproto::BUTTON_RELEASE_EVENT };
    with_xt(|x| fake(x, kind, button, 0, 0))
}

pub fn fake_key(keycode: u8, down: bool) -> io::Result<()> {
    let kind = if down { xproto::KEY_PRESS_EVENT } else { xproto::KEY_RELEASE_EVENT };
    with_xt(|x| fake(x, kind, keycode, 0, 0))
}

/// Giống python-xlib: duyệt theo cột (0, 1, ...) trên mọi keycode, lấy keycode đầu tiên có keysym đó. 0 = không có.
pub fn keysym_to_keycode(keysym: u32) -> io::Result<u8> {
    with_xt(|x| {
        let count = x.max_keycode - x.min_keycode + 1;
        let m = x.xc.conn.get_keyboard_mapping(x.min_keycode, count).map_err(err)?.reply().map_err(err)?;
        let per = m.keysyms_per_keycode as usize;
        for col in 0..per {
            for i in 0..count as usize {
                if m.keysyms[i * per + col] == keysym {
                    return Ok(x.min_keycode + i as u8);
                }
            }
        }
        Ok(0)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_xrandr() {
        let m = parse_xrandr_line(" 0: +*HDMI-1 1920/527x1080/296+0+0  HDMI-1").unwrap();
        assert_eq!(m.rect, (0, 0, 1920, 1080));
        assert!(m.primary);
        let m = parse_xrandr_line(" 1: +DP-2 1280/340x1024/270+1920+-56  DP-2").unwrap();
        assert_eq!(m.rect, (1920, -56, 3200, 968));
        assert!(!m.primary);
        let m = parse_xrandr_line(" 2: +eDP 1366/300x768/200+-1366+0 eDP").unwrap();
        assert_eq!(m.rect.0, -1366);
        assert!(parse_xrandr_line("Monitors: 2").is_none());
    }
}
