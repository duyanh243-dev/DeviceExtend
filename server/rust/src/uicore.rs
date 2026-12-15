//! Phần giao diện dùng chung cho cả hai bản (WebView HTML `gui.rs` và bản native egui `native/`): trạng thái, xử lý lệnh từ giao diện,
//! khay hệ thống, khởi động lại. Hai bản chỉ khác cách "đẩy JSON sang giao diện" (`Push`) và cách vẽ.
use crate::status;
use crate::uilogic::{jstr, logs_json, normalize, note_json, split_ipc, status_json, Settings};
use crate::{logbuf, prompt};
use std::sync::mpsc::Receiver;

pub const TITLE: &str = "DeviceExtend";
pub const ICON_RGBA: &[u8] = include_bytes!("../assets/app_128.rgba");
pub const ICON_PNG: &[u8] = include_bytes!("../assets/app_128.png");
pub const ICON_SIZE: u32 = 128;
pub const DESCRIPTION: &str = "Stream your PC's extended display to a phone, tablet or old device over the local network, with mouse, keyboard and touch sent back.";

mod win {
    #[link(name = "user32")]
    extern "system" {
        fn MessageBoxW(h: *mut std::ffi::c_void, text: *const u16, caption: *const u16, kind: u32) -> i32;
    }
    pub fn message_box(text: &str) {
        unsafe { MessageBoxW(std::ptr::null_mut(), crate::winapi::wide(text).as_ptr(), crate::winapi::wide(crate::uicore::TITLE).as_ptr(), 0x10) };
    }
}

fn open_url(url: &str) {
    if !(url.starts_with("https://") || url.starts_with("http://")) || url.contains(['"', ' ', '&', '|', '^', '<', '>']) {
        return;
    }
    let mut cmd = std::process::Command::new("cmd");
    cmd.args(["/C", "start", "", url]);
    crate::h264_server::hide_window(&mut cmd);
    let _ = cmd.spawn();
}

// ---- Trạng thái của giao diện ------------------------------------------------------------------------------------------
pub struct Ui {
    pub settings: Settings,
    pub dark: bool,
    last_seq: u64,
    last_base: String,
    last_clients: String,
    last_ff_check: std::time::Instant,
    rx_prompt: Receiver<prompt::Request>,
    pending: Option<prompt::Request>,
    prompt_sent: bool,
}

/// Cách đẩy một đoạn JSON ("khoá":giá trị,...) sang giao diện (WebView hoặc bản native).
pub type Push<'a> = &'a dyn Fn(&str);

impl Ui {
    pub fn new(rx_prompt: Receiver<prompt::Request>) -> Ui {
        Ui {
            settings: Settings::load(),
            dark: crate::config::get().str("gui", "theme", "light").trim().eq_ignore_ascii_case("dark"),
            last_seq: 0,
            last_base: String::new(),
            last_clients: String::new(),
            last_ff_check: std::time::Instant::now(),
            rx_prompt,
            pending: None,
            prompt_sent: false,
        }
    }

    fn prompt_json(req: &prompt::Request) -> String {
        let buttons: Vec<String> = req.buttons.iter().map(|b| jstr(b)).collect();
        let kind = if req.kind == prompt::Kind::Connect { "connect" } else { "dialog" };
        let ms = req.deadline.map(|d| d.saturating_duration_since(std::time::Instant::now()).as_millis()).unwrap_or(0);
        format!(
            "\"prompt\":{{\"kind\":\"{kind}\",\"title\":{},\"body\":{},\"buttons\":[{}],\"ms\":{ms}}}",
            jstr(&req.title),
            jstr(&req.body),
            buttons.join(",")
        )
    }

    fn init(&mut self, push: Push) {
        self.last_seq = 0;
        self.last_base.clear();
        self.last_clients.clear();
        let body = format!(
            "\"init\":{{\"os\":\"Windows\",\"version\":{},\"description\":{},\"dark\":{},\"settings\":{}}}",
            jstr(env!("CARGO_PKG_VERSION")),
            jstr(DESCRIPTION),
            self.dark,
            self.settings.json()
        );
        push(&body);
        self.prompt_sent = false;
    }

