//! Giao diện native (egui/eframe), dùng khi không còn thư mục `ui/` (build.rs bật cfg `ui_native`).
//! Cùng logic với bản HTML: lõi `uicore::Ui` vẫn tạo ra các đoạn JSON như cũ; ở đây JSON được đọc thành `PushMessage`
//! và đưa cho cửa sổ, còn lệnh người dùng (`UiCommand`) được đổi lại thành chuỗi "lệnh\ttham số" cho `Ui::ipc`.
//! Luồng chính chạy cửa sổ; luồng "ui-bridge" gọi `Ui::tick` mỗi 250 ms và xử lý lệnh; luồng "backend" chạy server.
#![allow(dead_code)]
mod app;
mod setup;
mod icons;
mod protocol;
mod theme;
mod widgets;

use crate::prompt;
use crate::uicore::{self, fatal, Ui, ICON_RGBA, ICON_SIZE, TITLE};
use app::DeviceExtendApp;
use protocol::{PushMessage, UiCommand};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const MAX_LOG_LINES: usize = 4000;

static TRAY_OK: AtomicBool = AtomicBool::new(false);
static WAKE: Mutex<Option<egui::Context>> = Mutex::new(None);

/// Đánh thức vòng lặp vẽ (gọi được từ luồng khác).
fn wake() {
    if let Ok(g) = WAKE.lock() {
        if let Some(c) = g.as_ref() {
            c.request_repaint();
        }
    }
}

/// Bấm X có nên thu về khay không (cần bật cài đặt và khay phải tạo được).
pub fn keep_in_tray(setting: bool) -> bool {
    setting && TRAY_OK.load(Ordering::Relaxed)
}

pub fn hide_to_tray() {
    win32::hide();
    crate::notify::tray_hint();
}

/// Backend (các server) chỉ chạy sau khi xong bước thiết lập lần đầu, vì nó phụ thuộc vào lựa chọn trong đó.
static BACKEND: Mutex<Option<Box<dyn FnOnce() + Send>>> = Mutex::new(None);

fn start_backend() {
    let f = BACKEND.lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some(f) = f {
        let _ = std::thread::Builder::new().name("backend".into()).spawn(f);
    }
}

/// Chưa thiết lập lần đầu? (`[gui] setup_done` trong config.cfg)
fn needs_setup() -> bool {
    !crate::config::get().boolean("gui", "setup_done", false)
}

/// Lưu lựa chọn thiết lập vào config.cfg, nạp lại cấu hình, đổi cửa sổ về cỡ chính rồi mới chạy backend.
pub fn finish_setup(sel: &setup::SetupSelection, dark: bool, ctx: &egui::Context) {
    let yn = |b: bool| if b { "true" } else { "false" };
    for (sec, key, val) in [
        ("h264_server", "ffmpeg_auto_download", yn(sel.install_ffmpeg_5_1)),
        // đã chọn cài màn hình ảo trong bước thiết lập = đồng ý, khỏi hỏi lại; bỏ chọn = không bao giờ tự cài
        ("virtual_display", "idd_auto_install", yn(sel.install_virtual_display)),
        // theme ghi cùng lượt (một luồng): ghi từ luồng khác sẽ đọc-sửa-ghi chồng lên nhau và làm mất các khoá trên
        ("gui", "theme", if dark { "dark" } else { "light" }),
        ("gui", "setup_done", "true"),
    ] {
        if let Err(e) = crate::config::set_value(sec, key, val) {
            println!("[setup] could not save {key}: {e}");
        }
    }
    crate::config::reload();
    ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(egui::vec2(820.0, 540.0)));
    ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(1100.0, 720.0)));
    if let Some(m) = ctx.input(|i| i.viewport().monitor_size) {
        ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(
            ((m.x - 1100.0) / 2.0).max(0.0),
            ((m.y - 720.0) / 2.0).max(0.0),
        )));
    }
    start_backend();
}

static REVEALED: AtomicBool = AtomicBool::new(false);

/// Giao diện chính đã vẽ xong các khung đầu: hiện cửa sổ (đang ẩn từ lúc tạo) và cho splash mờ dần.
pub fn main_ready(ctx: &egui::Context) {
    if REVEALED.swap(true, Ordering::Relaxed) {
        return;
    }
    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    crate::splash::finish();
}

