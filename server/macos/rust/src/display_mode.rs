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
    pool.iter().rev().copied().max_by_key(|&i| modes[i].freq)
}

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

// ---- Public API ----
#[cfg(any(windows, target_os = "macos"))]
pub fn current_size(output_idx: usize) -> Option<(i32, i32)> {
    imp::current_size(output_idx)
}
#[cfg(not(any(windows, target_os = "macos")))]
pub fn current_size(_output_idx: usize) -> Option<(i32, i32)> {
    None
}

#[cfg(any(windows, target_os = "macos"))]
pub fn adapt(output_idx: usize, dev_w: i32, dev_h: i32, portrait: bool) -> Option<(i32, i32)> {
    imp::adapt(output_idx, dev_w, dev_h, portrait)
}
#[cfg(not(any(windows, target_os = "macos")))]
pub fn adapt(_output_idx: usize, _dev_w: i32, _dev_h: i32, _portrait: bool) -> Option<(i32, i32)> {
    None
}

#[cfg(target_os = "macos")]
pub fn reset_rotation() {
    imp::reset_rotation()
}

pub fn would_change(output_idx: usize, dev_w: i32, dev_h: i32, portrait: bool) -> bool {
    #[cfg(target_os = "macos")]
    {
        return imp::would_change(output_idx, dev_w, dev_h, portrait);
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (output_idx, dev_w, dev_h, portrait);
        true
    }
}

#[cfg(any(windows, target_os = "macos"))]
pub fn restore() {
    imp::restore()
}
#[cfg(not(any(windows, target_os = "macos")))]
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
        if matches!(ctrl_type, 2 | 5 | 6) {
            restore();
        }
        0
    }

    fn install_restore_hooks() {
        HOOKS.call_once(|| unsafe {
            if w::SetConsoleCtrlHandler(Some(ctrl_handler), 1) == 0 {
                println!("[display] Could not install the window-close handler (still restored on Ctrl+C)");
            }
        });
    }
}