    /// Cập nhật định kỳ. Trả về true nếu vừa có câu hỏi mới (cần hiện cửa sổ).
    /// Gọi mỗi 250 ms. Chỉ đẩy sang giao diện những gì đã thay đổi (trạng thái, thiết bị, log mới, câu hỏi) để giao diện
    /// không phải vẽ lại vô ích: trên máy không có GPU, mỗi lần vẽ đều tốn CPU.
    pub fn tick(&mut self, push: Push) -> bool {
        let st = status::snapshot();
        let enc = crate::h264_server::encoder_active().map(|e| e.name()).unwrap_or("—");
        let mut parts: Vec<String> = Vec::new();
        let base = status_json(&st, enc);
        if base != self.last_base {
            parts.push(base.clone());
            self.last_base = base;
        }
        let lines = logbuf::since(self.last_seq);
        if let Some(l) = lines.last() {
            self.last_seq = l.seq;
            parts.push(format!("\"logs\":{}", logs_json(&lines)));
        }
        // kiểm tra IddSampleDriver xong hoặc đổi: cập nhật cài đặt để giao diện khoá/mở ô Monitor Output Index
        let idd = crate::idd::present().unwrap_or(true);
        if idd != self.settings.idd_present {
            self.settings.idd_present = idd;
            parts.push(format!("\"settings\":{}", self.settings.json()));
        }
        // ffmpeg mới được cài (hoặc bị xoá): cập nhật để giao diện ẩn/hiện thanh nhắc. Kiểm tra thưa (có thể chạy ffmpeg -version).
        if self.last_ff_check.elapsed() >= std::time::Duration::from_secs(3) {
            self.last_ff_check = std::time::Instant::now();
            let ff = crate::h264_server::ffmpeg_expected();
            let inst = crate::h264_server::ffmpeg_present();
            if ff != self.settings.ffmpeg_present || inst != self.settings.ffmpeg_installed {
                self.settings.ffmpeg_present = ff;
                self.settings.ffmpeg_installed = inst;
                parts.push(format!("\"settings\":{}", self.settings.json()));
            }
        }
        let mut new_prompt = false;
        // câu hỏi đã bị bên hỏi bỏ (hết giờ, thiết bị ngắt kết nối): đóng nó
        let stale = self.pending.as_ref().map(|r| r.cancel.load(std::sync::atomic::Ordering::Relaxed)).unwrap_or(false);
        if stale {
            self.pending = None;
            self.prompt_sent = false;
            parts.push("\"prompt_cancel\":true".to_string());
        }
        if self.pending.is_none() {
            if let Ok(r) = self.rx_prompt.try_recv() {
                self.pending = Some(r);
                self.prompt_sent = false;
            }
        }
        if let (Some(req), false) = (&self.pending, self.prompt_sent) {
            parts.push(Self::prompt_json(req));
            self.prompt_sent = true;
            new_prompt = true;
        }
        let clients = crate::uilogic::clients_json(&crate::clients::snapshot());
        if clients != self.last_clients {
            parts.push(format!("\"clients\":{clients}"));
            self.last_clients = clients;
        }
        if !parts.is_empty() {
            push(&parts.join(","));
        }
        new_prompt
    }

