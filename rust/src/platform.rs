//! Các hàm "màn hình" dùng chung cho mọi server, chọn theo hệ điều hành
//! (Python: các hàm trong monitor_server.py gọi sang win32api hoặc linux_common).
use crate::monitors::DispRect;

pub fn enable_dpi_awareness() {
    #[cfg(windows)]
    crate::winapi::enable_dpi_awareness();
}

/// Hình chữ nhật (left, top, right, bottom) của màn hình đang stream, theo toạ độ màn hình PC.
pub fn get_display_rect(output_idx: usize) -> Option<DispRect> {
    #[cfg(windows)]
    {
        let r = crate::winapi::display_rect(output_idx);
        if r.is_none() {
            println!("[monitor] cannot detect the screen rect, the mouse cursor will not be drawn");
        }
        r
    }
    #[cfg(target_os = "linux")]
    {
        match crate::linux_common::get_display_rect(output_idx) {
            Ok(r) => Some(r),
            Err(e) => {
                println!("[monitor] cannot detect the screen rect, the mouse cursor will not be drawn: {e}");
                None
            }
        }
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = output_idx;
        None
    }
}

pub fn get_cursor_pos() -> Option<(i32, i32)> {
    #[cfg(windows)]
    {
        crate::winapi::cursor_pos()
    }
    #[cfg(target_os = "linux")]
    {
        crate::linux_common::get_cursor_pos()
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        None
    }
}

/// Màn hình đang stream (xem output.rs: auto | 0 | n).
pub fn output_idx() -> usize {
    crate::output::resolved()
}