fn show_window() {
    win32::show();
    wake();
}

// ---- Hộp thư giữa backend và cửa sổ -----------------------------------------------------------------------------------------
/// Các cập nhật từ backend được GỘP lại (chỉ giữ giá trị mới nhất, nối thêm log) để cửa sổ đang ẩn trong khay
/// không làm đầy bộ nhớ; khi hiện lại sẽ nhận một bản gộp duy nhất.
#[derive(Clone, Default)]
pub struct Inbox(Arc<Mutex<Option<PushMessage>>>);

impl Inbox {
    fn put(&self, m: PushMessage) {
        let mut g = self.0.lock().unwrap_or_else(|e| e.into_inner());
        match g.as_mut() {
            None => *g = Some(m),
            Some(d) => merge(d, m),
        }
    }

    pub fn take(&self) -> Option<PushMessage> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).take()
    }
}

fn merge(d: &mut PushMessage, mut s: PushMessage) {
    if s.init.is_some() {
        // giữ câu hỏi đang chờ trả lời: mất nó thì backend (đang chờ người dùng) treo vĩnh viễn
        let keep = d.prompt.take();
        *d = s;
        if d.prompt.is_none() {
            d.prompt = keep;
        }
        return;
    }
    macro_rules! last {
        ($($f:ident),*) => { $( if s.$f.is_some() { d.$f = s.$f.take(); } )* };
    }
    last!(settings, status, encoder, plugins, devices, clients, note);
    if let Some(l) = s.logs.take() {
        let dst = d.logs.get_or_insert_with(Vec::new);
        dst.extend(l);
        if dst.len() > MAX_LOG_LINES {
            let extra = dst.len() - MAX_LOG_LINES;
            dst.drain(..extra);
        }
    }
    if s.prompt.is_some() {
        d.prompt = s.prompt.take();
        d.prompt_cancel = false;
    }
    if s.prompt_cancel {
        d.prompt = None;
        d.prompt_cancel = true;
    }
}

// ---- Cửa sổ của tiến trình này (hiện/ẩn không phụ thuộc vòng lặp egui, vì cửa sổ ẩn có thể không được vẽ) -----------------------------
mod win32 {
    use std::ffi::c_void;
    type H = *mut c_void;

    #[link(name = "user32")]
    extern "system" {
        fn EnumWindows(cb: extern "system" fn(H, isize) -> i32, lparam: isize) -> i32;
        fn GetWindowThreadProcessId(h: H, pid: *mut u32) -> u32;
        fn GetWindowTextW(h: H, buf: *mut u16, max: i32) -> i32;
        fn ShowWindow(h: H, cmd: i32) -> i32;
        fn SetForegroundWindow(h: H) -> i32;
        fn IsIconic(h: H) -> i32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcessId() -> u32;
    }

    struct Find {
        pid: u32,
        found: H,
    }

    extern "system" fn each(h: H, lparam: isize) -> i32 {
        unsafe {
            let f = &mut *(lparam as *mut Find);
            let mut pid = 0u32;
            GetWindowThreadProcessId(h, &mut pid);
            if pid == f.pid {
                let mut buf = [0u16; 64];
                let n = GetWindowTextW(h, buf.as_mut_ptr(), 64);
                if n > 0 && String::from_utf16_lossy(&buf[..n as usize]) == super::TITLE {
                    f.found = h;
                    return 0; // dừng
                }
            }
            1
        }
    }

    fn find() -> Option<H> {
        let mut f = Find { pid: unsafe { GetCurrentProcessId() }, found: std::ptr::null_mut() };
        unsafe { EnumWindows(each, &mut f as *mut Find as isize) };
        if f.found.is_null() { None } else { Some(f.found) }
    }

    pub fn show() {
        if let Some(h) = find() {
            unsafe {
                ShowWindow(h, if IsIconic(h) != 0 { 9 } else { 5 }); // SW_RESTORE / SW_SHOW
                SetForegroundWindow(h);
            }
        }
    }