    pub fn ipc(&mut self, msg: &str, push: Push) {
        let parts = split_ipc(msg);
        match parts.as_slice() {
            ["ready"] => self.init(push),
            ["theme", v] => {
                self.dark = *v == "dark";
                let _ = crate::config::set_value("gui", "theme", if self.dark { "dark" } else { "light" });
            }
            ["clear"] => logbuf::clear(),
            ["install_ffmpeg"] => crate::h264_server::install_ffmpeg_async(),
            ["hide_ffmpeg_banner"] => {
                self.settings.ffmpeg_banner_hide = true;
                let _ = crate::config::set_value("gui", "ffmpeg_banner_hide", "true");
            }
            ["install_idd"] => crate::idd::install_async(),
            ["disconnect", key] => {
                if let Ok(k) = key.parse::<u64>() {
                    crate::clients::kick(k);
                }
            }
            ["devices"] => push(&format!("\"devices\":{}", crate::uilogic::devices_json(&crate::security::devices()))),
            ["device", id, action] => {
                let body = if crate::security::set_device(id, action) {
                    format!("\"devices\":{}", crate::uilogic::devices_json(&crate::security::devices()))
                } else {
                    note_json(true, "Invalid device action.", false)
                };
                push(&body);
            }
            ["restart"] => restart_app(),
            ["open", url] => open_url(url),
            ["prompt", i] => {
                if let Some(r) = self.pending.take() {
                    let _ = r.reply.send(i.parse::<usize>().unwrap_or(0));
                }
            }
            ["set", section, key, value] => {
                let body = match normalize(section, key, value) {
                    Ok(v) => match crate::config::set_value(section, key, &v) {
                        Ok(()) => {
                            self.settings.store(section, key, &v);
                            if *section == "virtual_display" && *key == "idd_auto_install" {
                                crate::idd::apply_flag(&v);
                            }
                            match (*section, *key) {
                                ("security", "enabled") => crate::security::set_enabled(v == "true"),
                                ("security", "pin") => crate::security::set_pin(&v),
                                _ => {}
                            }
                            // giá trị đã được chuẩn hoá (vd. "AUTO " -> "auto"): đồng bộ lại ô nhập
                            let live = matches!((*section, *key), ("virtual_display", "idd_auto_install") | ("security", _) | ("gui", "keep_in_tray")); // có hiệu lực ngay, không cần khởi động lại
                            let text = if live { "Saved." } else { "Saved. Restart the app to apply." };
                            format!("{},\"settings\":{}", note_json(false, text, !live), self.settings.json())
                        }
                        Err(e) => format!("{},\"settings\":{}", note_json(true, &format!("Could not save config.cfg: {e}"), false), self.settings.json()),
                    },
                    Err(msg) => format!("{},\"settings\":{}", note_json(true, &msg, false), self.settings.json()),
                };
                push(&body);
            }
            _ => {}
        }
    }
}

// ---- Khay hệ thống --------------------------------------------------------------------------------------------------------
/// `on_show` được gọi (từ luồng khác) khi người dùng chọn "Show" hoặc bấm trái vào biểu tượng.
pub fn build_tray(on_show: std::sync::Arc<dyn Fn() + Send + Sync>) -> Option<tray_icon::TrayIcon> {
    use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
    use tray_icon::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
    let menu = Menu::new();
    let show = MenuItem::new("Show DeviceExtend", true, None);
    let quit = MenuItem::new("Quit", true, None);
    menu.append(&show).ok()?;
    menu.append(&PredefinedMenuItem::separator()).ok()?;
    menu.append(&quit).ok()?;
    let icon = tray_icon::Icon::from_rgba(ICON_RGBA.to_vec(), ICON_SIZE, ICON_SIZE).ok()?;
    let tray = TrayIconBuilder::new().with_menu(Box::new(menu)).with_menu_on_left_click(false).with_tooltip(TITLE).with_icon(icon).build().ok()?;
    let (show_id, quit_id) = (show.id().clone(), quit.id().clone());
    let p1 = on_show.clone();
    std::thread::spawn(move || {
        while let Ok(ev) = MenuEvent::receiver().recv() {
            if ev.id == quit_id {
                crate::shutdown();
                std::process::exit(0);
            } else if ev.id == show_id {
                p1();
            }
        }
    });
    let p2 = on_show;
    std::thread::spawn(move || {
        while let Ok(ev) = TrayIconEvent::receiver().recv() {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = ev {
                p2();
            }
        }
    });
    Some(tray)
}

/// Khởi động lại: trả lại màn hình/tắt màn hình ảo, mở bản mới (chờ bản này thoát xong mới chiếm cổng) rồi thoát.
pub fn restart_app() -> ! {
    crate::shutdown();
    if let Ok(exe) = std::env::current_exe() {
        let mut args: Vec<String> = Vec::new();
        let mut skip = false;
        for a in std::env::args().skip(1) {
            if skip {
                skip = false;
            } else if a == "--wait-pid" {
                skip = true;
            } else {
                args.push(a);
            }
        }
        args.push("--wait-pid".into());
        args.push(std::process::id().to_string());
        let _ = std::process::Command::new(exe).args(args).spawn();
    }
    std::process::exit(0);
}

pub fn fatal(msg: &str) -> ! {
    println!("[gui] {msg}");
    win::message_box(msg);
    crate::shutdown();
    std::process::exit(1);
}

