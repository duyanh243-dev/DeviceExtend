//! Chọn màn hình để stream: `[monitor_server] output_idx` = auto | 0 | 1 | 2 ...
//!   auto = có màn hình ảo IddSampleDriver thì bật nó và dùng; không có thì dùng màn hình phụ số 1 nếu có, không thì màn hình chính.
//!   0    = chỉ màn hình chính (không bật màn hình ảo).
//!   n>=1 = chỉ màn hình phụ thứ n (bật màn hình ảo nếu đã cài). Cố định: không thấy thì báo lỗi, không quay về màn hình chính.
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sel {
    Auto,
    Fixed(usize),
}

pub fn parse_sel(s: &str) -> Sel {
    let t = s.trim().to_lowercase();
    if t.is_empty() || t == "auto" {
        return Sel::Auto;
    }
    t.parse::<usize>().map(Sel::Fixed).unwrap_or(Sel::Auto)
}

/// Giá trị cấu hình (xem `effective()` cho giá trị đang áp dụng). Windows đọc [monitor_server] output_idx; Linux đọc [linux_common] output_idx (không có auto).
pub fn selection() -> Sel {
    static S: OnceLock<Sel> = OnceLock::new();
    *S.get_or_init(|| {
        let c = crate::config::get();
        if cfg!(windows) {
            parse_sel(&c.str("monitor_server", "output_idx", "auto"))
        } else {
            match parse_sel(&c.str("linux_common", "output_idx", "0")) {
                Sel::Auto => Sel::Fixed(0),
                s => s,
            }
        }
    })
}

/// Giá trị đang áp dụng: trên Windows, chưa cài IddSampleDriver thì chỉ dùng màn hình chính (0) dù cấu hình là auto/n,
/// cấu hình trong file không bị đổi nên cài lại driver là có hiệu lực ngay. Chưa kiểm tra xong thì theo cấu hình.
pub fn effective() -> Sel {
    let sel = selection();
    if cfg!(windows) && sel != Sel::Fixed(0) && crate::idd::present() == Some(false) {
        return Sel::Fixed(0);
    }
    sel
}

pub fn is_auto() -> bool {
    effective() == Sel::Auto
}

/// Cần màn hình ảo? (auto hoặc số >= 1)
pub fn needs_virtual() -> bool {
    selection() != Sel::Fixed(0)
}

const UNSET: usize = usize::MAX;
static RESOLVED: AtomicUsize = AtomicUsize::new(UNSET);

/// Chỉ số màn hình đang dùng cho chụp hình, chuột và cảm ứng.
pub fn resolved() -> usize {
    let v = RESOLVED.load(Ordering::Relaxed);
    if v != UNSET {
        return v;
    }
    match effective() {
        Sel::Fixed(n) => n,
        Sel::Auto => legacy_auto(),
    }
}

fn set(i: usize) {
    RESOLVED.store(i, Ordering::Relaxed);
}

/// Hành vi cũ khi chưa có thiết bị nào kết nối: màn hình phụ số 1 nếu có, không thì màn hình chính.
fn legacy_auto() -> usize {
    #[cfg(windows)]
    {
        if crate::winapi::list_monitors().len() > 1 {
            return 1;
        }
    }
    0
}

pub const ERR_NO_DISPLAY: &str = "ERR: No display found for outputting video.";

/// Gọi khi có thiết bị kết nối (đang tạm dừng chụp màn hình). Bật màn hình ảo nếu cần và chốt chỉ số màn hình.
pub fn prepare() -> Result<(), String> {
    match effective() {
        Sel::Fixed(0) => {
            set(0);
            Ok(())
        }
        Sel::Fixed(n) => {
            let _ = crate::idd::activate();
            set(n);
            if screen_count() > n {
                Ok(())
            } else {
                println!("{ERR_NO_DISPLAY}");
                Err(ERR_NO_DISPLAY.into())
            }
        }
        Sel::Auto => {
            let idx = match crate::idd::activate() {
                Some(dev) => idd_index(&dev).unwrap_or_else(legacy_auto),
                None => legacy_auto(),
            };
            set(idx);
            Ok(())
        }
    }
}

/// Gọi khi thiết bị ngắt kết nối: tắt màn hình ảo.
pub fn release() {
    crate::idd::deactivate();
    RESOLVED.store(UNSET, Ordering::Relaxed);
}

fn screen_count() -> usize {
    #[cfg(windows)]
    {
        return crate::winapi::list_monitors().len();
    }
    #[allow(unreachable_code)]
    {
        1
    }
}

fn idd_index(device: &str) -> Option<usize> {
    #[cfg(windows)]
    {
        return crate::monitors::index_of(&crate::winapi::list_monitors(), device);
    }
    #[allow(unreachable_code)]
    {
        let _ = device;
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_selection() {
        assert_eq!(parse_sel("auto"), Sel::Auto);
        assert_eq!(parse_sel(" AUTO "), Sel::Auto);
        assert_eq!(parse_sel(""), Sel::Auto);
        assert_eq!(parse_sel("0"), Sel::Fixed(0));
        assert_eq!(parse_sel("2"), Sel::Fixed(2));
        assert_eq!(parse_sel("abc"), Sel::Auto);
    }
}