    pub fn hide() {
        if let Some(h) = find() {
            unsafe { ShowWindow(h, 0) }; // SW_HIDE
        }
    }
}

// ---- Cầu nối giữa lõi (Ui) và cửa sổ ----------------------------------------------------------------------------------------
fn bridge(rx_prompt: mpsc::Receiver<prompt::Request>, rx_cmd: mpsc::Receiver<UiCommand>, inbox: Inbox) {
    let mut ui = Ui::new(rx_prompt);
    let warned = AtomicBool::new(false);
    let push = move |body: &str| match serde_json::from_str::<PushMessage>(&format!("{{{body}}}")) {
        Ok(m) => {
            inbox.put(m);
            wake();
        }
        Err(e) => {
            if !warned.swap(true, Ordering::Relaxed) {
                println!("[gui] Ignored an unreadable interface update: {e}");
            }
        }
    };
    let mut next = Instant::now();
    loop {
        match rx_cmd.recv_timeout(next.saturating_duration_since(Instant::now())) {
            Ok(cmd) => ui.ipc(&cmd.to_ipc_string(), &push),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        if Instant::now() >= next {
            next = Instant::now() + Duration::from_millis(250);
            if ui.tick(&push) {
                show_window(); // có câu hỏi mới (vd. cho phép thiết bị kết nối)
            }
        }
    }
}

pub fn run(backend: impl FnOnce() + Send + 'static) {
    let inbox = Inbox::default();
    let (tx_cmd, rx_cmd) = mpsc::channel::<UiCommand>();
    let rx_prompt = prompt::register_gui(Box::new(show_window));
    let setup_needed = needs_setup();
    *BACKEND.lock().unwrap_or_else(|e| e.into_inner()) = Some(Box::new(backend));
    if !setup_needed {
        start_backend();
    }

    let tray = uicore::build_tray(Arc::new(show_window));
    TRAY_OK.store(tray.is_some(), Ordering::Relaxed);
    if tray.is_none() {
        println!("[gui] Could not create the tray icon: closing the window will quit the app.");
    }
    {
        let inbox = inbox.clone();
        let _ = std::thread::Builder::new().name("ui-bridge".into()).spawn(move || bridge(rx_prompt, rx_cmd, inbox));
    }

    // Dự phòng: nếu vì lý do nào đó cửa sổ ẩn không vẽ được thì vẫn hiện cửa sổ và tắt splash sau 10 giây
    let _ = std::thread::Builder::new().name("splash-guard".into()).spawn(|| {
        std::thread::sleep(std::time::Duration::from_secs(10));
        if !REVEALED.swap(true, Ordering::Relaxed) {
            win32::show();
            crate::splash::finish();
        }
    });

    let icon = egui::IconData { rgba: ICON_RGBA.to_vec(), width: ICON_SIZE, height: ICON_SIZE };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(TITLE)
            .with_visible(false) // hiện sau khi vẽ xong khung đầu (xem main_ready), splash che trong lúc nạp
            .with_inner_size(if setup_needed { [760.0, 500.0] } else { [1100.0, 720.0] })
            .with_min_inner_size(if setup_needed { [680.0, 460.0] } else { [820.0, 540.0] })
            .with_icon(Arc::new(icon)),
        ..Default::default()
    };
    let result = eframe::run_native(
        TITLE,
        options,
        Box::new(move |cc| {
            if let Ok(mut g) = WAKE.lock() {
                *g = Some(cc.egui_ctx.clone());
            }
            let mut app = DeviceExtendApp::new(cc);
            if setup_needed {
                app.begin_setup(&cc.egui_ctx);
            }
            app.set_icon_rgba(&cc.egui_ctx, [ICON_SIZE as usize, ICON_SIZE as usize], ICON_RGBA);
            app.set_inbox(inbox);
            app.set_command_sender(tx_cmd);
            Ok(Box::new(app))
        }),
    );
    if let Err(e) = result {
        fatal(&format!("Could not start the interface: {e}\n\nOpenGL 2.0 or newer is required. Or run the program with --console."));
    }
    drop(tray);
    crate::shutdown();
    std::process::exit(0);
}
