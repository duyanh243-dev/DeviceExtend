//! Ultra-lightweight pure-Rust animated splash screen for DeviceExtend.

mod renderer;
mod win32;

/// Splash window surface theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplashTheme {
    /// Clean bright surface (#F0F4FA) with a slate-blue rounded-square icon tile
    /// so the white monitor & phone bezels remain crisp and legible.
    Light,
    /// Softly lit slate background (#334155) with contrasting rounded-square icon tile.
    SoftSlate,
}

impl Default for SplashTheme {
    fn default() -> Self {
        SplashTheme::Light
    }
}

/// Configuration for the splash screen window.
#[derive(Debug, Clone)]
pub struct SplashConfig {
    pub title: String,
    pub theme: SplashTheme,
    pub fade_out_ms: u32,
}

impl Default for SplashConfig {
    fn default() -> Self {
        Self {
            title: "DeviceExtend".to_string(),
            theme: SplashTheme::default(),
            fade_out_ms: 180,
        }
    }
}

/// Thread-safe handle to the native splash window.
pub struct SplashScreen {
        inner: Option<win32::Win32Handle>,
}

impl SplashScreen {
    /// Spawns and displays the splash window on a dedicated background UI thread.
    pub fn show(config: SplashConfig) -> Self {
                {
            let inner = win32::spawn_win32_splash(config);
            Self { inner: Some(inner) }
        }
    }

    /// Smoothly fades out and closes the splash window, joining its UI thread.
    pub fn close(mut self) {
                if let Some(handle) = self.inner.take() {
            handle.close();
        }
    }
}

impl Drop for SplashScreen {
    fn drop(&mut self) {
                if let Some(handle) = self.inner.take() {
            handle.close();
        }
    }
}

static CURRENT: std::sync::Mutex<Option<SplashScreen>> = std::sync::Mutex::new(None);

/// Hiện splash ngay (luồng riêng, không chặn). Gọi sớm nhất có thể khi khởi động.
pub fn start() {
    let s = SplashScreen::show(SplashConfig::default());
    *CURRENT.lock().unwrap_or_else(|e| e.into_inner()) = Some(s);
}

/// Phần chính đã sẵn sàng: splash mờ dần rồi biến mất ngay (cắt cả hoạt ảnh nếu chưa xong). Không chặn luồng gọi. Gọi nhiều lần cũng được.
pub fn finish() {
    let taken = CURRENT.lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some(s) = taken {
        let _ = std::thread::Builder::new().name("splash-close".into()).spawn(move || s.close());
    }
}
