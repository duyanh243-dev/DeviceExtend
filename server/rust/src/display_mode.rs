//! tools/display_mode.py - tự đổi độ phân giải/hướng xoay màn hình PC cho khớp thiết bị (chỉ Windows).
//! Phần chọn chế độ là logic thuần (có test); phần gọi Win32 nằm trong `imp` (Windows).
use std::sync::OnceLock;

pub struct Settings {
    pub enabled: bool,
    pub min_pc_width: i32,
    pub max_pc_width: i32,
    pub aspect_tol: f64,
}

pub fn settings() -> &'static Settings {
    static S: OnceLock<Settings> = OnceLock::new();
    S.get_or_init(|| {
        let c = crate::config::get();
        let sec = "display_mode";
        Settings {
            enabled: c.boolean(sec, "enabled", true),
            min_pc_width: c.num(sec, "min_pc_width", 1280i32),
            max_pc_width: c.num(sec, "max_pc_width", 1920i32),
            aspect_tol: c.num(sec, "aspect_tol", 0.02f64),
        }
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mode {
    pub w: u32,
    pub h: u32,
    pub bpp: u32,
    pub freq: u32,
}

/// `_choose_mode`: ưu tiên cùng bpp, rồi tần số quét cao nhất không vượt tần số hiện tại
pub fn choose_mode(modes: &[Mode], w: u32, h: u32, cur_bpp: u32, cur_freq: u32) -> Option<usize> {
    let mut cand: Vec<usize> = (0..modes.len())
        .filter(|&i| modes[i].w == w && modes[i].h == h && modes[i].bpp == cur_bpp)
        .collect();
    if cand.is_empty() {
        cand = (0..modes.len()).filter(|&i| modes[i].w == w && modes[i].h == h).collect();
    }
    if cand.is_empty() {
        return None;
    }
    let below: Vec<usize> = cand.iter().copied().filter(|&i| modes[i].freq <= cur_freq).collect();
    let pool = if below.is_empty() { &cand } else { &below };
    // Python max() lấy phần tử đầu tiên khi bằng nhau; max_by_key của Rust lấy phần tử cuối -> duyệt ngược
    pool.iter().rev().copied().max_by_key(|&i| modes[i].freq)
}

/// `_pick_size`: kích thước (cạnh dài, cạnh ngắn) khớp tỉ lệ thiết bị
pub fn pick_size(modes: &[Mode], dev_w: i32, dev_h: i32, s: &Settings) -> Option<(u32, u32)> {
    let aspect = dev_w as f64 / dev_h as f64;
    let mut sizes: Vec<(u32, u32)> = modes.iter().map(|m| (m.w.max(m.h), m.w.min(m.h))).collect();
    sizes.sort_unstable();
    sizes.dedup();
    let ok: Vec<(u32, u32)> = sizes
        .into_iter()
        .filter(|s0| {
            s0.0 >= 640
                && s0.1 >= 480
                && s0.0 as i32 <= s.max_pc_width
                && ((s0.0 as f64 / s0.1 as f64 - aspect).abs() / aspect) <= s.aspect_tol
        })
        .collect();
    if ok.is_empty() {
        return None;
    }
    let want = s.max_pc_width.min(s.min_pc_width.max(dev_w)) as u32;
    let big: Vec<(u32, u32)> = ok.iter().copied().filter(|s0| s0.0 >= want).collect();
    if !big.is_empty() {
        return big.into_iter().min_by(|a, b| {
            let ka = (a.0, (a.0 as f64 / a.1 as f64 - aspect).abs());
            let kb = (b.0, (b.0 as f64 / b.1 as f64 - aspect).abs());
            ka.0.cmp(&kb.0).then(ka.1.partial_cmp(&kb.1).unwrap_or(std::cmp::Ordering::Equal))
        });
    }
    ok.into_iter().max()
}

// ---- API công khai (Windows: thật; hệ khác: không làm gì) --------------------------------------------------------------
#[cfg(windows)]
pub fn current_size(output_idx: usize) -> Option<(i32, i32)> {
    imp::current_size(output_idx)
}
#[cfg(not(windows))]
pub fn current_size(_output_idx: usize) -> Option<(i32, i32)> {
    None
}

#[cfg(windows)]
pub fn adapt(output_idx: usize, dev_w: i32, dev_h: i32, portrait: bool) -> Option<(i32, i32)> {
    imp::adapt(output_idx, dev_w, dev_h, portrait)
}
#[cfg(not(windows))]
pub fn adapt(_output_idx: usize, _dev_w: i32, _dev_h: i32, _portrait: bool) -> Option<(i32, i32)> {
    None
}

#[cfg(windows)]
pub fn restore() {
    imp::restore()
}
#[cfg(not(windows))]
pub fn restore() {}

#[cfg(windows)]
mod imp {
    use super::*;
    use crate::winapi::{self as w, DevModeW};
    use std::sync::Mutex;
    use std::time::Duration;

    const ENUM_CURRENT_SETTINGS: u32 = 0xFFFF_FFFF;
    const CDS_TEST: u32 = 0x2;
    const DM_POSITION: u32 = 0x20;
    const DM_DISPLAYORIENTATION: u32 = 0x80;
    const DM_PELSWIDTH: u32 = 0x0008_0000;
    const DM_PELSHEIGHT: u32 = 0x0010_0000;
    const DMDO_DEFAULT: u32 = 0;
    const DMDO_90: u32 = 1;

    struct Remembered {
        device: Vec<u16>,
        orig: DevModeW,
    }
    static STATE: Mutex<Option<Remembered>> = Mutex::new(None);
    static HOOKS: std::sync::Once = std::sync::Once::new();

    fn pick_device(output_idx: usize) -> Option<Vec<u16>> {
        let mons = w::list_monitors();
        let (i, fell_back) = crate::monitors::pick(&mons, output_idx)?;
        if fell_back {
            println!("[display] No 2nd screen -> using the primary screen.");
        }
        Some(w::wide(&mons[i].device))
    }

    fn current(device: &[u16]) -> Option<DevModeW> {
        let mut dm = DevModeW::new();
        if unsafe { w::EnumDisplaySettingsW(device.as_ptr(), ENUM_CURRENT_SETTINGS, &mut dm) } == 0 {
            None
        } else {
            Some(dm)
        }
    }

    fn all_modes(device: &[u16]) -> Vec<DevModeW> {
        let mut out = Vec::new();
        for i in 0.. {
            let mut dm = DevModeW::new();
            if unsafe { w::EnumDisplaySettingsW(device.as_ptr(), i, &mut dm) } == 0 {
                break;
            }
            out.push(dm);
        }
        out
    }

    fn to_mode(d: &DevModeW) -> Mode {
        Mode { w: d.dm_pels_width, h: d.dm_pels_height, bpp: d.dm_bits_per_pel, freq: d.dm_display_frequency }
    }

    pub fn current_size(output_idx: usize) -> Option<(i32, i32)> {
        let dev = pick_device(output_idx)?;
        let cur = current(&dev)?;
        Some((cur.dm_pels_width as i32, cur.dm_pels_height as i32))
    }

    pub fn adapt(output_idx: usize, dev_w: i32, dev_h: i32, portrait: bool) -> Option<(i32, i32)> {
        let s = settings();
        if !s.enabled {
            return None;
        }
        let device = pick_device(output_idx)?;
        let cur = current(&device)?;
        crate::debug::log(&format!(
            "[display] currently {}x{} @ {} Hz, rotation {} degrees",
            cur.dm_pels_width,
            cur.dm_pels_height,
            cur.dm_display_frequency,
            cur.dm_display_orientation * 90
        ));
        let modes = all_modes(&device);
        let infos: Vec<Mode> = modes.iter().map(to_mode).collect();
        let cur_land = (cur.dm_pels_width.max(cur.dm_pels_height), cur.dm_pels_width.min(cur.dm_pels_height));
        let size = match pick_size(&infos, dev_w, dev_h, s) {
            Some(sz) => sz,
            None => {
                println!(
                    "[display] No mode with the same aspect ratio as device {dev_w}x{dev_h}; keeping resolution {}x{}.",
                    cur_land.0, cur_land.1
                );
                match STATE.lock().unwrap().as_ref() {
                    Some(r) => (
                        r.orig.dm_pels_width.max(r.orig.dm_pels_height),
                        r.orig.dm_pels_width.min(r.orig.dm_pels_height),
                    ),
                    None => cur_land,
                }
            }
        };
        let (tw, th) = if portrait { (size.1, size.0) } else { size };
        let ori = if portrait { DMDO_90 } else { DMDO_DEFAULT };
        if (cur.dm_pels_width, cur.dm_pels_height) == (tw, th) && cur.dm_display_orientation == ori {
            println!("[display] Already at {tw}x{th} ({}), leaving as is.", if portrait { "portrait" } else { "landscape" });
            return Some((tw as i32, th as i32));
        }
        let pick = choose_mode(&infos, size.0, size.1, cur.dm_bits_per_pel, cur.dm_display_frequency)
            .or_else(|| choose_mode(&infos, size.1, size.0, cur.dm_bits_per_pel, cur.dm_display_frequency));
        let Some(idx) = pick else {
            return Some((cur.dm_pels_width as i32, cur.dm_pels_height as i32));
        };
        let mut chosen = modes[idx];
        chosen.dm_pels_width = tw;
        chosen.dm_pels_height = th;
        chosen.dm_display_orientation = ori;
        chosen.dm_fields |= DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYORIENTATION | DM_POSITION;
        chosen.dm_position_x = cur.dm_position_x;
        chosen.dm_position_y = cur.dm_position_y;
        let null = std::ptr::null_mut();
        let test = unsafe { w::ChangeDisplaySettingsExW(device.as_ptr(), &mut chosen, null, CDS_TEST, null) };
        if test != 0 {
            println!("[display] Windows rejected {tw}x{th} rotated {} degrees (code {test}), leaving as is.", ori * 90);
            return Some((cur.dm_pels_width as i32, cur.dm_pels_height as i32));
        }
        remember(&device, cur);
        let res = unsafe { w::ChangeDisplaySettingsExW(device.as_ptr(), &mut chosen, null, 0, null) };
        if res != 0 {
            println!("[display] Resolution change failed (code {res}).");
            return Some((cur.dm_pels_width as i32, cur.dm_pels_height as i32));
        }
        println!(
            "[display] Changed display to {tw}x{th} ({}) @ {} Hz (will be restored when the app disconnects / the server stops).",
            if portrait { "portrait 90 deg" } else { "landscape 0 deg" },
            chosen.dm_display_frequency
        );
        std::thread::sleep(Duration::from_secs(1));
        let now = current(&device)?;
        Some((now.dm_pels_width as i32, now.dm_pels_height as i32))
    }

    fn remember(device: &[u16], cur: DevModeW) {
        {
            let mut g = STATE.lock().unwrap();
            if g.is_none() {
                *g = Some(Remembered { device: device.to_vec(), orig: cur });
            }
        }
        install_restore_hooks();
    }

    pub fn restore() {
        let Some(r) = STATE.lock().unwrap().take() else { return };
        let mut orig = r.orig;
        let null = std::ptr::null_mut();
        let res = unsafe { w::ChangeDisplaySettingsExW(r.device.as_ptr(), &mut orig, null, 0, null) };
        if res == 0 {
            println!(
                "[display] Restored display to {}x{} @ {} Hz",
                orig.dm_pels_width, orig.dm_pels_height, orig.dm_display_frequency
            );
        } else {
            println!("[display] Restoring the resolution failed (code {res}); reset it manually in Windows Settings.");
        }
    }

    unsafe extern "system" fn ctrl_handler(ctrl_type: u32) -> i32 {
        // 2 = đóng cửa sổ console, 5 = đăng xuất, 6 = tắt máy
        if matches!(ctrl_type, 2 | 5 | 6) {
            restore();
        }
        0 // FALSE: để các handler khác tiếp tục xử lý
    }

    fn install_restore_hooks() {
        HOOKS.call_once(|| unsafe {
            if w::SetConsoleCtrlHandler(Some(ctrl_handler), 1) == 0 {
                println!("[display] Could not install the window-close handler (still restored on Ctrl+C)");
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(w: u32, h: u32, bpp: u32, freq: u32) -> Mode {
        Mode { w, h, bpp, freq }
    }
    fn st() -> Settings {
        Settings { enabled: true, min_pc_width: 1280, max_pc_width: 1920, aspect_tol: 0.02 }
    }

    #[test]
    fn chooses_highest_freq_not_above_current() {
        let modes = vec![m(1920, 1080, 32, 144), m(1920, 1080, 32, 60), m(1920, 1080, 32, 30), m(1920, 1080, 16, 59)];
        assert_eq!(choose_mode(&modes, 1920, 1080, 32, 75), Some(1)); // 60 Hz
        assert_eq!(choose_mode(&modes, 1920, 1080, 32, 20), Some(0)); // không có <=20 -> lấy cao nhất (144)
        assert_eq!(choose_mode(&modes, 1920, 1080, 8, 60), Some(1)); // không có bpp 8 -> bỏ điều kiện bpp
        assert_eq!(choose_mode(&modes, 800, 600, 32, 60), None);
    }

    #[test]
    fn picks_size_by_aspect() {
        let modes = vec![m(1024, 768, 32, 60), m(1280, 960, 32, 60), m(1920, 1440, 32, 60), m(1920, 1080, 32, 60), m(640, 480, 32, 60)];
        // iPad 4:3 1024x768 -> muốn >= 1280 rộng -> 1280x960
        assert_eq!(pick_size(&modes, 1024, 768, &st()), Some((1280, 960)));
        // thiết bị 1920x1080 -> 1920x1080
        assert_eq!(pick_size(&modes, 1920, 1080, &st()), Some((1920, 1080)));
        // không có tỉ lệ nào khớp
        assert_eq!(pick_size(&modes, 1000, 1000, &st()), None);
        // chỉ có chế độ nhỏ hơn mức muốn -> lấy lớn nhất
        let small = vec![m(1024, 768, 32, 60), m(800, 600, 32, 60)];
        assert_eq!(pick_size(&small, 2048, 1536, &st()), Some((1024, 768)));
    }
}
