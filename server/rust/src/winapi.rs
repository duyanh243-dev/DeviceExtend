//! Khai báo trực tiếp các hàm Win32 cần dùng (không cần crate windows/winapi).
//! Cấu trúc dữ liệu giống hệt các lớp ctypes trong mouse_sv.py / keyboard_sv.py / touch_sv.py.
#![allow(non_snake_case, non_camel_case_types, dead_code)]
use crate::monitors::{DispRect, Mon};
use std::ffi::c_void;

pub type Handle = *mut c_void;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[repr(C)]
pub struct CursorInfo {
    pub cb_size: u32,
    pub flags: u32,
    pub h_cursor: Handle,
    pub pt: Point,
}

#[repr(C)]
pub struct MonitorInfoExW {
    pub cb_size: u32,
    pub rc_monitor: Rect,
    pub rc_work: Rect,
    pub flags: u32,
    pub sz_device: [u16; 32],
}

/// DEVMODEW với phần union của màn hình (dmPosition + dmDisplayOrientation) trải phẳng. Kích thước 220 byte.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct DevModeW {
    pub dm_device_name: [u16; 32],
    pub dm_spec_version: u16,
    pub dm_driver_version: u16,
    pub dm_size: u16,
    pub dm_driver_extra: u16,
    pub dm_fields: u32,
    pub dm_position_x: i32,
    pub dm_position_y: i32,
    pub dm_display_orientation: u32,
    pub dm_display_fixed_output: u32,
    pub dm_color: i16,
    pub dm_duplex: i16,
    pub dm_y_resolution: i16,
    pub dm_tt_option: i16,
    pub dm_collate: i16,
    pub dm_form_name: [u16; 32],
    pub dm_log_pixels: u16,
    pub dm_bits_per_pel: u32,
    pub dm_pels_width: u32,
    pub dm_pels_height: u32,
    pub dm_display_flags: u32,
    pub dm_display_frequency: u32,
    pub dm_icm_method: u32,
    pub dm_icm_intent: u32,
    pub dm_media_type: u32,
    pub dm_dither_type: u32,
    pub dm_reserved1: u32,
    pub dm_reserved2: u32,
    pub dm_panning_width: u32,
    pub dm_panning_height: u32,
}
const _: () = assert!(std::mem::size_of::<DevModeW>() == 220);

