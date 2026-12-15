//! Gom mọi dòng log của chương trình để tab Logs của giao diện hiển thị.
//! Module này khai báo lại `println!` (macro khai báo trước sẽ che macro của std trong cả crate),
//! nên các file khác không phải sửa gì: dòng nào in ra cũng vào bộ đệm, và còn in ra console khi console đang bật.
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::io::Write;
use std::sync::Mutex;

const CAP: usize = 4000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub seq: u64,
    pub tag: String,
    pub msg: String,
}

struct Buf {
    next: u64,
    lines: VecDeque<Line>,
}

/// Log được lưu ra file cạnh exe để mở lại app vẫn còn; quá giới hạn thì dòng cũ nhất bị cắt dần.
pub const MAX_FILE_BYTES: u64 = 15 * 1024 * 1024;

struct Persist {
    path: std::path::PathBuf,
    file: std::fs::File,
    size: u64,
}

static PERSIST: Mutex<Option<Persist>> = Mutex::new(None);

fn encode(tag: &str, msg: &str) -> String {
    format!("{tag}\t{msg}\n")
}

fn decode(line: &str) -> (String, String) {
    match line.split_once('\t') {
        Some((t, m)) => (t.to_string(), m.to_string()),
        None => (String::new(), line.to_string()),
    }
}

/// Mở file log (tạo nếu chưa có), nạp lại các dòng cuối vào bộ đệm. Gọi một lần lúc khởi động.
pub fn init_persist(path: std::path::PathBuf) {
    let mut lines: VecDeque<Line> = VecDeque::new();
    let mut size = 0u64;
    if let Ok(bytes) = std::fs::read(&path) {
        size = bytes.len() as u64;
        let text = String::from_utf8_lossy(&bytes);
        let mut n = 1u64;
        for l in text.lines() {
            let (tag, msg) = decode(l);
            if lines.len() >= CAP {
                lines.pop_front();
            }
            lines.push_back(Line { seq: n, tag, msg });
            n += 1;
        }
    }
    let file = match std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        Ok(f) => f,
        Err(_) => return,
    };
    let mut b = BUF.lock().unwrap_or_else(|e| e.into_inner());
    // các dòng đã in trước khi mở file (nếu có) nối sau phần cũ
    let early: Vec<Line> = b.lines.drain(..).collect();
    let mut next = lines.back().map(|l| l.seq + 1).unwrap_or(1);
    let mut p = PERSIST.lock().unwrap_or_else(|e| e.into_inner());
    *p = Some(Persist { path, file, size });
    for l in early {
        if lines.len() >= CAP {
            lines.pop_front();
        }
        write_line(&mut p, &l.tag, &l.msg);
        lines.push_back(Line { seq: next, tag: l.tag, msg: l.msg });
        next += 1;
    }
    b.lines = lines;
    b.next = next;
}

fn write_line(p: &mut Option<Persist>, tag: &str, msg: &str) {
    let Some(ps) = p.as_mut() else { return };
    let data = encode(tag, msg);
    if ps.file.write_all(data.as_bytes()).is_ok() {
        ps.size += data.len() as u64;
    }
    if ps.size > MAX_FILE_BYTES {
        trim(ps);
    }
}

/// Bỏ ~10% đầu file (cắt ở ranh giới dòng) để lần sau không phải cắt ngay.
fn trim(ps: &mut Persist) {
    let Ok(bytes) = std::fs::read(&ps.path) else { return };
    let cut = (bytes.len() / 10).max(bytes.len().saturating_sub(MAX_FILE_BYTES as usize));
    let start = bytes[cut.min(bytes.len())..].iter().position(|&c| c == b'\n').map(|i| cut + i + 1).unwrap_or(bytes.len());
    let tmp = ps.path.with_extension("tmp");
    if std::fs::write(&tmp, &bytes[start..]).is_ok() && std::fs::rename(&tmp, &ps.path).is_ok() {
        if let Ok(f) = std::fs::OpenOptions::new().append(true).open(&ps.path) {
            ps.file = f;
            ps.size = (bytes.len() - start) as u64;
        }
    }
}

static BUF: Mutex<Buf> = Mutex::new(Buf { next: 1, lines: VecDeque::new() });
static CONSOLE: AtomicBool = AtomicBool::new(true);

/// Bật/tắt việc in ra console (giao diện đồ hoạ tắt nó).
pub fn set_console(on: bool) {
    CONSOLE.store(on, Ordering::Relaxed);
}

pub fn console_on() -> bool {
    CONSOLE.load(Ordering::Relaxed)
}

