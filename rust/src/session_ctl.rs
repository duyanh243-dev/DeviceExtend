//! tools/session_ctl.py - app báo độ phân giải thiết bị (TCP 1218), server trả về kích thước khung sẽ gửi.
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use crate::{clients, display_mode, net, platform, prompt, protocol, security, streamcfg};

struct Settings {
    ctrl_port: u16,
    max_stream_long: f64,
}

fn settings() -> &'static Settings {
    static S: OnceLock<Settings> = OnceLock::new();
    S.get_or_init(|| {
        let c = crate::config::get();
        Settings {
            ctrl_port: c.num("session_ctl", "ctrl_port", 1218u16),
            max_stream_long: c.num("session_ctl", "max_stream_long", 1920f64),
        }
    })
}

static OWNER: Mutex<Option<u64>> = Mutex::new(None);
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

/// Kích thước khung gửi đi, từ độ phân giải PC và thiết bị.
pub fn compute_stream_size(pc_w: f64, pc_h: f64, dev_w: f64, dev_h: f64, max_long: f64) -> (usize, usize) {
    let dev_aspect = dev_w / dev_h;
    if ((pc_w / pc_h - dev_aspect).abs() / dev_aspect) <= 0.02 && dev_w.max(dev_h) <= max_long {
        return ((dev_w as usize) / 2 * 2, (dev_h as usize) / 2 * 2);
    }
    let scale = 1f64.min(dev_w / pc_w).min(dev_h / pc_h).min(max_long / pc_w.max(pc_h));
    (
        (((pc_w * scale) as usize) / 2 * 2).max(2),
        (((pc_h * scale) as usize) / 2 * 2).max(2),
    )
}

fn pc_size() -> Option<(i32, i32)> {
    if let Some(s) = display_mode::current_size(platform::output_idx()) {
        return Some(s);
    }
    platform::get_display_rect(platform::output_idx()).map(|r| (r.2 - r.0, r.3 - r.1))
}

fn apply(dev_w: i64, dev_h: i64) -> (usize, usize) {
    if dev_w <= 0 || dev_h <= 0 {
        reset();
        return streamcfg::get_size();
    }
    let max_long = settings().max_stream_long;
    let portrait = dev_h > dev_w;
    let (land_w, land_h) = (dev_w.max(dev_h) as i32, dev_w.min(dev_h) as i32);
    // dừng chụp màn hình trong lúc Windows đổi chế độ hiển thị
    let pc = crate::capture::with_capture_paused(|| {
        let _ = crate::output::prepare();
        display_mode::adapt(platform::output_idx(), land_w, land_h, portrait)
    }).or_else(pc_size);
    let size = match pc {
        None => streamcfg::set_size(
            (dev_w as f64).min(max_long) as usize,
            (dev_h as f64).min(max_long) as usize,
        ),
        Some((pw, ph)) => {
            let (w, h) = compute_stream_size(pw as f64, ph as f64, dev_w as f64, dev_h as f64, max_long);
            streamcfg::set_size(w, h)
        }
    };
    let pcs = match pc {
        Some((w, h)) => format!("{w}x{h}"),
        None => "?x?".to_string(),
    };
    crate::status::set_connected(dev_w, dev_h);
    println!(
        "[ctl] Device {dev_w}x{dev_h} ({}), PC {pcs} -> frame sent {}x{}",
        if portrait { "portrait" } else { "landscape" },
        size.0,
        size.1
    );
    size
}

fn reset() {
    crate::capture::with_capture_paused(|| {
        display_mode::restore();
        crate::output::release();
    });
    crate::status::set_waiting();
    streamcfg::reset();
}

/// Thiết bị đã đóng kết nối chưa? (dùng khi đang chờ người dùng bấm Allow/Deny)
fn peer_closed(conn: &TcpStream) -> bool {
    let _ = conn.set_nonblocking(true);
    let mut b = [0u8; 1];
    let r = conn.peek(&mut b);
    let _ = conn.set_nonblocking(false);
    matches!(r, Ok(0))
}

enum Auth {
    /// Chờ `HELLO`
    Hello,
    /// Đã gửi `CHALLENGE`, chờ `AUTH`
    Challenged { nonce: String, id: String, name: String },
    /// Đã được phép (hoặc không bật bảo mật)
    Done,
}

fn send(conn: &mut TcpStream, line: &str) -> Result<(), String> {
    conn.write_all(format!("{line}\n").as_bytes()).map_err(|e| e.to_string())
}

