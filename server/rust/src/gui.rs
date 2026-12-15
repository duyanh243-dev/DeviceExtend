//! Giao diện HTML: cửa sổ WebView2 (wry + tao) hiển thị `ui/index.html`, kèm biểu tượng khay hệ thống.
//! Chỉ Windows, feature `gui` và khi thư mục `ui/` còn tồn tại (build.rs bật cfg `ui_html`); không thì dùng bản native (`native/`).
//! Rust -> trang: `window.__de.push({...})` (JSON tự dựng). Trang -> Rust: `window.ipc.postMessage("lệnh\ttham số...")`.
use crate::uicore::{self, fatal, Ui, ICON_PNG, ICON_RGBA, ICON_SIZE, TITLE};
use crate::{prompt};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::window::{Icon, WindowBuilder};
use wry::WebViewBuilder;

const HTML: &str = include_str!("../ui/index.html");

#[derive(Debug)]
enum UserEvent {
    Tick,
    Ipc(String),
    Show,
}

fn push(wv: &wry::WebView, body: &str) {
    let _ = wv.evaluate_script(&format!("window.__de&&window.__de.push({{{body}}})"));
}

pub fn run(backend: impl FnOnce() + Send + 'static) {
    // WebView2 ghi dữ liệu vào đây (không ghi cạnh file exe, nơi có thể không có quyền ghi)
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let dir = std::path::Path::new(&local).join("DevicesExtend").join("webview2");
        if std::fs::create_dir_all(&dir).is_ok() {
            std::env::set_var("WEBVIEW2_USER_DATA_FOLDER", &dir);
        }
    }
    // Máy không có GPU: WebView2 mặc định chạy bộ vẽ phần mềm qua GPU process (SwiftShader) rất tốn CPU. Tắt GPU để nó vẽ thẳng bằng CPU.
    // `[gui] hardware_acceleration = true` trong config.cfg bật lại GPU.
    if !crate::config::get().boolean("gui", "hardware_acceleration", false) && std::env::var_os("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS").is_none() {
        std::env::set_var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS", "--disable-gpu --disable-gpu-compositing");
    }
    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let wake = Mutex::new(proxy.clone());
    let rx_prompt = prompt::register_gui(Box::new(move || {
        if let Ok(p) = wake.lock() {
            let _ = p.send_event(UserEvent::Show);
        }
    }));
    let _ = std::thread::Builder::new().name("backend".into()).spawn(backend);

    let window = WindowBuilder::new()
        .with_title(TITLE)
        .with_inner_size(LogicalSize::new(1100.0, 720.0))
        .with_min_inner_size(LogicalSize::new(820.0, 520.0))
        .with_window_icon(Icon::from_rgba(ICON_RGBA.to_vec(), ICON_SIZE, ICON_SIZE).ok())
        .build(&event_loop)
        .unwrap_or_else(|e| fatal(&format!("Could not create the window: {e}")));

    let icon_uri = format!("data:image/png;base64,{}", crate::ffmpeg_dl::base64(ICON_PNG));
    let html = HTML.replace("__ICON__", &icon_uri);
    let ipc_proxy = proxy.clone();
    let debug = crate::config::get().boolean("python", "debug", false);
    let webview = WebViewBuilder::new()
        .with_html(html)
        .with_devtools(debug)
        .with_ipc_handler(move |req| {
            let _ = ipc_proxy.send_event(UserEvent::Ipc(req.body().clone()));
        })
        .build(&window)
        .unwrap_or_else(|e| {
            fatal(&format!(
                "Could not start the web view: {e}\n\nMicrosoft Edge WebView2 Runtime is required (it comes with Windows 11 and recent Windows 10).\nDownload: https://developer.microsoft.com/microsoft-edge/webview2/\n\nOr run the program with --console."
            ))
        });

    let tray_proxy = Mutex::new(proxy.clone());
    let tray = uicore::build_tray(Arc::new(move || {
        if let Ok(p) = tray_proxy.lock() {
            let _ = p.send_event(UserEvent::Show);
        }
    }));
    if tray.is_none() {
        println!("[gui] Could not create the tray icon: closing the window will quit the app.");
    }
    let tick_proxy = proxy.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_millis(250));
        if tick_proxy.send_event(UserEvent::Tick).is_err() {
            break;
        }
    });

    let mut ui = Ui::new(rx_prompt);
    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        let _keep_tray_alive = &tray;
        match event {
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => {
                if tray.is_some() && ui.settings.tray {
                    window.set_visible(false); // thu về khay
                    crate::notify::tray_hint();
                } else {
                    crate::shutdown();
                    std::process::exit(0);
                }
            }
            Event::UserEvent(UserEvent::Show) => {
                window.set_visible(true);
                window.set_minimized(false);
                window.set_focus();
            }
            Event::UserEvent(UserEvent::Tick) => {
                if ui.tick(&|b| push(&webview, b)) {
                    window.set_visible(true);
                    window.set_minimized(false);
                    window.set_focus();
                }
            }
            Event::UserEvent(UserEvent::Ipc(m)) => {
                if m.starts_with("ready") {
                    crate::splash::finish(); // trang đã nạp xong
                }
                ui.ipc(&m, &|b| push(&webview, b))
            }
            _ => {}
        }
    });
}

