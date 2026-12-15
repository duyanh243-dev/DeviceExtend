//! tools/streamcfg.py. Python dùng file JSON trong thư mục tạm để chia sẻ giữa các process;
//! Rust chạy chung một process nên dùng biến toàn cục.
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

static SIZE: OnceLock<Mutex<(usize, usize)>> = OnceLock::new();
static VER: AtomicU64 = AtomicU64::new(0);

pub fn default_size() -> (usize, usize) {
    let c = crate::config::get();
    (
        c.num("streamcfg", "default_width", 1024usize),
        c.num("streamcfg", "default_height", 768usize),
    )
}

fn cell() -> &'static Mutex<(usize, usize)> {
    SIZE.get_or_init(|| Mutex::new(default_size()))
}

pub fn get_size() -> (usize, usize) {
    *cell().lock().unwrap()
}

pub fn version() -> u64 {
    VER.load(Ordering::SeqCst)
}

pub fn set_size(w: usize, h: usize) -> (usize, usize) {
    let w = (w / 2 * 2).max(2);
    let h = (h / 2 * 2).max(2);
    let mut g = cell().lock().unwrap();
    *g = (w, h);
    VER.fetch_add(1, Ordering::SeqCst);
    (w, h)
}

pub fn reset() -> (usize, usize) {
    let (w, h) = default_size();
    set_size(w, h)
}