fn handle(mut conn: TcpStream) {
    let id = NEXT_ID.fetch_add(1, Ordering::SeqCst);
    let _ = conn.set_read_timeout(Some(Duration::from_secs(10)));
    let ip = conn.peer_addr().map(|a| a.ip()).ok();
    let mut auth = if security::needs_auth(ip) { Auth::Hello } else { Auth::Done };
    let mut authorized: Option<std::net::IpAddr> = None;
    if matches!(auth, Auth::Done) {
        clients::open(id, None, None, ip.map(|i| i.to_string()).unwrap_or_default(), conn.try_clone().ok());
    }
    let mut buf: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 64];
    let result: Result<(), String> = (|| loop {
        let n = match conn.read(&mut chunk) {
            Ok(0) => return Ok(()),
            Ok(n) => n,
            Err(e) if net::is_timeout(&e) => continue,
            Err(e) => return Err(e.to_string()),
        };
        for line in protocol::split_lines(&mut buf, &chunk[..n]) {
            let text = String::from_utf8_lossy(&line).to_string();
            let ipv = ip.ok_or("unknown peer address")?;
            auth = match auth {
                Auth::Done => {
                    if let Some((pct, chg)) = clients::parse_battery(&text) {
                        clients::set_battery(id, pct, chg);
                        auth = Auth::Done;
                        continue;
                    }
                    match protocol::parse_res(&text)? {
                        None => return Ok(()), // sai định dạng: đóng kết nối như Python
                        Some((dw, dh)) => {
                            let (w, h) = {
                                let mut owner = OWNER.lock().unwrap();
                                *owner = Some(id);
                                apply(dw, dh)
                            };
                            clients::set_display(id, platform::output_idx());
                            send(&mut conn, &format!("OK,{w},{h}"))?;
                        }
                    }
                    Auth::Done
                }
                Auth::Hello => {
                    let Some((did, name)) = security::parse_hello(&text) else {
                        println!("[ctl] Rejected {ipv}: this PC requires a PIN/approval handshake (HELLO). Update the app.");
                        send(&mut conn, "DENY,AUTH_REQUIRED")?;
                        return Ok(());
                    };
                    if security::locked(ipv) {
                        send(&mut conn, "DENY,LOCKED")?;
                        return Ok(());
                    }
                    let nonce = security::new_nonce();
                    let pin_required = !security::pin().is_empty();
                    send(&mut conn, &format!("CHALLENGE,{nonce},{}", pin_required as u8))?;
                    Auth::Challenged { nonce, id: did, name }
                }
                Auth::Challenged { nonce, id: did, name } => {
                    let Some(mac) = security::parse_auth(&text) else {
                        send(&mut conn, "DENY,AUTH_REQUIRED")?;
                        return Ok(());
                    };
                    if !security::verify(&security::pin(), &nonce, &did, &mac) {
                        let locked = security::fail(ipv);
                        println!("[ctl] {name} ({ipv}): wrong PIN{}", if locked { ", locked for 60 seconds" } else { "" });
                        send(&mut conn, if locked { "DENY,LOCKED" } else { "DENY,PIN" })?;
                        return Ok(());
                    }
                    security::succeeded(ipv);
                    if security::is_rejected(&did) {
                        println!("[ctl] {name} ({ipv}) is on the rejected list");
                        send(&mut conn, "DENY,USER")?;
                        return Ok(());
                    }
                    let decision = if security::is_trusted(&did) {
                        prompt::Decision::Allow
                    } else {
                        send(&mut conn, "WAIT")?;
                        println!("[ctl] {name} ({ipv}) is asking to connect, waiting for you to allow it");
                        prompt::ask_connect(&name, &ipv.to_string(), &|| peer_closed(&conn), security::approve_timeout())
                    };
                    match decision {
                        prompt::Decision::Allow | prompt::Decision::Always => {
                            if decision == prompt::Decision::Always {
                                security::trust(&did, &name);
                            }
                            send(&mut conn, "ALLOW")?;
                            security::authorize(ipv);
                            authorized = Some(ipv);
                            crate::status::set_device(Some(name.clone()));
                            clients::open(id, Some(did.clone()), Some(name.clone()), ipv.to_string(), conn.try_clone().ok());
                            println!("[ctl] {name} ({ipv}) allowed");
                            Auth::Done
                        }
                        prompt::Decision::Cancelled => return Ok(()),
                        other => {
                            let why = match other {
                                prompt::Decision::Timeout => "TIMEOUT",
                                prompt::Decision::NoUi => "NO_UI",
                                _ => "USER",
                            };
                            println!("[ctl] {name} ({ipv}) denied ({why})");
                            send(&mut conn, &format!("DENY,{why}"))?;
                            return Ok(());
                        }
                    }
                }
            };
        }
        if buf.len() > 256 {
            return Ok(());
        }
    })();
    if let Err(e) = result {
        println!("[ctl] error: {e}");
    }
    clients::close(id);
    if let Some(ipv) = authorized {
        security::revoke(ipv);
    }
    let mut owner = OWNER.lock().unwrap();
    if *owner == Some(id) {
        *owner = None;
        println!("[ctl] App disconnected -> restoring the PC resolution");
        reset();
    }
}

fn serve() {
    let port = settings().ctrl_port;
    let listener = match net::listen(port, 2) {
        Ok(l) => l,
        Err(e) => {
            println!("[ctl] Could not open TCP {port}: {e}");
            return;
        }
    };
    println!("[ctl] Listening on TCP {port} (app reports device resolution)");
    for conn in listener.incoming() {
        match conn {
            Ok(c) => {
                std::thread::spawn(move || handle(c));
            }
            Err(e) => println!("[ctl] tcp error: {e}"),
        }
    }
}

