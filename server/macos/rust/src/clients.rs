use std::io::Write;
use std::net::{Shutdown, TcpStream};
use std::sync::Mutex;

struct Entry {
    key: u64,
    info: ClientInfo,
    stream: Option<TcpStream>,
    legacy: bool,
    count: usize,
    extra: Vec<TcpStream>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ClientInfo {
    pub key: u64,
    pub id: Option<String>,
    pub name: Option<String>,
    pub ip: String,
    pub display: Option<usize>,
    pub battery: Option<u8>,
    pub charging: Option<bool>,
}

static LIST: Mutex<Vec<Entry>> = Mutex::new(Vec::new());

fn with<R>(f: impl FnOnce(&mut Vec<Entry>) -> R) -> R {
    f(&mut LIST.lock().unwrap_or_else(|e| e.into_inner()))
}

pub fn open(key: u64, id: Option<String>, name: Option<String>, ip: String, stream: Option<TcpStream>) {
    with(|l| {
        l.retain(|e| e.key != key);
        l.push(Entry { key, info: ClientInfo { key, id, name, ip, display: None, battery: None, charging: None }, stream, legacy: false, count: 0, extra: Vec::new() });
    });
}

static NEXT_LEGACY: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1 << 40);

pub struct Legacy {
    ip: String,
}

impl Drop for Legacy {
    fn drop(&mut self) {
        with(|l| {
            if let Some(i) = l.iter().position(|e| e.legacy && e.info.ip == self.ip) {
                l[i].count = l[i].count.saturating_sub(1);
                if l[i].count == 0 {
                    l.remove(i);
                }
            }
        });
    }
}

pub fn legacy_open(conn: &TcpStream) -> Option<Legacy> {
    let ip = conn.peer_addr().ok()?.ip();
    if ip.is_loopback() {
        return None;
    }
    let ip = ip.to_string();
    let clone = conn.try_clone().ok();
    with(|l| {
        if l.iter().any(|e| !e.legacy && e.info.ip == ip) {
            return None;
        }
        if let Some(e) = l.iter_mut().find(|e| e.legacy && e.info.ip == ip) {
            e.count += 1;
            e.extra.extend(clone);
        } else {
            let key = NEXT_LEGACY.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let info = ClientInfo { key, id: None, name: Some("Unknown device".into()), ip: ip.clone(), display: None, battery: None, charging: None };
            l.push(Entry { key, info, stream: clone, legacy: true, count: 1, extra: Vec::new() });
        }
        Some(Legacy { ip })
    })
}

pub fn close(key: u64) {
    with(|l| l.retain(|e| e.key != key));
}

pub fn set_display(key: u64, idx: usize) {
    with(|l| {
        if let Some(e) = l.iter_mut().find(|e| e.key == key) {
            e.info.display = Some(idx);
        }
    });
}

pub fn set_battery(key: u64, battery: Option<u8>, charging: Option<bool>) {
    with(|l| {
        if let Some(e) = l.iter_mut().find(|e| e.key == key) {
            e.info.battery = battery;
            e.info.charging = charging;
        }
    });
}

pub fn snapshot() -> Vec<ClientInfo> {
    with(|l| l.iter().map(|e| e.info.clone()).collect())
}

pub fn kick(key: u64) -> bool {
    let extra: Vec<TcpStream> = with(|l| l.iter().find(|e| e.key == key && e.legacy).map(|e| e.extra.iter().filter_map(|s| s.try_clone().ok()).collect()).unwrap_or_default());
    for s in extra {
        let _ = s.shutdown(Shutdown::Both);
    }
    let stream = with(|l| l.iter().find(|e| e.key == key).and_then(|e| e.stream.as_ref().and_then(|s| s.try_clone().ok())));
    match stream {
        Some(mut s) => {
            let _ = s.write_all(b"DISCONNECT,KICKED\n");
            let _ = s.shutdown(Shutdown::Both);
            true
        }
        None => false,
    }
}

pub fn parse_battery(line: &str) -> Option<(Option<u8>, Option<bool>)> {
    let mut p = line.trim().split(',');
    if p.next()?.trim() != "BATTERY" {
        return None;
    }
    let pct = p.next().and_then(|v| v.trim().parse::<i64>().ok()).filter(|v| (0..=100).contains(v)).map(|v| v as u8);
    let chg = match p.next().map(|v| v.trim()) {
        Some("1") => Some(true),
        Some("0") => Some(false),
        _ => None,
    };
    Some((pct, chg))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn battery_lines() {
        assert_eq!(parse_battery("BATTERY,85,1"), Some((Some(85), Some(true))));
        assert_eq!(parse_battery(" BATTERY,0,0 "), Some((Some(0), Some(false))));
        assert_eq!(parse_battery("BATTERY,-1,1"), Some((None, Some(true))));
        assert_eq!(parse_battery("BATTERY,101,"), Some((None, None)));
        assert_eq!(parse_battery("BATTERY,abc"), Some((None, None)));
        assert_eq!(parse_battery("BATTERY"), Some((None, None)));
        assert_eq!(parse_battery("RES,1,2"), None);
    }

    #[test]
    fn legacy_device() {
        use std::net::{TcpListener, TcpStream};
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let c = TcpStream::connect(l.local_addr().unwrap()).unwrap();
        let (s, _) = l.accept().unwrap();
        assert!(legacy_open(&s).is_none());
        drop(c);
    }

    #[test]
    fn registry() {
        let k = 9_000_001;
        open(k, Some("dev-12345678".into()), None, "10.0.0.2".into(), None);
        assert!(snapshot().iter().any(|c| c.key == k && c.name.is_none() && c.display.is_none()));
        set_display(k, 2);
        set_battery(k, Some(40), Some(false));
        let c = snapshot().into_iter().find(|c| c.key == k).unwrap();
        assert_eq!((c.display, c.battery, c.charging), (Some(2), Some(40), Some(false)));
        assert!(!kick(k));
        close(k);
        assert!(snapshot().iter().all(|c| c.key != k));
    }
}
