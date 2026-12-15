//! Bảo mật kết nối: mã PIN (thử thách HMAC-SHA256, PIN không bao giờ đi qua mạng) và xác nhận trên máy tính.
//! Luồng bắt tay nằm ở kênh điều khiển (cổng 1218, xem session_ctl.rs và rust/SECURITY.md); sau khi được chấp nhận,
//! địa chỉ IP của thiết bị được ghi nhận, và các cổng còn lại (video, âm thanh, chuột, phím, cảm ứng) chỉ nhận kết nối từ IP đó.
use std::collections::HashMap;
use std::net::{IpAddr, TcpStream};
use std::sync::Mutex;
use std::time::{Duration, Instant};

// ---- SHA-256 / HMAC (không dùng crate ngoài) -------------------------------------------------------------------------
const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
    0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
    0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
    0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

pub fn sha256(data: &[u8]) -> [u8; 32] {
    let mut h: [u32; 8] = [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&((data.len() as u64) * 8).to_be_bytes());
    for chunk in msg.chunks(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([chunk[4 * i], chunk[4 * i + 1], chunk[4 * i + 2], chunk[4 * i + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let mut v = h;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let ch = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let t1 = v[7].wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let t2 = s0.wrapping_add(maj);
            v[7] = v[6];
            v[6] = v[5];
            v[5] = v[4];
            v[4] = v[3].wrapping_add(t1);
            v[3] = v[2];
            v[2] = v[1];
            v[1] = v[0];
            v[0] = t1.wrapping_add(t2);
        }
        for i in 0..8 {
            h[i] = h[i].wrapping_add(v[i]);
        }
    }
    let mut out = [0u8; 32];
    for i in 0..8 {
        out[4 * i..4 * i + 4].copy_from_slice(&h[i].to_be_bytes());
    }
    out
}

pub fn hmac_sha256(key: &[u8], msg: &[u8]) -> [u8; 32] {
    let mut k = if key.len() > 64 { sha256(key).to_vec() } else { key.to_vec() };
    k.resize(64, 0);
    let mut inner: Vec<u8> = k.iter().map(|b| b ^ 0x36).collect();
    inner.extend_from_slice(msg);
    let ih = sha256(&inner);
    let mut outer: Vec<u8> = k.iter().map(|b| b ^ 0x5c).collect();
    outer.extend_from_slice(&ih);
    sha256(&outer)
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

pub fn random_bytes(n: usize) -> Vec<u8> {
    let mut buf = vec![0u8; n];
    #[cfg(windows)]
    {
        #[link(name = "advapi32")]
        extern "system" {
            fn SystemFunction036(buf: *mut u8, len: u32) -> u8; // RtlGenRandom
        }
        if unsafe { SystemFunction036(buf.as_mut_ptr(), n as u32) } != 0 {
            return buf;
        }
    }
    #[cfg(unix)]
    {
        use std::io::Read;
        if std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut buf)).is_ok() {
            return buf;
        }
    }
    // dự phòng (hiếm): trộn thời gian và địa chỉ
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let mut seed = sha256(&[t.to_le_bytes().as_slice(), &(&buf as *const _ as usize).to_le_bytes()].concat()).to_vec();
    while seed.len() < n {
        seed.extend_from_slice(&sha256(&seed));
    }
    seed.truncate(n);
    seed
}

// ---- Giao thức bắt tay (phần thuần, có test) --------------------------------------------------------------------------
/// Làm sạch id/tên thiết bị gửi lên: bỏ ký tự điều khiển và dấu phẩy, cắt độ dài.
pub fn clean(s: &str, max: usize) -> String {
    s.chars().filter(|c| !c.is_control() && *c != ',').take(max).collect::<String>().trim().to_string()
}

fn valid_id(id: &str) -> bool {
    (8..=64).contains(&id.len()) && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// `HELLO,<device_id>,<device_name>` -> (id, name)
pub fn parse_hello(line: &str) -> Option<(String, String)> {
    let mut it = line.trim().splitn(3, ',');
    if it.next()? != "HELLO" {
        return None;
    }
    let id = it.next()?.trim().to_string();
    if !valid_id(&id) {
        return None;
    }
    let name = clean(it.next().unwrap_or(""), 40);
    Some((id, if name.is_empty() { "Unknown device".into() } else { name }))
}

/// `AUTH,<hmac_hex>` -> hmac_hex (rỗng khi không có PIN)
pub fn parse_auth(line: &str) -> Option<String> {
    let mut it = line.trim().splitn(2, ',');
    if it.next()? != "AUTH" {
        return None;
    }
    Some(it.next().unwrap_or("").trim().to_lowercase())
}

pub fn new_nonce() -> String {
    hex(&random_bytes(16))
}

/// Giá trị đúng của AUTH: hex(HMAC-SHA256(khoá = PIN, thông điệp = nonce + ":" + device_id))
pub fn expected_mac(pin: &str, nonce: &str, device_id: &str) -> String {
    hex(&hmac_sha256(pin.as_bytes(), format!("{nonce}:{device_id}").as_bytes()))
}

pub fn verify(pin: &str, nonce: &str, device_id: &str, mac: &str) -> bool {
    if pin.is_empty() {
        return true;
    }
    ct_eq(expected_mac(pin, nonce, device_id).as_bytes(), mac.as_bytes())
}

/// PIN hợp lệ: rỗng (không dùng PIN) hoặc 4-8 chữ số
pub fn valid_pin(p: &str) -> bool {
    p.is_empty() || ((4..=8).contains(&p.len()) && p.chars().all(|c| c.is_ascii_digit()))
}

// ---- Trạng thái ---------------------------------------------------------------------------------------------------------
struct State {
    enabled: bool,
    pin: String,
    trusted: Vec<String>,
    rejected: Vec<String>,
    names: Vec<(String, String)>,
    approve_secs: u64,
    authorized: HashMap<IpAddr, usize>,
    fails: HashMap<IpAddr, (u32, Option<Instant>)>,
}

static ST: Mutex<Option<State>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    let mut g = ST.lock().unwrap_or_else(|e| e.into_inner());
    let s = g.get_or_insert_with(|| {
        let c = crate::config::get();
        State {
            enabled: c.boolean("security", "enabled", true),
            pin: c.str("security", "pin", "").trim().to_string(),
            trusted: parse_list(&c.str("security", "trusted_devices", "")),
            rejected: parse_list(&c.str("security", "rejected_devices", "")),
            names: parse_names(&c.str("security", "device_names", "")),
            approve_secs: c.num("security", "approve_timeout", 30u64).clamp(5, 300),
            authorized: HashMap::new(),
            fails: HashMap::new(),
        }
    });
    f(s)
}

static STRICT_LOOPBACK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Chỉ dùng khi test: bắt cả kết nối từ chính máy này cũng phải bắt tay.
#[cfg(test)]
pub fn set_strict_loopback(on: bool) {
    STRICT_LOOPBACK.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Kết nối điều khiển từ `ip` có phải bắt tay PIN/xác nhận không? (máy này tự kết nối, vd. công cụ debug, thì không)
pub fn needs_auth(ip: Option<IpAddr>) -> bool {
    if !enabled() {
        return false;
    }
    match ip {
        Some(a) if a.is_loopback() => STRICT_LOOPBACK.load(std::sync::atomic::Ordering::Relaxed),
        _ => true,
    }
}

pub fn enabled() -> bool {
    with(|s| s.enabled)
}
pub fn set_enabled(on: bool) {
    with(|s| s.enabled = on)
}
pub fn pin() -> String {
    with(|s| s.pin.clone())
}
pub fn set_pin(p: &str) {
    with(|s| s.pin = p.to_string())
}
pub fn approve_timeout() -> Duration {
    Duration::from_secs(with(|s| s.approve_secs))
}
pub fn is_trusted(id: &str) -> bool {
    with(|s| s.trusted.iter().any(|t| t == id))
}

pub fn is_rejected(id: &str) -> bool {
    with(|s| s.rejected.iter().any(|t| t == id))
}

fn parse_list(s: &str) -> Vec<String> {
    s.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
}

/// "id=tên|id=tên" -> [(id, tên)]
pub fn parse_names(s: &str) -> Vec<(String, String)> {
    s.split('|')
        .filter_map(|p| {
            let (i, n) = p.split_once('=')?;
            let i = i.trim();
            if i.is_empty() { None } else { Some((i.to_string(), n.trim().to_string())) }
        })
        .collect()
}

pub fn fmt_names(v: &[(String, String)]) -> String {
    v.iter().map(|(i, n)| format!("{i}={n}")).collect::<Vec<_>>().join("|")
}

/// Bỏ những ký tự làm hỏng định dạng trong config.cfg
fn clean_name(n: &str) -> String {
    n.chars().map(|c| if matches!(c, '|' | '=' | ',' | '#' | ';') || c.is_control() { ' ' } else { c }).collect::<String>().trim().to_string()
}

/// Ghi danh sách thiết bị (đã tin cậy / đã chặn / tên) vào config.cfg.
fn persist() {
    let (t, r, n) = with(|s| (s.trusted.join(","), s.rejected.join(","), fmt_names(&s.names)));
    for (k, v) in [("trusted_devices", t), ("rejected_devices", r), ("device_names", n)] {
        if let Err(e) = crate::config::set_value("security", k, &v) {
            println!("[security] could not save {k} to config.cfg: {e}");
        }
    }
}

fn remember_name(s: &mut State, id: &str, name: &str) {
    let name = clean_name(name);
    if name.is_empty() {
        return;
    }
    match s.names.iter_mut().find(|(i, _)| i == id) {
        Some(e) => e.1 = name,
        None => s.names.push((id.to_string(), name)),
    }
}

/// Ghi nhớ thiết bị ("Always allow") vào config.cfg.
pub fn trust(id: &str, name: &str) {
    with(|s| {
        s.rejected.retain(|t| t != id);
        if !s.trusted.iter().any(|t| t == id) {
            s.trusted.push(id.to_string());
        }
        remember_name(s, id, name);
    });
    persist();
}

/// Một thiết bị trong "Devices list".
#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub allowed: bool,
}

pub fn devices() -> Vec<Device> {
    with(|s| {
        let name = |id: &str| s.names.iter().find(|(i, _)| i == id).map(|(_, n)| n.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| "Unknown device".to_string());
        let mut v: Vec<Device> = s.trusted.iter().map(|i| Device { id: i.clone(), name: name(i), allowed: true }).collect();
        v.extend(s.rejected.iter().map(|i| Device { id: i.clone(), name: name(i), allowed: false }));
        v
    })
}

/// Đổi trạng thái một thiết bị: "allowed" | "rejected" | "remove". Trả về false nếu hành động không hợp lệ.
pub fn set_device(id: &str, action: &str) -> bool {
    if !matches!(action, "allowed" | "rejected" | "remove") {
        return false;
    }
    with(|s| {
        s.trusted.retain(|t| t != id);
        s.rejected.retain(|t| t != id);
        match action {
            "allowed" => s.trusted.push(id.to_string()),
            "rejected" => s.rejected.push(id.to_string()),
            _ => s.names.retain(|(i, _)| i != id),
        }
    });
    persist();
    true
}

pub fn authorize(ip: IpAddr) {
    with(|s| *s.authorized.entry(ip).or_insert(0) += 1);
}

pub fn revoke(ip: IpAddr) {
    with(|s| {
        if let Some(n) = s.authorized.get_mut(&ip) {
            if *n <= 1 {
                s.authorized.remove(&ip);
            } else {
                *n -= 1;
            }
        }
    });
}

pub fn is_authorized(ip: IpAddr) -> bool {
    with(|s| ip.is_loopback() || s.authorized.contains_key(&ip))
}

/// Dùng ở nơi nhận kết nối của các cổng dữ liệu: true = cho vào.
pub fn allow(conn: &TcpStream, tag: &str) -> bool {
    if !enabled() {
        return true;
    }
    match conn.peer_addr() {
        Ok(a) if is_authorized(a.ip()) => true,
        Ok(a) => {
            println!("{tag} Rejected {}: this device has not been approved (connect through the control port first)", a.ip());
            false
        }
        Err(_) => false,
    }
}

const MAX_FAILS: u32 = 5;
const LOCK_SECS: u64 = 60;

pub fn locked(ip: IpAddr) -> bool {
    with(|s| matches!(s.fails.get(&ip), Some((_, Some(t))) if *t > Instant::now()))
}

/// Ghi nhận một lần sai PIN. Trả về true nếu IP vừa bị khoá.
pub fn fail(ip: IpAddr) -> bool {
    with(|s| {
        let e = s.fails.entry(ip).or_insert((0, None));
        e.0 += 1;
        if e.0 >= MAX_FAILS {
            *e = (0, Some(Instant::now() + Duration::from_secs(LOCK_SECS)));
            true
        } else {
            false
        }
    })
}

pub fn succeeded(ip: IpAddr) {
    with(|s| {
        s.fails.remove(&ip);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_vectors() {
        assert_eq!(hex(&sha256(b"abc")), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(hex(&sha256(b"")), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        let long = vec![b'a'; 1000];
        assert_eq!(hex(&sha256(&long)), "41edece42d63e8d9bf515a9ba6932e1c20cbc9f5a5d134645adb5db1b9737ea3");
    }

    #[test]
    fn hmac_vectors() {
        // RFC 4231, test case 2
        assert_eq!(hex(&hmac_sha256(b"Jefe", b"what do ya want for nothing?")), "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843");
        // khoá dài hơn 64 byte (RFC 4231, test case 6)
        let key = vec![0xaau8; 131];
        assert_eq!(
            hex(&hmac_sha256(&key, b"Test Using Larger Than Block-Size Key - Hash Key First")),
            "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54"
        );
    }

    #[test]
    fn handshake_parsing() {
        assert_eq!(parse_hello("HELLO,abcd1234efgh,Pixel 7\r\n"), Some(("abcd1234efgh".into(), "Pixel 7".into())));
        assert_eq!(parse_hello("HELLO,abcd1234efgh,").unwrap().1, "Unknown device");
        assert_eq!(parse_hello("HELLO,abcd1234efgh,A,B").unwrap().1, "AB"); // dấu phẩy trong tên bị loại
        assert_eq!(parse_hello("HELLO,short,x"), None);
        assert_eq!(parse_hello("HELLO,bad id with spaces,x"), None);
        assert_eq!(parse_hello("RES,1,2"), None);
        assert_eq!(parse_auth("AUTH,ABCDEF\n"), Some("abcdef".into()));
        assert_eq!(parse_auth("AUTH,"), Some(String::new()));
        assert_eq!(parse_auth("HELLO,x"), None);
    }

    #[test]
    fn pin_challenge_roundtrip() {
        let nonce = new_nonce();
        assert_eq!(nonce.len(), 32);
        assert_ne!(nonce, new_nonce());
        let mac = expected_mac("123456", &nonce, "device-0001");
        assert!(verify("123456", &nonce, "device-0001", &mac));
        assert!(!verify("123457", &nonce, "device-0001", &mac));
        assert!(!verify("123456", &nonce, "device-0002", &mac));
        assert!(!verify("123456", "0".repeat(32).as_str(), "device-0001", &mac));
        assert!(verify("", &nonce, "x", "")); // không đặt PIN
    }

    #[test]
    fn documented_example_matches() {
        assert_eq!(
            expected_mac("1234", "00112233445566778899aabbccddeeff", "device-0001"),
            "2edd2a6410f326c959ec90ed94aa342f00aed2a509ca7efeeee96edd86dd4fa0"
        );
    }

    #[test]
    fn pin_rules() {
        assert!(valid_pin(""));
        assert!(valid_pin("1234"));
        assert!(valid_pin("12345678"));
        assert!(!valid_pin("123"));
        assert!(!valid_pin("123456789"));
        assert!(!valid_pin("12a4"));
    }

    #[test]
    fn lockout_after_repeated_failures() {
        let ip: IpAddr = "10.9.9.9".parse().unwrap();
        for _ in 0..4 {
            assert!(!fail(ip));
        }
        assert!(!locked(ip));
        assert!(fail(ip));
        assert!(locked(ip));
        succeeded(ip);
        assert!(!locked(ip));
    }

    #[test]
    fn authorization_by_ip() {
        let ip: IpAddr = "10.8.8.8".parse().unwrap();
        assert!(!is_authorized(ip));
        authorize(ip);
        authorize(ip);
        revoke(ip);
        assert!(is_authorized(ip));
        revoke(ip);
        assert!(!is_authorized(ip));
        assert!(is_authorized("127.0.0.1".parse().unwrap()));
    }

    #[test]
    fn device_list_roundtrip() {
        let id = format!("list-test-{}", &new_nonce()[..8]);
        assert_eq!(parse_names("a=Pixel 7|b=Tab"), vec![("a".to_string(), "Pixel 7".to_string()), ("b".to_string(), "Tab".to_string())]);
        assert_eq!(clean_name("A|B=C,D#E;F"), "A B C D E F");
        trust(&id, "My|Phone");
        let d = devices().into_iter().find(|d| d.id == id).unwrap();
        assert!(d.allowed && d.name == "My Phone" && is_trusted(&id) && !is_rejected(&id));
        assert!(set_device(&id, "rejected"));
        let d = devices().into_iter().find(|d| d.id == id).unwrap();
        assert!(!d.allowed && d.name == "My Phone" && !is_trusted(&id) && is_rejected(&id));
        assert!(!set_device(&id, "bogus"));
        assert!(set_device(&id, "allowed") && is_trusted(&id));
        assert!(set_device(&id, "remove"));
        assert!(devices().into_iter().all(|d| d.id != id));
        let t = std::fs::read_to_string(crate::config::expected_path().unwrap()).unwrap_or_default();
        assert!(!t.contains(&id), "removed device must not stay in config.cfg");
    }
}
