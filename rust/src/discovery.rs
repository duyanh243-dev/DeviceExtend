//! tools/discovery.py - trả lời "DEVICEEXTEND?" trên UDP 1219 để app tìm thấy server trong LAN.
use std::net::UdpSocket;

fn username() -> String {
    for k in ["LOGNAME", "USER", "LNAME", "USERNAME"] {
        if let Ok(v) = std::env::var(k) {
            if !v.is_empty() {
                return v;
            }
        }
    }
    String::new()
}

fn hostname() -> String {
    for k in ["COMPUTERNAME", "HOSTNAME"] {
        if let Ok(v) = std::env::var(k) {
            if !v.is_empty() {
                return v;
            }
        }
    }
    std::fs::read_to_string("/etc/hostname")
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|_| "localhost".into())
}

pub fn display_name() -> String {
    let user = username();
    let osname = if cfg!(windows) {
        "Windows".to_string()
    } else {
        let mut name = if cfg!(target_os = "macos") { "macOS".to_string() } else { "Linux".to_string() };
        if let Ok(t) = std::fs::read_to_string("/etc/os-release") {
            for line in t.lines() {
                if let Some(v) = line.strip_prefix("NAME=") {
                    let v = v.trim().trim_matches('"');
                    if !v.is_empty() {
                        name = v.to_string();
                    }
                    break;
                }
            }
        }
        name
    };
    if user.is_empty() {
        hostname()
    } else {
        format!("{osname} for {user}")
    }
}

fn serve(name: String, port: u16) -> std::io::Result<()> {
    let sock = {
        use socket2::{Domain, Protocol, Socket, Type};
        let s = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
        s.set_reuse_address(true)?;
        let addr: std::net::SocketAddr = ([0, 0, 0, 0], port).into();
        s.bind(&addr.into())?;
        UdpSocket::from(s)
    };
    let reply = format!("DEVICEEXTEND,1,{name}").into_bytes();
    println!("[discovery] Listening on UDP {port} (display name: {name})");
    let mut buf = [0u8; 256];
    loop {
        match sock.recv_from(&mut buf) {
            Ok((n, addr)) => {
                if buf[..n].starts_with(b"DEVICEEXTEND?") {
                    let _ = sock.send_to(&reply, addr);
                }
            }
            Err(e) => println!("[discovery] error: {e}"),
        }
    }
}

pub fn start() {
    let port = crate::config::get().num("discovery", "discovery_port", 1219u16);
    std::thread::spawn(move || {
        if let Err(e) = serve(display_name(), port) {
            println!("[discovery] Could not open UDP {port}: {e} (the app can still connect by manual IP)");
        }
    });
}
