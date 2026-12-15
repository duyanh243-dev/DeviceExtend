//! DevicesExtend server (bản Rust) - tương ứng main.py.
//! Python chạy mỗi server trong một process riêng (multiprocessing); Rust chạy mỗi server trong một luồng,
//! có giám sát: nếu một server bị panic thì tự khởi động lại, không kéo các server khác chết theo.
#![cfg_attr(not(windows), allow(dead_code))]
// Bản có giao diện: không mở cửa sổ console (chạy với --console để có console như cũ)
#![cfg_attr(all(windows, feature = "gui"), windows_subsystem = "windows")]

#[macro_use]
mod logbuf; // phải đứng đầu: khai báo lại println!/eprintln! cho các module phía sau

mod audio_sv;
mod paths;
mod httpget;
mod capture;
mod clients;
mod config;
mod convert;
mod debug;
mod discovery;
mod display_mode;
mod ffmpeg_dl;
mod h264_server;
mod jpeg;
mod monitor_server;
mod monitors;
mod idd;
mod prompt;
mod security;
mod status;
mod uilogic;
mod net;
mod output;
mod platform;
mod protocol;
mod session_ctl;
mod streamcfg;
mod winpower;

#[cfg(all(windows, feature = "gui"))]
mod uicore;
#[cfg(all(windows, feature = "gui"))]
mod notify;
#[cfg(all(windows, feature = "gui"))]
mod splash;
#[cfg(all(windows, feature = "gui", ui_html))]
mod gui;
#[cfg(all(windows, feature = "gui", ui_native))]
mod native;
#[cfg(windows)]
mod devinstall;
#[cfg(windows)]
mod winapi;
#[cfg(windows)]
mod keyboard_sv;
#[cfg(windows)]
mod mouse_sv;
#[cfg(windows)]
mod touch_sv;

#[cfg(target_os = "linux")]
mod keyboard_sv_linux;
#[cfg(target_os = "linux")]
mod linux_common;
#[cfg(target_os = "linux")]
mod mouse_sv_linux;

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::time::Duration;

fn spawn_server(name: &'static str, f: fn()) -> std::thread::JoinHandle<()> {
    std::thread::Builder::new()
        .name(name.into())
        .spawn(move || loop {
            match catch_unwind(AssertUnwindSafe(f)) {
                Ok(()) => return,
                Err(_) => {
                    println!("[app] {name} crashed, restarting in 1 second");
                    std::thread::sleep(Duration::from_secs(1));
                }
            }
        })
        .expect("spawn server thread")
}

#[cfg(windows)]
fn elevate_if_needed(gui: bool) {
    use winapi as w;
    if w::is_admin() {
        return;
    }
    if config::get().boolean("main", "auto_elevate", true) {
        // chạy qua `cmd /k` để cửa sổ Admin không tự đóng khi chương trình dừng/lỗi (còn đọc được log)
        let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default();
        let args: Vec<String> = std::env::args().skip(1).map(|a| format!(" \"{a}\"")).collect();
        // bản giao diện: chạy thẳng file exe với quyền Admin (không cần cửa sổ cmd để đọc log)
        let params = if gui { args.join("").trim_start().to_string() } else { format!("/k \"\"{exe}\"{}\"", args.join("")) };
        let file = if gui { exe.clone() } else { "cmd.exe".to_string() };
        let r = unsafe {
            w::ShellExecuteW(
                std::ptr::null_mut(),
                w::wide("runas").as_ptr(),
                w::wide(&file).as_ptr(),
                w::wide(&params).as_ptr(),
                std::ptr::null(),
                1,
            )
        };
        if r as isize > 32 {
            std::process::exit(0);
        }
        println!("[app] Could not get Admin rights, continuing in normal mode.");
    }
    println!("[app] WARNING: not running as Admin. Games running as Admin will ignore mouse/keyboard from the app.");
    println!("[app] Please rerun with 'Run as administrator' (or set auto_elevate = true in config.cfg).");
    println!("{}", "-".repeat(50));
}

#[cfg(not(windows))]
fn elevate_if_needed(_gui: bool) {}

#[cfg(not(any(windows, target_os = "linux")))]
fn unsupported_input() {
    println!("[app] Mouse/keyboard injection is not implemented on this OS (Windows and Linux/X11 only).");
}

fn install_panic_hook() {
    // ghi mọi panic ra data/logs/devicesextend-crash.log để còn xem lại nếu cửa sổ bị đóng
    std::panic::set_hook(Box::new(|info| {
        let name = std::thread::current().name().unwrap_or("?").to_string();
        let msg = format!("[app] PANIC in thread '{name}': {info}\n");
        logbuf::emit_err(msg.trim_end().to_string());
        if let Some(dir) = paths::logs_dir() {
            use std::io::Write;
            let _ = std::fs::create_dir_all(&dir);
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("devicesextend-crash.log")) {
                let _ = f.write_all(msg.as_bytes());
            }
        }
    }));
}