impl DevModeW {
    pub fn new() -> DevModeW {
        let mut d: DevModeW = unsafe { std::mem::zeroed() };
        d.dm_size = std::mem::size_of::<DevModeW>() as u16;
        d
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct MouseInput {
    pub dx: i32,
    pub dy: i32,
    pub mouse_data: u32,
    pub flags: u32,
    pub time: u32,
    pub extra: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct KeybdInput {
    pub vk: u16,
    pub scan: u16,
    pub flags: u32,
    pub time: u32,
    pub extra: usize,
}

#[repr(C)]
pub union InputUnion {
    pub mi: MouseInput,
    pub ki: KeybdInput,
}

#[repr(C)]
pub struct Input {
    pub kind: u32,
    pub u: InputUnion,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct PointerInfo {
    pub pointer_type: u32,
    pub pointer_id: u32,
    pub frame_id: u32,
    pub pointer_flags: u32,
    pub source_device: Handle,
    pub hwnd_target: Handle,
    pub pt_pixel_location: Point,
    pub pt_himetric_location: Point,
    pub pt_pixel_location_raw: Point,
    pub pt_himetric_location_raw: Point,
    pub dw_time: u32,
    pub history_count: u32,
    pub input_data: i32,
    pub dw_key_states: u32,
    pub performance_count: u64,
    pub button_change_type: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct PointerTouchInfo {
    pub pointer_info: PointerInfo,
    pub touch_flags: u32,
    pub touch_mask: u32,
    pub rc_contact: Rect,
    pub rc_contact_raw: Rect,
    pub orientation: u32,
    pub pressure: u32,
}

#[repr(C)]
pub struct ProcessMemoryCounters {
    pub cb: u32,
    pub page_fault_count: u32,
    pub peak_working_set_size: usize,
    pub working_set_size: usize,
    pub quota_peak_paged_pool_usage: usize,
    pub quota_paged_pool_usage: usize,
    pub quota_peak_non_paged_pool_usage: usize,
    pub quota_non_paged_pool_usage: usize,
    pub pagefile_usage: usize,
    pub peak_pagefile_usage: usize,
    pub private_usage: usize,
}

pub type MonitorEnumProc = unsafe extern "system" fn(Handle, Handle, *mut Rect, isize) -> i32;

#[link(name = "user32")]
extern "system" {
    pub fn SetCursorPos(x: i32, y: i32) -> i32;
    pub fn GetCursorInfo(pci: *mut CursorInfo) -> i32;
    pub fn mouse_event(flags: u32, dx: u32, dy: u32, data: u32, extra: usize);
    pub fn SendInput(n: u32, inputs: *const Input, size: i32) -> u32;
    pub fn MapVirtualKeyW(code: u32, map_type: u32) -> u32;
    pub fn GetSystemMetrics(index: i32) -> i32;
    pub fn GetForegroundWindow() -> Handle;
    pub fn GetWindowThreadProcessId(hwnd: Handle, pid: *mut u32) -> u32;
    pub fn SetProcessDPIAware() -> i32;
    pub fn EnumDisplayMonitors(hdc: Handle, clip: *const Rect, cb: Option<MonitorEnumProc>, data: isize) -> i32;
    pub fn GetMonitorInfoW(h: Handle, mi: *mut MonitorInfoExW) -> i32;
    pub fn EnumDisplaySettingsW(device: *const u16, mode: u32, dm: *mut DevModeW) -> i32;
    pub fn ChangeDisplaySettingsExW(device: *const u16, dm: *mut DevModeW, hwnd: Handle, flags: u32, lparam: *mut c_void) -> i32;
    pub fn InitializeTouchInjection(max: u32, mode: u32) -> i32;
    pub fn InjectTouchInput(count: u32, contacts: *const PointerTouchInfo) -> i32;
}

#[link(name = "shcore")]
extern "system" {
    pub fn SetProcessDpiAwareness(value: i32) -> i32;
}

#[link(name = "shell32")]
extern "system" {
    pub fn IsUserAnAdmin() -> i32;
    pub fn ShellExecuteW(hwnd: Handle, op: *const u16, file: *const u16, params: *const u16, dir: *const u16, show: i32) -> Handle;
}

#[link(name = "kernel32")]
extern "system" {
    pub fn GetLastError() -> u32;
    pub fn GetCurrentProcess() -> Handle;
    pub fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
    pub fn CloseHandle(h: Handle) -> i32;
    pub fn QueryFullProcessImageNameW(h: Handle, flags: u32, buf: *mut u16, size: *mut u32) -> i32;
    pub fn SetThreadExecutionState(flags: u32) -> u32;
    pub fn SetProcessInformation(h: Handle, class: i32, info: *const c_void, size: u32) -> i32;
    pub fn SetConsoleCtrlHandler(handler: Option<unsafe extern "system" fn(u32) -> i32>, add: i32) -> i32;
    pub fn GetProcessHandleCount(h: Handle, count: *mut u32) -> i32;
    pub fn K32GetProcessMemoryInfo(h: Handle, counters: *mut ProcessMemoryCounters, cb: u32) -> i32;
}

#[link(name = "advapi32")]
extern "system" {
    pub fn OpenProcessToken(h: Handle, access: u32, token: *mut Handle) -> i32;
    pub fn GetTokenInformation(token: Handle, class: i32, info: *mut c_void, len: u32, ret: *mut u32) -> i32;
}

#[link(name = "winmm")]
extern "system" {
    pub fn timeBeginPeriod(period: u32) -> u32;
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn from_wide(s: &[u16]) -> String {
    let end = s.iter().position(|&c| c == 0).unwrap_or(s.len());
    String::from_utf16_lossy(&s[..end])
}

unsafe extern "system" fn monitor_cb(h: Handle, _dc: Handle, _r: *mut Rect, data: isize) -> i32 {
    let list = &mut *(data as *mut Vec<Mon>);
    let mut mi: MonitorInfoExW = std::mem::zeroed();
    mi.cb_size = std::mem::size_of::<MonitorInfoExW>() as u32;
    if GetMonitorInfoW(h, &mut mi) != 0 {
        let r = mi.rc_monitor;
        list.push(Mon {
            rect: (r.left, r.top, r.right, r.bottom),
            primary: mi.flags & 1 != 0,
            device: from_wide(&mi.sz_device),
        });
    }
    1
}

/// win32api.EnumDisplayMonitors + GetMonitorInfo
pub fn list_monitors() -> Vec<Mon> {
    let mut list: Vec<Mon> = Vec::new();
    unsafe {
        EnumDisplayMonitors(std::ptr::null_mut(), std::ptr::null(), Some(monitor_cb), &mut list as *mut Vec<Mon> as isize);
    }
    list
}

pub fn display_rect(output_idx: usize) -> Option<DispRect> {
    let mons = list_monitors();
    crate::monitors::pick(&mons, output_idx).map(|(i, _)| mons[i].rect)
}

/// dmDisplayOrientation hiện tại của màn hình được stream (0 ngang, 1 = xoay 90, 2 = 180, 3 = 270)
pub fn orientation(output_idx: usize) -> Option<u32> {
    let mons = list_monitors();
    let (i, _) = crate::monitors::pick(&mons, output_idx)?;
    let dev = wide(&mons[i].device);
    let mut dm = DevModeW::new();
    if unsafe { EnumDisplaySettingsW(dev.as_ptr(), 0xFFFF_FFFF, &mut dm) } == 0 {
        None
    } else {
        Some(dm.dm_display_orientation)
    }
}

pub fn enable_dpi_awareness() {
    unsafe {
        if SetProcessDpiAwareness(2) != 0 {
            SetProcessDPIAware();
        }
    }
}

pub fn cursor_pos() -> Option<(i32, i32)> {
    unsafe {
        let mut info = CursorInfo {
            cb_size: std::mem::size_of::<CursorInfo>() as u32,
            flags: 0,
            h_cursor: std::ptr::null_mut(),
            pt: Point::default(),
        };
        if GetCursorInfo(&mut info) == 0 || info.flags & 1 == 0 {
            return None;
        }
        Some((info.pt.x, info.pt.y))
    }
}

pub fn is_admin() -> bool {
    unsafe { IsUserAnAdmin() != 0 }
}