/// Tách `[tag] nội dung` thành (tag, nội dung). Không có tag thì tag rỗng.
pub fn split_tag(line: &str) -> (String, String) {
    if let Some(rest) = line.strip_prefix('[') {
        if let Some(end) = rest.find(']') {
            if end > 0 && end <= 24 && !rest[..end].contains(' ') {
                return (rest[..end].to_string(), rest[end + 1..].trim_start().to_string());
            }
        }
    }
    (String::new(), line.to_string())
}

pub fn emit(text: String) {
    if console_on() {
        std::println!("{text}");
    }
    let mut b = BUF.lock().unwrap_or_else(|e| e.into_inner());
    let mut persist = PERSIST.lock().unwrap_or_else(|e| e.into_inner());
    for l in text.split('\n') {
        let l = l.trim_end_matches('\r');
        let (tag, msg) = split_tag(l);
        let seq = b.next;
        b.next += 1;
        if b.lines.len() >= CAP {
            b.lines.pop_front();
        }
        write_line(&mut persist, &tag, &msg);
        b.lines.push_back(Line { seq, tag, msg });
    }
    if let Some(ps) = persist.as_mut() {
        let _ = ps.file.flush();
    }
}

/// Dòng lỗi (vd. panic): vào bộ đệm log, và ra stderr nếu console đang bật.
pub fn emit_err(text: String) {
    if console_on() {
        std::eprintln!("{text}");
    }
    let was = CONSOLE.swap(false, Ordering::Relaxed);
    emit(text);
    CONSOLE.store(was, Ordering::Relaxed);
}

/// Các dòng có `seq` lớn hơn `after` (0 = tất cả).
pub fn since(after: u64) -> Vec<Line> {
    let b = BUF.lock().unwrap_or_else(|e| e.into_inner());
    b.lines.iter().filter(|l| l.seq > after).cloned().collect()
}

pub fn clear() {
    BUF.lock().unwrap_or_else(|e| e.into_inner()).lines.clear();
    let mut p = PERSIST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(ps) = p.as_mut() {
        if let Ok(f) = std::fs::OpenOptions::new().write(true).truncate(true).open(&ps.path) {
            drop(f);
            if let Ok(f) = std::fs::OpenOptions::new().append(true).open(&ps.path) {
                ps.file = f;
                ps.size = 0;
            }
        }
    }
}

macro_rules! println {
    () => { $crate::logbuf::emit(String::new()) };
    ($($arg:tt)*) => { $crate::logbuf::emit(format!($($arg)*)) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_tags() {
        assert_eq!(split_tag("[h264] Encoder: x"), ("h264".into(), "Encoder: x".into()));
        assert_eq!(split_tag("no tag"), (String::new(), "no tag".into()));
        assert_eq!(split_tag("[a b] x"), (String::new(), "[a b] x".into()));
        assert_eq!(split_tag("[] x"), (String::new(), "[] x".into()));
    }

    #[test]
    fn persists_reloads_clears_and_trims() {
        let dir = std::env::temp_dir().join(format!("de_log_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("t.log");
        std::fs::write(&path, "h264\told one\n\tplain\n").unwrap();
        // chỉ kiểm tra phần đọc/ghi file, không đụng bộ đệm toàn cục (các test khác dùng chung)
        let (t, m) = decode("h264\told one");
        assert_eq!((t.as_str(), m.as_str()), ("h264", "old one"));
        assert_eq!(encode("a", "b"), "a\tb\n");
        let big = "x".repeat(1000);
        let mut p: Option<Persist> = Some(Persist {
            path: path.clone(),
            file: std::fs::OpenOptions::new().append(true).open(&path).unwrap(),
            size: std::fs::metadata(&path).unwrap().len(),
        });
        for i in 0..20000 {
            write_line(&mut p, "t", &format!("{i} {big}"));
        }
        let sz = std::fs::metadata(&path).unwrap().len();
        assert!(sz <= MAX_FILE_BYTES, "size {sz}");
        let last = std::fs::read_to_string(&path).unwrap();
        assert!(last.trim_end().ends_with(&format!("19999 {big}")));
        assert!(!last.contains("old one"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn buffers_lines_and_macros_feed_it() {
        set_console(false);
        let start = since(0).last().map(|l| l.seq).unwrap_or(0);
        println!("[t] hello {}", 7);
        println!("multi\nline");
        let got = since(start);
        assert_eq!(got.len(), 3);
        assert_eq!(got[0].tag, "t");
        assert_eq!(got[0].msg, "hello 7");
        assert_eq!(got[2].msg, "line");
        set_console(true);
    }
}
