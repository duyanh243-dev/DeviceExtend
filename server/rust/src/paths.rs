//! Bố cục thư mục dữ liệu cạnh file chạy:
//!   data/config.cfg          cấu hình
//!   data/logs/               deviceextend.log (giữ qua các lần chạy), devicesextend-crash.log
//!   data/cache/download/     file tải về (ffmpeg, gói driver màn hình ảo): KHÔNG xoá, dùng lại được
//! Bản cũ để config.cfg / log cạnh file chạy: tự chuyển vào chỗ mới ở lần chạy đầu (chỉ khi chỗ mới chưa có).
use std::path::PathBuf;

pub fn base_dir() -> Option<PathBuf> {
    std::env::current_exe().ok()?.parent().map(|d| d.to_path_buf())
}

pub fn data_dir() -> Option<PathBuf> {
    base_dir().map(|d| d.join("data"))
}

pub fn config_path() -> Option<PathBuf> {
    data_dir().map(|d| d.join("config.cfg"))
}

pub fn logs_dir() -> Option<PathBuf> {
    data_dir().map(|d| d.join("logs"))
}

pub fn download_dir() -> Option<PathBuf> {
    data_dir().map(|d| d.join("cache").join("download"))
}

/// Tạo các thư mục (nếu chưa có) và chuyển file của bản cũ sang. Gọi nhiều lần cũng được.
pub fn prepare() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let (Some(base), Some(logs), Some(dl)) = (base_dir(), logs_dir(), download_dir()) else { return };
        let _ = std::fs::create_dir_all(&logs);
        let _ = std::fs::create_dir_all(&dl);
        if let Some(cfg) = config_path() {
            move_if_absent(&base.join("config.cfg"), &cfg);
        }
        for name in ["deviceextend.log", "devicesextend-crash.log"] {
            move_if_absent(&base.join(name), &logs.join(name));
        }
    });
}

fn move_if_absent(from: &std::path::Path, to: &std::path::Path) {
    if from.is_file() && !to.exists() {
        if std::fs::rename(from, to).is_err() && std::fs::copy(from, to).is_ok() {
            let _ = std::fs::remove_file(from);
        }
    }
}
