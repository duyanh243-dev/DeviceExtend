//! tools/debug.py
use std::sync::atomic::{AtomicBool, Ordering};

static ENABLED: AtomicBool = AtomicBool::new(false);

pub fn init() {
    let on = crate::config::get().boolean("python", "debug", false);
    ENABLED.store(on, Ordering::Relaxed);
}

pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

pub fn log(msg: &str) {
    if enabled() {
        println!("{msg}");
    }
}
