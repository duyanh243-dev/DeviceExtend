//! tools/monitor_server.py - luồng MJPEG (TCP 1212): mỗi khung = [u32 LE độ dài][JPEG].
use std::io::Write;
use std::net::TcpStream;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use crate::capture::{Camera, CameraOpts};
use crate::{convert, jpeg, net, platform, streamcfg};

pub struct Settings {
    pub port: u16,
    pub fallback_to_primary: bool,
    pub retry_seconds: u64,
    pub fps: u32,
    pub jpeg_quality: u8,
    pub send_buffer: usize,
    pub show_cursor: bool,
    pub cursor_scale: f64,
}

pub fn settings() -> &'static Settings {
    static S: OnceLock<Settings> = OnceLock::new();
    S.get_or_init(|| {
        let c = crate::config::get();
        let sec = "monitor_server";
        let retry = if cfg!(windows) {
            c.num(sec, "retry_seconds", 3u64)
        } else {
            c.num("linux_common", "retry_seconds", 3u64)
        };
        Settings {
            port: c.num(sec, "monitor_port", 1212u16),
            fallback_to_primary: crate::output::is_auto(),
            retry_seconds: retry,
            fps: c.num(sec, "fps", 60u32),
            jpeg_quality: c.num(sec, "jpeg_quality", 60u8),
            send_buffer: c.num(sec, "send_buffer", 128 * 1024usize),
            show_cursor: c.boolean(sec, "show_cursor", true),
            cursor_scale: c.num(sec, "cursor_scale", 1.0f64),
        }
    })
}

/// `open_camera()` của Python
pub fn open_camera(fps: u32) -> Camera {
    let s = settings();
    Camera::open(CameraOpts {
        output_idx: platform::output_idx(),
        fps,
        fallback_to_primary: s.fallback_to_primary,
        retry: Duration::from_secs(s.retry_seconds.max(1)),
    })
}

fn serve_client(mut client: TcpStream) -> std::io::Result<()> {
    let s = settings();
    net::tune(&client, false, Some(s.send_buffer));
    let mut camera = open_camera(s.fps);
    let (mut width, mut height) = streamcfg::get_size();
    let mut cursor_rect = if s.show_cursor { platform::get_display_rect(platform::output_idx()) } else { None };
    let interval = Duration::from_secs_f64(1.0 / s.fps.max(1) as f64);
    let mut next_time = Instant::now();
    let (mut seen_ver, mut last_poll) = (streamcfg::version(), Instant::now() - Duration::from_secs(1));
    let (mut scaled, mut packet): (Vec<u8>, Vec<u8>) = (Vec::new(), Vec::new());

    loop {
        if last_poll.elapsed() > Duration::from_millis(200) {
            last_poll = Instant::now();
            let v = streamcfg::version();
            if v != seen_ver {
                seen_ver = v;
                drop(camera);
                camera = open_camera(s.fps);
                let sz = streamcfg::get_size();
                width = sz.0;
                height = sz.1;
                cursor_rect = if s.show_cursor { platform::get_display_rect(platform::output_idx()) } else { None };
                next_time = Instant::now();
            }
        }
        let shot = match camera.latest() {
            Some(sh) => sh,
            None => {
                std::thread::sleep(Duration::from_millis(5));
                continue;
            }
        };
        if !shot.valid() {
            std::thread::sleep(Duration::from_millis(5));
            continue;
        }
        let pos = cursor_rect.and_then(|_| platform::get_cursor_pos());
        // luôn gửi theo nhịp FPS, kể cả khi màn hình không đổi (giống Python)
        convert::scale_nearest(&shot.img(), width, height, &mut scaled);
        if let (Some(rect), Some((px, py))) = (cursor_rect, pos) {
            convert::draw_cursor(&mut scaled, width, height, rect, px, py, s.cursor_scale);
        }
        if let Err(e) = jpeg::encode_framed(&scaled, width, height, s.jpeg_quality, &mut packet) {
            println!("[monitor] jpeg encode failed: {e}");
            continue;
        }
        client.write_all(&packet)?;

        next_time += interval;
        let now = Instant::now();
        if next_time > now {
            std::thread::sleep(next_time - now);
        } else {
            next_time = Instant::now();
        }
    }
}

pub fn run_monitor_server() {
    crate::winpower::init_process("[monitor]");
    platform::enable_dpi_awareness();
    let s = settings();
    let listener = match net::listen(s.port, 1) {
        Ok(l) => l,
        Err(e) => {
            println!("[monitor] cannot listen on {}: {e}", s.port);
            return;
        }
    };
    loop {
        println!("[monitor] Waiting for client on port {}...", s.port);
        match listener.accept() {
            Ok((client, addr)) => {
                if !crate::security::allow(&client, "[monitor]") {
                    continue;
                }
                println!("[monitor] Client connected: {addr}");
                if let Err(e) = serve_client(client) {
                    println!("[monitor] Client disconnected: {e}");
                }
            }
            Err(e) => {
                println!("[monitor] error: {e}");
                std::thread::sleep(Duration::from_secs(1));
            }
        }
    }
}
