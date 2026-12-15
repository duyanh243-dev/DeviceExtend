//! Chọn màn hình đang stream. Cùng quy tắc với Python (monitor_server/mouse_sv/linux_common):
//! output_idx = 0 -> màn hình chính; n > 0 -> màn hình phụ thứ n, xếp theo (left, top).
pub type DispRect = (i32, i32, i32, i32); // left, top, right, bottom

#[derive(Clone, Debug)]
pub struct Mon {
    pub rect: DispRect,
    pub primary: bool,
    pub device: String,
}

/// Trả về (chỉ số trong `mons`, true nếu phải quay về màn hình chính vì thiếu màn hình phụ)
pub fn pick(mons: &[Mon], output_idx: usize) -> Option<(usize, bool)> {
    if mons.is_empty() {
        return None;
    }
    let primary = mons.iter().position(|m| m.primary).unwrap_or(0);
    if output_idx == 0 {
        return Some((primary, false));
    }
    let mut extras: Vec<usize> = (0..mons.len()).filter(|&i| i != primary).collect();
    extras.sort_by_key(|&i| (mons[i].rect.0, mons[i].rect.1));
    match extras.get(output_idx - 1) {
        Some(&i) => Some((i, false)),
        None => Some((primary, true)),
    }
}

/// Chỉ số `output_idx` (>0) của màn hình có tên thiết bị `device`; None nếu không có hoặc là màn hình chính.
pub fn index_of(mons: &[Mon], device: &str) -> Option<usize> {
    (1..mons.len()).find(|&n| matches!(pick(mons, n), Some((i, false)) if mons[i].device == device))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn m(l: i32, p: bool) -> Mon {
        Mon { rect: (l, 0, l + 100, 100), primary: p, device: String::new() }
    }
    #[test]
    fn finds_output_index_by_device_name() {
        let mut v = vec![m(1920, false), m(0, true), m(-1000, false)];
        v[0].device = "B".into();
        v[1].device = "A".into();
        v[2].device = "C".into();
        assert_eq!(index_of(&v, "C"), Some(1));
        assert_eq!(index_of(&v, "B"), Some(2));
        assert_eq!(index_of(&v, "A"), None); // màn hình chính
        assert_eq!(index_of(&v, "Z"), None);
    }

    #[test]
    fn picks_like_python() {
        let v = vec![m(1920, false), m(0, true), m(-1000, false)];
        assert_eq!(pick(&v, 0), Some((1, false)));
        assert_eq!(pick(&v, 1), Some((2, false)));
        assert_eq!(pick(&v, 2), Some((0, false)));
        assert_eq!(pick(&v, 3), Some((1, true)));
        assert_eq!(pick(&[], 1), None);
    }
}