pub fn start() {
    crate::status::set_waiting();
    streamcfg::reset();
    std::thread::spawn(serve);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::BufRead;
    use std::net::TcpListener;

    fn connect() -> (TcpStream, std::io::BufReader<TcpStream>, std::thread::JoinHandle<()>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap();
        let h = std::thread::spawn(move || {
            let (c, _) = l.accept().unwrap();
            handle(c);
        });
        let c = TcpStream::connect(addr).unwrap();
        c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let r = std::io::BufReader::new(c.try_clone().unwrap());
        (c, r, h)
    }

    fn line(r: &mut std::io::BufReader<TcpStream>) -> String {
        let mut s = String::new();
        r.read_line(&mut s).unwrap();
        s.trim().to_string()
    }

    #[test]
    fn handshake_flow() {
        crate::logbuf::set_console(false); // không hỏi qua console khi test
        security::set_enabled(true);
        security::set_strict_loopback(true);
        security::set_pin("1234");
        let dev_owned = format!("test-device-{}", &security::new_nonce()[..8]);
        let dev = dev_owned.as_str();

        // app cũ không biết HELLO
        let (mut c, mut r, h) = connect();
        c.write_all(b"RES,1024,768\n").unwrap();
        assert_eq!(line(&mut r), "DENY,AUTH_REQUIRED");
        h.join().unwrap();

        // sai PIN
        let (mut c, mut r, h) = connect();
        c.write_all(format!("HELLO,{dev},Test Phone\n").as_bytes()).unwrap();
        let ch = line(&mut r);
        let parts: Vec<&str> = ch.split(',').collect();
        assert_eq!((parts[0], parts[2]), ("CHALLENGE", "1"));
        let bad = security::expected_mac("9999", parts[1], dev);
        c.write_all(format!("AUTH,{bad}\n").as_bytes()).unwrap();
        assert_eq!(line(&mut r), "DENY,PIN");
        h.join().unwrap();

        // đúng PIN, thiết bị lạ, không có ai để hỏi
        let (mut c, mut r, h) = connect();
        c.write_all(format!("HELLO,{dev},Test Phone\n").as_bytes()).unwrap();
        let ch = line(&mut r);
        let nonce = ch.split(',').nth(1).unwrap().to_string();
        c.write_all(format!("AUTH,{}\n", security::expected_mac("1234", &nonce, dev)).as_bytes()).unwrap();
        assert_eq!(line(&mut r), "WAIT");
        assert_eq!(line(&mut r), "DENY,NO_UI");
        h.join().unwrap();

        // đúng PIN, thiết bị đã được ghi nhớ
        security::trust(dev, "Test");
        let (mut c, mut r, h) = connect();
        c.write_all(format!("HELLO,{dev},Test Phone\n").as_bytes()).unwrap();
        let nonce = line(&mut r).split(',').nth(1).unwrap().to_string();
        c.write_all(format!("AUTH,{}\n", security::expected_mac("1234", &nonce, dev)).as_bytes()).unwrap();
        assert_eq!(line(&mut r), "ALLOW");
        // pin gửi qua kênh điều khiển; thiết bị hiện trong danh sách; ngắt từ giao diện
        c.write_all(b"BATTERY,64,1\n").unwrap();
        let mut seen = None;
        for _ in 0..100 {
            seen = clients::snapshot().into_iter().find(|x| x.id.as_deref() == Some(dev) && x.battery.is_some());
            if seen.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let seen = seen.expect("device must be listed with its battery");
        assert_eq!((seen.name.as_deref(), seen.battery, seen.charging, seen.display), (Some("Test Phone"), Some(64), Some(true), None));
        assert!(clients::kick(seen.key));
        assert_eq!(line(&mut r), "DISCONNECT,KICKED");
        h.join().unwrap();
        assert!(clients::snapshot().iter().all(|x| x.id.as_deref() != Some(dev)));
        drop(c);
        drop(r);

        security::set_strict_loopback(false);
        security::set_pin("");
        crate::logbuf::set_console(true);
    }
    #[test]
    fn stream_size_matches_python() {
        // cùng tỉ lệ -> đúng độ phân giải thiết bị
        assert_eq!(compute_stream_size(1920.0, 1440.0, 1024.0, 768.0, 1920.0), (1024, 768));
        // khác tỉ lệ -> co theo tỉ lệ PC, vừa trong thiết bị (1920*0.5333=1024, 1080*0.5333=576)
        assert_eq!(compute_stream_size(1920.0, 1080.0, 1024.0, 768.0, 1920.0), (1024, 576));
        // thiết bị quá lớn: giới hạn cạnh dài
        assert_eq!(compute_stream_size(1024.0, 768.0, 2048.0, 1536.0, 1920.0), (1024, 768));
        // số lẻ làm tròn xuống chẵn
        assert_eq!(compute_stream_size(1920.0, 1080.0, 1001.0, 563.0, 1920.0), (1000, 562));
    }
}
