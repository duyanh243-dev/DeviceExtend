//! Hỏi người dùng một câu có/không hoặc thử lại/bỏ qua.
//! Có giao diện đồ hoạ: hiện hộp thoại (chặn luồng gọi tới khi người dùng chọn). Không thì hỏi ngay trên console.
use std::io::{BufRead, IsTerminal, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// Hộp thoại thường
    Dialog,
    /// Yêu cầu kết nối từ thiết bị: giao diện hiện ở Dashboard (tự chuyển về đó)
    Connect,
}

pub struct Request {
    pub kind: Kind,
    /// Bên hỏi đã bỏ cuộc (hết giờ / thiết bị ngắt kết nối): giao diện nên đóng câu hỏi
    pub cancel: Arc<AtomicBool>,
    pub deadline: Option<Instant>,
    pub title: String,
    pub body: String,
    pub buttons: Vec<String>,
    pub reply: Sender<usize>,
}

static GUI: OnceLock<Mutex<Sender<Request>>> = OnceLock::new();
static WAKE: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();

/// Giao diện đăng ký kênh nhận câu hỏi, cùng hàm đánh thức cửa sổ (hiện cửa sổ nếu đang ẩn dưới khay).
pub fn register_gui(wake: Box<dyn Fn() + Send + Sync>) -> Receiver<Request> {
    let (tx, rx) = channel();
    let _ = GUI.set(Mutex::new(tx));
    let _ = WAKE.set(wake);
    rx
}

pub fn gui_active() -> bool {
    GUI.get().is_some()
}

/// Có ai để hỏi không (giao diện hoặc console thật)?
pub fn interactive() -> bool {
    gui_active() || (crate::logbuf::console_on() && std::io::stdin().is_terminal())
}

/// Hỏi chọn một trong `buttons`; trả về chỉ số được chọn. Console: gõ chữ cái đầu của nút; Enter = `default`.
pub fn choose(title: &str, body: &str, buttons: &[&str], default: usize) -> usize {
    if let Some(tx) = GUI.get() {
        let (reply, rx) = channel();
        let req = Request { kind: Kind::Dialog, cancel: Arc::new(AtomicBool::new(false)), deadline: None, title: title.into(), body: body.into(), buttons: buttons.iter().map(|s| s.to_string()).collect(), reply };
        if tx.lock().map(|t| t.send(req).is_ok()).unwrap_or(false) {
            if let Some(w) = WAKE.get() {
                w();
            }
            return rx.recv().unwrap_or(default);
        }
        return default;
    }
    println!("{body}");
    let hint: Vec<String> = buttons
        .iter()
        .enumerate()
        .map(|(i, b)| if i == default { b.to_uppercase() } else { b.to_lowercase() })
        .collect();
    loop {
        print_prompt(&format!("[{title}] {}: ", hint.join("/")));
        let mut s = String::new();
        if std::io::stdin().lock().read_line(&mut s).unwrap_or(0) == 0 {
            return default;
        }
        if let Some(i) = match_answer(&s, buttons, default) {
            return i;
        }
        println!("Please answer with the first letter of one of the choices.");
    }
}

/// Kết quả hỏi người dùng có cho thiết bị kết nối không.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Decision {
    Allow,
    /// Cho phép và ghi nhớ thiết bị
    Always,
    Deny,
    Timeout,
    /// Thiết bị ngắt kết nối trong lúc chờ
    Cancelled,
    /// Không có giao diện và không có console để hỏi
    NoUi,
}

/// Hỏi có cho thiết bị `name` (địa chỉ `ip`) kết nối không. `closed` cho biết thiết bị đã ngắt kết nối chưa.
pub fn ask_connect(name: &str, ip: &str, closed: &dyn Fn() -> bool, timeout: Duration) -> Decision {
    let body = format!("{name} wants to connect from {ip}.");
    if let Some(tx) = GUI.get() {
        let (reply, rx) = channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let deadline = Instant::now() + timeout;
        let req = Request {
            kind: Kind::Connect,
            cancel: cancel.clone(),
            deadline: Some(deadline),
            title: "Connection request".into(),
            body,
            buttons: vec!["Allow".into(), "Always allow".into(), "Deny".into()],
            reply,
        };
        if !tx.lock().map(|t| t.send(req).is_ok()).unwrap_or(false) {
            return Decision::NoUi;
        }
        if let Some(w) = WAKE.get() {
            w();
        }
        loop {
            match rx.recv_timeout(Duration::from_millis(300)) {
                Ok(0) => return Decision::Allow,
                Ok(1) => return Decision::Always,
                Ok(_) => return Decision::Deny,
                Err(RecvTimeoutError::Disconnected) => return Decision::Deny,
                Err(RecvTimeoutError::Timeout) => {
                    if closed() {
                        cancel.store(true, Ordering::Relaxed);
                        return Decision::Cancelled;
                    }
                    if Instant::now() >= deadline {
                        cancel.store(true, Ordering::Relaxed);
                        return Decision::Timeout;
                    }
                }
            }
        }
    }
    if interactive() {
        return match choose("Connection request", &body, &["Allow", "Always", "Deny"], 2) {
            0 => Decision::Allow,
            1 => Decision::Always,
            _ => Decision::Deny,
        };
    }
    Decision::NoUi
}

fn print_prompt(text: &str) {
    std::print!("{text}");
    let _ = std::io::stdout().flush();
}

/// Khớp câu trả lời gõ tay với danh sách nút (chữ cái đầu hoặc cả từ, không phân biệt hoa thường). Rỗng = mặc định.
pub fn match_answer(s: &str, buttons: &[&str], default: usize) -> Option<usize> {
    let t = s.trim().to_lowercase();
    if t.is_empty() {
        return Some(default);
    }
    buttons.iter().position(|b| {
        let b = b.to_lowercase();
        b == t || b.chars().next().map(|c| t.len() == c.len_utf8() && t.starts_with(c)).unwrap_or(false)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_answers() {
        let b = ["Yes", "No"];
        assert_eq!(match_answer("y", &b, 1), Some(0));
        assert_eq!(match_answer("NO\r\n", &b, 0), Some(1));
        assert_eq!(match_answer("", &b, 1), Some(1));
        assert_eq!(match_answer("maybe", &b, 1), None);
        assert_eq!(match_answer("yy", &b, 1), None);
    }
}