// ---- macOS: CoreGraphics (resolution) + IOKit (rotation, disabled) ----
#[cfg(target_os = "macos")]
mod imp {
    use super::*;
    use std::ffi::c_void;
    use std::sync::Mutex;
    use std::time::Duration;

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGGetOnlineDisplayList(max: u32, displays: *mut u32, count: *mut u32) -> i32;
        fn CGDisplayCopyDisplayMode(display: u32) -> *mut c_void;
        fn CGDisplayCopyAllDisplayModes(display: u32, options: *const c_void) -> *const c_void;
        fn CGDisplayModeGetWidth(mode: *const c_void) -> usize;
        fn CGDisplayModeGetHeight(mode: *const c_void) -> usize;
        fn CGDisplayModeGetPixelWidth(mode: *const c_void) -> usize;
        fn CGDisplayModeGetRefreshRate(mode: *const c_void) -> f64;
        fn CGDisplayModeIsUsableForDesktopGUI(mode: *const c_void) -> bool;
        fn CGDisplayModeRelease(mode: *const c_void);
        fn CGDisplayRotation(display: u32) -> f64;
        fn CGDisplayIOServicePort(display: u32) -> u32;
        fn CGBeginDisplayConfiguration(config: *mut *mut c_void) -> i32;
        fn CGConfigureDisplayWithDisplayMode(config: *mut c_void, display: u32, mode: *const c_void, options: *const c_void) -> i32;
        fn CGCompleteDisplayConfiguration(config: *mut c_void, option: u32) -> i32;
        fn CGCancelDisplayConfiguration(config: *mut c_void) -> i32;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFArrayGetCount(arr: *const c_void) -> isize;
        fn CFArrayGetValueAtIndex(arr: *const c_void, idx: isize) -> *const c_void;
        fn CFRelease(obj: *const c_void);
        fn CFRetain(obj: *const c_void) -> *const c_void;
    }
    #[link(name = "IOKit", kind = "framework")]
    extern "C" {
        fn IOServiceRequestProbe(service: u32, options: u32) -> i32;
    }

    const FOR_APP_ONLY: u32 = 0;
    const IOFB_SET_TRANSFORM: u32 = 0x0000_0400;

    struct Remembered {
        display: u32,
        mode: *const c_void,
        w: usize,
        h: usize,
        mode_changed: bool,
        rot0: u32,
        rot_changed: bool,
    }
    unsafe impl Send for Remembered {}
    static STATE: Mutex<Option<Remembered>> = Mutex::new(None);

    fn rotate_enabled() -> bool {
        false
    }

    fn display_id(output_idx: usize) -> Option<u32> {
        let mut ids = [0u32; 16];
        let mut n = 0u32;
        if unsafe { CGGetOnlineDisplayList(16, ids.as_mut_ptr(), &mut n) } != 0 || n == 0 {
            return None;
        }
        let n = n as usize;
        if output_idx < n {
            Some(ids[output_idx])
        } else {
            println!("[display] No screen number {output_idx} -> using screen 0.");
            Some(ids[0])
        }
    }

    fn rotation(d: u32) -> u32 {
        (unsafe { CGDisplayRotation(d) }.round() as i64).rem_euclid(360) as u32
    }

    fn transform_of(deg: u32) -> u32 {
        match deg {
            90 => 0x3,
            180 => 0x6,
            270 => 0x5,
            _ => 0,
        }
    }

    fn set_rotation(d: u32, deg: u32) -> bool {
        let svc = unsafe { CGDisplayIOServicePort(d) };
        if svc == 0 {
            return false;
        }
        unsafe { IOServiceRequestProbe(svc, IOFB_SET_TRANSFORM | (transform_of(deg) << 16)) == 0 }
    }

    pub fn current_size(output_idx: usize) -> Option<(i32, i32)> {
        let d = display_id(output_idx)?;
        let m = unsafe { CGDisplayCopyDisplayMode(d) };
        if m.is_null() {
            return None;
        }
        let (mut w, mut h) = unsafe { (CGDisplayModeGetWidth(m) as i32, CGDisplayModeGetHeight(m) as i32) };
        unsafe { CGDisplayModeRelease(m) };
        if matches!(rotation(d), 90 | 270) {
            std::mem::swap(&mut w, &mut h);
        }
        Some((w, h))
    }

    struct Entry {
        mode: *const c_void,
        info: Mode,
        hidpi: bool,
    }

    fn collect(d: u32, arr: *const c_void) -> Vec<Entry> {
        let mut entries: Vec<Entry> = Vec::new();
        if arr.is_null() {
            return entries;
        }
        let _ = d;
        for i in 0..unsafe { CFArrayGetCount(arr) } {
            let m = unsafe { CFArrayGetValueAtIndex(arr, i) };
            if m.is_null() || !unsafe { CGDisplayModeIsUsableForDesktopGUI(m) } {
                continue;
            }
            let (w, h) = unsafe { (CGDisplayModeGetWidth(m) as u32, CGDisplayModeGetHeight(m) as u32) };
            let hidpi = unsafe { CGDisplayModeGetPixelWidth(m) as u32 > w };
            let fr = unsafe { CGDisplayModeGetRefreshRate(m) };
            entries.push(Entry { mode: m, info: Mode { w, h, bpp: 32, freq: if fr > 0.0 { fr as u32 } else { 60 } }, hidpi });
        }
        entries
    }

    pub fn would_change(output_idx: usize, dev_w: i32, dev_h: i32, portrait: bool) -> bool {
        let s = settings();
        if !s.enabled {
            return false;
        }
        let Some(d) = display_id(output_idx) else { return false };
        let cur = unsafe { CGDisplayCopyDisplayMode(d) };
        if cur.is_null() {
            return false;
        }
        let (cw, ch) = unsafe { (CGDisplayModeGetWidth(cur) as u32, CGDisplayModeGetHeight(cur) as u32) };
        unsafe { CGDisplayModeRelease(cur) };
        let arr = unsafe { CGDisplayCopyAllDisplayModes(d, std::ptr::null()) };
        let infos: Vec<Mode> = collect(d, arr).iter().map(|e| e.info).collect();
        if !arr.is_null() {
            unsafe { CFRelease(arr) };
        }
        let size_change = match pick_size(&infos, dev_w, dev_h, s) {
            Some((tw, th)) => (cw, ch) != (tw, th),
            None => false,
        };
        let rot_change = rotate_enabled() && portrait != matches!(rotation(d), 90 | 270);
        size_change || rot_change
    }

    pub fn adapt(output_idx: usize, dev_w: i32, dev_h: i32, portrait: bool) -> Option<(i32, i32)> {
        let s = settings();
        if !s.enabled {
            return None;
        }
        let d = display_id(output_idx)?;
        let cur = unsafe { CGDisplayCopyDisplayMode(d) };
        if cur.is_null() {
            return None;
        }
        let (cw, ch) = unsafe { (CGDisplayModeGetWidth(cur), CGDisplayModeGetHeight(cur)) };
        let cur_hidpi = unsafe { CGDisplayModeGetPixelWidth(cur) > cw };
        let cur_freq = unsafe { CGDisplayModeGetRefreshRate(cur) };
        let rot0 = rotation(d);
        let arr = unsafe { CGDisplayCopyAllDisplayModes(d, std::ptr::null()) };
        let entries = collect(d, arr);
        let infos: Vec<Mode> = entries.iter().map(|e| e.info).collect();
        let cur_land = ((cw.max(ch)) as u32, (cw.min(ch)) as u32);
        let size = pick_size(&infos, dev_w, dev_h, s);
        if size.is_none() {
            println!("[display] No mode with the same aspect ratio as device {dev_w}x{dev_h}; keeping resolution {}x{}.", cur_land.0, cur_land.1);
        }
        let (tw, th) = size.unwrap_or((cw as u32, ch as u32));
        let mut mode_changed = false;
        if (cw as u32, ch as u32) != (tw, th) {
            let want = |e: &&Entry| e.info.w == tw && e.info.h == th;
            let same: Vec<&Entry> = entries.iter().filter(want).collect();
            let pool: Vec<&Entry> = {
                let a: Vec<&Entry> = same.iter().copied().filter(|e| e.hidpi == cur_hidpi).collect();
                if a.is_empty() { same.clone() } else { a }
            };
            let pick = pool
                .iter()
                .copied()
                .filter(|e| (e.info.freq as f64) <= cur_freq.max(60.0))
                .max_by_key(|e| e.info.freq)
                .or_else(|| pool.iter().copied().max_by_key(|e| e.info.freq));
            if let Some(e) = pick {
                unsafe {
                    let mut cfg: *mut c_void = std::ptr::null_mut();
                    let mut ok = CGBeginDisplayConfiguration(&mut cfg) == 0;
                    if ok {
                        ok = CGConfigureDisplayWithDisplayMode(cfg, d, e.mode, std::ptr::null()) == 0
                            && CGCompleteDisplayConfiguration(cfg, FOR_APP_ONLY) == 0;
                        if !ok {
                            CGCancelDisplayConfiguration(cfg);
                        }
                    }
                    if ok {
                        mode_changed = true;
                        println!("[display] Changed display to {tw}x{th} (will be restored when the app disconnects / the server stops).");
                    } else {
                        println!("[display] macOS rejected the change to {tw}x{th}, leaving as is.");
                    }
                }
            }
        } else if size.is_some() {
            println!("[display] Already at {tw}x{th}, leaving as is.");
        }
        // rotation
        let want_rot: u32 = if portrait { 90 } else { 0 };
        let mut rot_changed = false;
        if rotate_enabled() && matches!(rot0, 90 | 270) != portrait {
            if set_rotation(d, want_rot) {
                rot_changed = true;
                println!("[display] Rotating display to {want_rot} degrees (experimental; restored when the app disconnects / the server stops).");
            } else {
                println!("[display] Could not rotate this display (macOS does not allow it on this Mac/display); keeping the current orientation.");
            }
        }
        if mode_changed || rot_changed {
            {
                let mut g = STATE.lock().unwrap();
                if g.is_none() {
                    unsafe { CFRetain(cur as *const c_void) };
                    *g = Some(Remembered { display: d, mode: cur, w: cw, h: ch, mode_changed, rot0, rot_changed });
                } else if let Some(r) = g.as_mut() {
                    r.mode_changed |= mode_changed;
                    r.rot_changed |= rot_changed;
                }
            }
            let expect = {
                let rotated_now = if rot_changed { portrait } else { matches!(rot0, 90 | 270) };
                let (a, b) = if mode_changed { (tw as i32, th as i32) } else { (cw as i32, ch as i32) };
                if rotated_now { (b, a) } else { (a, b) }
            };
            let t0 = std::time::Instant::now();
            while t0.elapsed() < Duration::from_millis(3000) {
                if current_size(output_idx) == Some(expect) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        unsafe {
            if !arr.is_null() {
                CFRelease(arr);
            }
            CGDisplayModeRelease(cur);
        }
        current_size(output_idx)
    }

    pub fn reset_rotation() {
        let mut ids = [0u32; 16];
        let mut n = 0u32;
        if unsafe { CGGetOnlineDisplayList(16, ids.as_mut_ptr(), &mut n) } != 0 {
            println!("[display] Could not list displays.");
            return;
        }
        for &d in ids.iter().take(n as usize) {
            let ok = set_rotation(d, 0);
            println!("[display] Display {d}: rotation reset to 0 degrees {}", if ok { "requested" } else { "failed (not supported)" });
        }
        println!("[display] If the screen is still wrong: System Preferences > Displays > Rotation = Standard, or put the Mac to sleep and wake it.");
    }

    pub fn restore() {
        let Some(r) = STATE.lock().unwrap().take() else { return };
        unsafe {
            if r.rot_changed {
                if set_rotation(r.display, r.rot0) {
                    println!("[display] Restored display rotation to {} degrees", r.rot0);
                } else {
                    println!("[display] Restoring the rotation failed; set it back in System Preferences > Displays > Rotation.");
                }
            }
            if r.mode_changed {
                let mut cfg: *mut c_void = std::ptr::null_mut();
                let ok = CGBeginDisplayConfiguration(&mut cfg) == 0
                    && CGConfigureDisplayWithDisplayMode(cfg, r.display, r.mode, std::ptr::null()) == 0
                    && CGCompleteDisplayConfiguration(cfg, FOR_APP_ONLY) == 0;
                if ok {
                    println!("[display] Restored display to {}x{}", r.w, r.h);
                } else {
                    println!("[display] Restoring the resolution failed; it is restored automatically when the server exits.");
                }
            }
            CGDisplayModeRelease(r.mode);
        }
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
        assert_eq!(choose_mode(&modes, 1920, 1080, 32, 20), Some(0));
        assert_eq!(choose_mode(&modes, 1920, 1080, 8, 60), Some(1));
        assert_eq!(choose_mode(&modes, 800, 600, 32, 60), None);
    }

    #[test]
    fn picks_size_by_aspect() {
        let modes = vec![m(1024, 768, 32, 60), m(1280, 960, 32, 60), m(1920, 1440, 32, 60), m(1920, 1080, 32, 60), m(640, 480, 32, 60)];
        assert_eq!(pick_size(&modes, 1024, 768, &st()), Some((1280, 960)));
        assert_eq!(pick_size(&modes, 1920, 1080, &st()), Some((1920, 1080)));
        assert_eq!(pick_size(&modes, 1000, 1000, &st()), None);
        let small = vec![m(1024, 768, 32, 60), m(800, 600, 32, 60)];
        assert_eq!(pick_size(&small, 2048, 1536, &st()), Some((1024, 768)));
    }
}
