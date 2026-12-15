//! Trạng thái chạy dùng chung cho giao diện (Dashboard). Mọi hàm đều rẻ và an toàn gọi từ luồng nào cũng được.
use std::sync::Mutex;
use std::time::Instant;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Plugin {
    Ffmpeg,
    Idd,
}

impl Plugin {
    pub const ALL: [Plugin; 2] = [Plugin::Ffmpeg, Plugin::Idd];
    pub fn id(self) -> &'static str {
        match self {
            Plugin::Ffmpeg => "ffmpeg",
            Plugin::Idd => "idd",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Plugin::Ffmpeg => "FFmpeg Plugin",
            Plugin::Idd => "Virtual Display Driver",
        }
    }
    fn idx(self) -> usize {
        self as usize
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Phase {
    /// Không hiện gì (đã có sẵn, kiểm tra ngầm)
    Hidden,
    /// Đang tải/cài
    Busy,
    /// Vừa tải/cài xong (giao diện hiện vài giây rồi mờ dần)
    Ready(Instant),
    Error,
}

#[derive(Clone, Debug)]
pub struct PluginState {
    pub plugin: Plugin,
    pub phase: Phase,
    pub text: String,
    /// 0.0..=1.0, None = chưa biết tổng (thanh chạy vô định)
    pub progress: Option<f32>,
    pub speed: String,
}

#[derive(Clone, Debug)]
pub struct Status {
    pub started: Instant,
    /// "Starting" | "Waiting for device" | "Connected"
    pub state: &'static str,
    pub resolution: Option<(i64, i64)>,
    /// Tên thiết bị đang kết nối
    pub device: Option<String>,
    pub plugins: Vec<PluginState>,
}

static S: Mutex<Option<Status>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut Status) -> R) -> R {
    let mut g = S.lock().unwrap_or_else(|e| e.into_inner());
    let s = g.get_or_insert_with(|| Status {
        started: Instant::now(),
        state: "Starting",
        resolution: None,
        device: None,
        plugins: Plugin::ALL
            .iter()
            .map(|&plugin| PluginState { plugin, phase: Phase::Hidden, text: String::new(), progress: None, speed: "—".into() })
            .collect(),
    });
    f(s)
}

pub fn snapshot() -> Status {
    with(|s| s.clone())
}

pub fn set_waiting() {
    with(|s| {
        s.state = "Waiting for device";
        s.resolution = None;
        s.device = None;
    });
}

pub fn set_device(name: Option<String>) {
    with(|s| s.device = name);
}

pub fn set_connected(w: i64, h: i64) {
    with(|s| {
        s.state = "Connected";
        s.resolution = Some((w, h));
    });
}

fn set_plugin(p: Plugin, phase: Phase, text: String, progress: Option<f32>, speed: String) {
    with(|s| s.plugins[p.idx()] = PluginState { plugin: p, phase, text, progress, speed });
}

pub fn plugin_busy(p: Plugin, text: impl Into<String>, progress: Option<f32>, speed: impl Into<String>) {
    set_plugin(p, Phase::Busy, text.into(), progress, speed.into());
}

/// Tải/cài xong: giao diện hiện "Ready" vài giây rồi ẩn.
pub fn plugin_ready(p: Plugin, text: impl Into<String>) {
    set_plugin(p, Phase::Ready(Instant::now()), text.into(), Some(1.0), "—".into());
}

/// Chỉ chuyển sang Ready nếu lúc nãy đang tải; còn lại (kiểm tra ngầm thấy đã có sẵn) thì giữ nguyên, không hiện gì.
pub fn plugin_ready_if_busy(p: Plugin, text: impl Into<String>) {
    let busy = with(|s| s.plugins[p.idx()].phase == Phase::Busy);
    if busy {
        plugin_ready(p, text);
    }
}

pub fn plugin_error(p: Plugin, text: impl Into<String>) {
    set_plugin(p, Phase::Error, text.into(), Some(0.0), "—".into());
}

pub fn plugin_hide(p: Plugin) {
    set_plugin(p, Phase::Hidden, String::new(), None, "—".into());
}

/// "1280x800" hoặc "—"
pub fn fmt_resolution(r: Option<(i64, i64)>) -> String {
    r.map(|(w, h)| format!("{w}x{h}")).unwrap_or_else(|| "—".into())
}

/// "hh:mm:ss"
pub fn fmt_uptime(secs: u64) -> String {
    format!("{:02}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60)
}

/// Tốc độ tải, ví dụ "2.4 MB/s"
pub fn fmt_speed(bytes_per_sec: f64) -> String {
    if bytes_per_sec >= 1_048_576.0 {
        format!("{:.1} MB/s", bytes_per_sec / 1_048_576.0)
    } else {
        format!("{:.0} KB/s", bytes_per_sec / 1024.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats() {
        assert_eq!(fmt_uptime(3725), "01:02:05");
        assert_eq!(fmt_resolution(Some((1280, 800))), "1280x800");
        assert_eq!(fmt_resolution(None), "—");
        assert_eq!(fmt_speed(2.5 * 1_048_576.0), "2.5 MB/s");
        assert_eq!(fmt_speed(512.0 * 1024.0), "512 KB/s");
    }

    #[test]
    fn plugin_phases() {
        let st = |p: Plugin| snapshot().plugins[p as usize].phase;
        plugin_hide(Plugin::Idd);
        plugin_ready_if_busy(Plugin::Idd, "x");
        assert_eq!(st(Plugin::Idd), Phase::Hidden); // đã có sẵn: không hiện gì
        plugin_busy(Plugin::Idd, "Downloading", None, "—");
        assert_eq!(st(Plugin::Idd), Phase::Busy);
        plugin_ready_if_busy(Plugin::Idd, "Ready");
        assert!(matches!(st(Plugin::Idd), Phase::Ready(_)));
        plugin_error(Plugin::Idd, "boom");
        assert_eq!(st(Plugin::Idd), Phase::Error);
        plugin_hide(Plugin::Idd);
    }

    #[test]
    fn connect_then_wait() {
        set_connected(1024, 768);
        let s = snapshot();
        assert_eq!((s.state, s.resolution), ("Connected", Some((1024, 768))));
        set_waiting();
        assert_eq!(snapshot().resolution, None);
    }
}