/// Trả lại độ phân giải PC và tắt màn hình ảo (thoát chương trình).
pub(crate) fn shutdown() {
    display_mode::restore();
    idd::deactivate();
}

#[cfg(all(windows, feature = "gui"))]
fn alloc_console() {
    #[link(name = "kernel32")]
    extern "system" {
        fn AllocConsole() -> i32;
    }
    unsafe {
        AllocConsole();
    }
}

/// Bản khởi động lại được mở với `--wait-pid <pid>`: chờ bản cũ thoát hẳn (để nó nhả cổng) rồi mới chạy.
#[cfg(windows)]
fn wait_for_previous() {
    let args: Vec<String> = std::env::args().collect();
    let Some(pid) = args.iter().position(|a| a == "--wait-pid").and_then(|i| args.get(i + 1)).and_then(|p| p.parse::<u32>().ok()) else {
        return;
    };
    #[link(name = "kernel32")]
    extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut std::ffi::c_void;
        fn WaitForSingleObject(h: *mut std::ffi::c_void, ms: u32) -> u32;
        fn CloseHandle(h: *mut std::ffi::c_void) -> i32;
    }
    unsafe {
        let h = OpenProcess(0x0010_0000, 0, pid); // SYNCHRONIZE
        if !h.is_null() {
            WaitForSingleObject(h, 15_000);
            CloseHandle(h);
        }
    }
}

fn main() {
    #[cfg(windows)]
    wait_for_previous();
    install_panic_hook();
    #[cfg(all(windows, feature = "gui"))]
    {
        if std::env::args().any(|a| a == "--console") {
            alloc_console();
        } else {
            logbuf::set_console(false);
            elevate_if_needed(true);
            splash::start(); // hiện ngay, phần chính nạp ngầm; splash tự tắt khi giao diện chính sẵn sàng
            init_log_file();
            #[cfg(ui_html)]
            gui::run(|| run_backend(true));
            #[cfg(ui_native)]
            native::run(|| run_backend(true));
            shutdown();
            return;
        }
    }
    init_log_file();
    run_backend(false);
}

/// Log được giữ qua các lần chạy: file `data/logs/deviceextend.log` (tối đa 15 MB, dòng cũ nhất bị cắt dần).
fn init_log_file() {
    paths::prepare();
    if let Some(dir) = paths::logs_dir() {
        logbuf::init_persist(dir.join("deviceextend.log"));
    }
}

fn run_backend(gui: bool) {
    let cfg = config::get();
    debug::init();
    match &cfg.path {
        Some(p) => println!("[app] Config: {}", p.display()),
        None => println!("[app] Config: no config.cfg, using built-in defaults"),
    }
    println!("{}", "-".repeat(50));
    if debug::enabled() {
        println!("[app] Debug mode is ON (debug = True in config.cfg)");
    }
    if !gui {
        elevate_if_needed(false);
    }

    println!("[app] Checking ffmpeg ...");
    match h264_server::ffmpeg_warning() {
        Some(w) => {
            println!("[app] WARNING: {w}");
            status::plugin_error(status::Plugin::Ffmpeg, w);
        }
        // đã có sẵn thì kiểm tra ngầm, không hiện gì; vừa tải xong thì hiện "Ready" ít giây
        None => status::plugin_ready_if_busy(status::Plugin::Ffmpeg, format!("Ready · {}", h264_server::ffmpeg_path().display())),
    }

    #[cfg(target_os = "linux")]
    linux_common::setup_display_env();

    idd::refresh_present_async();
    idd::startup();
    idd::refresh_present_async(); // sau khi cài/bật/tắt
    session_ctl::start();
    discovery::start();
    winpower::keep_awake();

    let mut servers: Vec<std::thread::JoinHandle<()>> = vec![
        spawn_server("monitor_server", monitor_server::run_monitor_server),
        spawn_server("h264_server", h264_server::run_h264_server),
        spawn_server("audio_server", audio_sv::run_audio_server),
    ];
    #[cfg(windows)]
    {
        servers.push(spawn_server("mouse_server", mouse_sv::run_mouse_server));
        servers.push(spawn_server("keyboard_server", keyboard_sv::run_keyboard_server));
        servers.push(spawn_server("touch_server", touch_sv::run_touch_server));
    }
    #[cfg(target_os = "linux")]
    {
        servers.push(spawn_server("mouse_server", mouse_sv_linux::run_mouse_server));
        servers.push(spawn_server("keyboard_server", keyboard_sv_linux::run_keyboard_server));
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    unsupported_input();
    for s in &servers {
        println!("[app] Running {}", s.thread().name().unwrap_or("?"));
    }

    // Ctrl+C: khôi phục độ phân giải PC rồi thoát (Python: KeyboardInterrupt -> display_mode.restore())
    let _ = ctrlc::set_handler(|| {
        println!("\n[app] Stopping");
        shutdown();
        std::process::exit(0);
    });

    for s in servers {
        let _ = s.join();
    }
    shutdown();
}
