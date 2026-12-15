//! Thông báo bóng (balloon/toast) của Windows khi ứng dụng thu về khay hệ thống.
//! Ưu tiên bóng trên chính biểu tượng khay của ứng dụng (NIM_MODIFY + NIF_INFO); dự phòng: biểu tượng tạm xoá sau vài giây.
//! Chạy trong luồng riêng nên không làm chậm vòng lặp giao diện; lỗi chỉ được ghi log, không bao giờ làm hỏng ứng dụng.
use crate::winapi::{wide, Handle};
use std::ptr::null_mut;
use std::time::Duration;

const NIM_ADD: u32 = 0;
const NIM_MODIFY: u32 = 1;
const NIM_DELETE: u32 = 2;
const NIF_ICON: u32 = 0x2;
const NIF_TIP: u32 = 0x4;
const NIF_INFO: u32 = 0x10;
const NIIF_INFO: u32 = 0x1;
const HWND_MESSAGE: isize = -3;
const IDI_APPLICATION: usize = 32512;

#[repr(C)]
struct Guid {
    d1: u32,
    d2: u16,
    d3: u16,
    d4: [u8; 8],
}

#[repr(C)]
struct NotifyIconData {
    cb_size: u32,
    hwnd: Handle,
    id: u32,
    flags: u32,
    callback_message: u32,
    icon: Handle,
    tip: [u16; 128],
    state: u32,
    state_mask: u32,
    info: [u16; 256],
    timeout_or_version: u32,
    info_title: [u16; 64],
    info_flags: u32,
    guid: Guid,
    balloon_icon: Handle,
}

#[link(name = "shell32")]
extern "system" {
    fn Shell_NotifyIconW(message: u32, data: *mut NotifyIconData) -> i32;
}

#[link(name = "user32")]
extern "system" {
    fn CreateWindowExW(ex: u32, class: *const u16, name: *const u16, style: u32, x: i32, y: i32, w: i32, h: i32, parent: Handle, menu: Handle, inst: Handle, param: *mut std::ffi::c_void) -> Handle;
    fn DestroyWindow(hwnd: Handle) -> i32;
    fn LoadIconW(inst: Handle, name: *const u16) -> Handle;
    fn EnumWindows(cb: extern "system" fn(Handle, isize) -> i32, lparam: isize) -> i32;
    fn GetWindowThreadProcessId(h: Handle, pid: *mut u32) -> u32;
    fn GetClassNameW(h: Handle, buf: *mut u16, max: i32) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentProcessId() -> u32;
}

struct Find {
    pid: u32,
    found: Handle,
}

extern "system" fn each_window(h: Handle, lparam: isize) -> i32 {
    unsafe {
        let f = &mut *(lparam as *mut Find);
        let mut pid = 0u32;
        GetWindowThreadProcessId(h, &mut pid);
        if pid == f.pid {
            let mut buf = [0u16; 64];
            let n = GetClassNameW(h, buf.as_mut_ptr(), 64);
            if n > 0 && String::from_utf16_lossy(&buf[..n as usize]) == "tray_icon_app" {
                f.found = h;
                return 0;
            }
        }
        1
    }
}

/// Hiện bóng thông báo NGAY TRÊN biểu tượng khay sẵn có của ứng dụng (cửa sổ ẩn của thư viện tray-icon), không thêm biểu tượng mới.
/// Dò id của biểu tượng bằng NIM_MODIFY: Windows trả về 0 nếu id đó không tồn tại nên dò thử là an toàn.
unsafe fn balloon_on_own_icon(title: &str, text: &str) -> bool {
    let mut f = Find { pid: GetCurrentProcessId(), found: null_mut() };
    EnumWindows(each_window, &mut f as *mut Find as isize);
    if f.found.is_null() {
        return false;
    }
    for id in 0..16u32 {
        let mut d: NotifyIconData = std::mem::zeroed();
        d.cb_size = std::mem::size_of::<NotifyIconData>() as u32;
        d.hwnd = f.found;
        d.id = id;
        d.flags = NIF_INFO;
        d.info_flags = NIIF_INFO;
        copy_wide(&mut d.info_title, title);
        copy_wide(&mut d.info, text);
        if Shell_NotifyIconW(NIM_MODIFY, &mut d) != 0 {
            return true;
        }
    }
    false
}

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(name: *const u16) -> Handle;
}

fn copy_wide<const N: usize>(dst: &mut [u16; N], s: &str) {
    for (i, c) in s.encode_utf16().take(N - 1).enumerate() {
        dst[i] = c;
    }
}

/// Hiện một thông báo rồi tự dọn sau `secs` giây (không chặn người gọi).
pub fn show(title: &str, text: &str, secs: u64) {
    let (title, text) = (title.to_string(), text.to_string());
    std::thread::spawn(move || unsafe {
        if balloon_on_own_icon(&title, &text) {
            return;
        }
        // không tìm được biểu tượng khay của ứng dụng: dùng biểu tượng tạm (sẽ thấy thêm 1 icon vài giây)
        let class = wide("STATIC");
        let hwnd = CreateWindowExW(0, class.as_ptr(), null_mut(), 0, 0, 0, 0, 0, HWND_MESSAGE as Handle, null_mut(), null_mut(), null_mut());
        if hwnd.is_null() {
            println!("[gui] Could not show the tray notification (no helper window).");
            return;
        }
        // icon của chính exe (tài nguyên số 1, xem build.rs); không có thì dùng icon mặc định của Windows
        let mut icon = LoadIconW(GetModuleHandleW(std::ptr::null()), 1usize as *const u16);
        if icon.is_null() {
            icon = LoadIconW(null_mut(), IDI_APPLICATION as *const u16);
        }
        let mut d: NotifyIconData = std::mem::zeroed();
        d.cb_size = std::mem::size_of::<NotifyIconData>() as u32;
        d.hwnd = hwnd;
        d.id = 9001;
        d.flags = NIF_ICON | NIF_TIP | NIF_INFO;
        d.icon = icon;
        d.info_flags = NIIF_INFO;
        copy_wide(&mut d.tip, "DeviceExtend");
        copy_wide(&mut d.info_title, &title);
        copy_wide(&mut d.info, &text);
        if Shell_NotifyIconW(NIM_ADD, &mut d) == 0 {
            println!("[gui] Could not show the tray notification.");
        }
        std::thread::sleep(Duration::from_secs(secs));
        Shell_NotifyIconW(NIM_DELETE, &mut d);
        DestroyWindow(hwnd);
    });
}

/// Thông báo "đã thu về khay".
pub fn tray_hint() {
    show(
        "DeviceExtend is still running",
        "The window was closed, but the server keeps running in the system tray. Click the tray icon to open it again, or right-click it and choose Quit to exit.",
        8,
    );
}
