//! Tạo thiết bị gốc (Root\...) và cài INF, tương đương `devcon install <inf> <hwid>`.
//! Dùng SetupAPI/newdev khai báo tay (cùng phong cách winapi.rs).
#![allow(non_snake_case, non_camel_case_types)]
use crate::winapi::wide;
use std::ffi::c_void;
use std::path::Path;

#[repr(C)]
#[derive(Clone, Copy)]
struct Guid {
    d1: u32,
    d2: u16,
    d3: u16,
    d4: [u8; 8],
}

/// ClassGUID của lớp Display (đúng như trong iddsampledriver.inf)
const DISPLAY_CLASS: Guid = Guid { d1: 0x4D36E968, d2: 0xE325, d3: 0x11CE, d4: [0xBF, 0xC1, 0x08, 0x00, 0x2B, 0xE1, 0x03, 0x18] };

#[repr(C)]
struct SpDevinfoData {
    cb_size: u32,
    class_guid: Guid,
    dev_inst: u32,
    reserved: usize,
}

#[link(name = "setupapi")]
extern "system" {
    fn SetupDiCreateDeviceInfoList(class: *const Guid, hwnd: *mut c_void) -> *mut c_void;
    fn SetupDiCreateDeviceInfoW(
        set: *mut c_void,
        name: *const u16,
        class: *const Guid,
        desc: *const u16,
        hwnd: *mut c_void,
        flags: u32,
        data: *mut SpDevinfoData,
    ) -> i32;
    fn SetupDiSetDeviceRegistryPropertyW(set: *mut c_void, data: *mut SpDevinfoData, prop: u32, buf: *const u8, size: u32) -> i32;
    fn SetupDiCallClassInstaller(func: u32, set: *mut c_void, data: *mut SpDevinfoData) -> i32;
    fn SetupDiDestroyDeviceInfoList(set: *mut c_void) -> i32;
}

#[link(name = "newdev")]
extern "system" {
    fn UpdateDriverForPlugAndPlayDevicesW(hwnd: *mut c_void, hwid: *const u16, inf: *const u16, flags: u32, reboot: *mut i32) -> i32;
}

const DICD_GENERATE_ID: u32 = 1;
const SPDRP_HARDWAREID: u32 = 1;
const DIF_REGISTERDEVICE: u32 = 0x19;
const DIF_REMOVE: u32 = 0x05;
const INSTALLFLAG_FORCE: u32 = 1;

fn last_error(what: &str) -> String {
    let e = std::io::Error::last_os_error();
    format!("{what} failed: {e} (code {})", e.raw_os_error().unwrap_or(0))
}

fn full_path(p: &Path) -> Result<Vec<u16>, String> {
    let abs = std::fs::canonicalize(p).map_err(|e| format!("{}: {e}", p.display()))?;
    let s = abs.to_string_lossy().to_string();
    Ok(wide(s.strip_prefix(r"\\?\").unwrap_or(&s)))
}

/// Cài (hoặc cập nhật) driver từ `inf` cho thiết bị có hardware id `hwid`. Thiết bị đã có thì chỉ cập nhật driver.
pub fn update_driver(inf: &Path, hwid: &str) -> Result<bool, String> {
    let inf_w = full_path(inf)?;
    let hw = wide(hwid);
    let mut reboot = 0i32;
    if unsafe { UpdateDriverForPlugAndPlayDevicesW(std::ptr::null_mut(), hw.as_ptr(), inf_w.as_ptr(), INSTALLFLAG_FORCE, &mut reboot) } == 0 {
        return Err(last_error("UpdateDriverForPlugAndPlayDevices"));
    }
    Ok(reboot != 0)
}

/// Tạo thiết bị gốc mới rồi cài driver (như `devcon install`). Lỗi giữa chừng thì xóa thiết bị vừa tạo.
pub fn install(inf: &Path, hwid: &str) -> Result<bool, String> {
    let inf_w = full_path(inf)?;
    unsafe {
        let set = SetupDiCreateDeviceInfoList(&DISPLAY_CLASS, std::ptr::null_mut());
        if set as isize == -1 {
            return Err(last_error("SetupDiCreateDeviceInfoList"));
        }
        let mut data = SpDevinfoData { cb_size: std::mem::size_of::<SpDevinfoData>() as u32, class_guid: DISPLAY_CLASS, dev_inst: 0, reserved: 0 };
        let result = (|| -> Result<bool, String> {
            if SetupDiCreateDeviceInfoW(set, wide("Display").as_ptr(), &DISPLAY_CLASS, std::ptr::null(), std::ptr::null_mut(), DICD_GENERATE_ID, &mut data) == 0 {
                return Err(last_error("SetupDiCreateDeviceInfo"));
            }
            let mut multi = wide(hwid);
            multi.push(0); // REG_MULTI_SZ: kết thúc bằng hai ký tự NUL
            if SetupDiSetDeviceRegistryPropertyW(set, &mut data, SPDRP_HARDWAREID, multi.as_ptr() as *const u8, (multi.len() * 2) as u32) == 0 {
                return Err(last_error("SetupDiSetDeviceRegistryProperty"));
            }
            if SetupDiCallClassInstaller(DIF_REGISTERDEVICE, set, &mut data) == 0 {
                return Err(last_error("SetupDiCallClassInstaller(REGISTERDEVICE)"));
            }
            let hw = wide(hwid);
            let mut reboot = 0i32;
            if UpdateDriverForPlugAndPlayDevicesW(std::ptr::null_mut(), hw.as_ptr(), inf_w.as_ptr(), INSTALLFLAG_FORCE, &mut reboot) == 0 {
                let e = last_error("UpdateDriverForPlugAndPlayDevices");
                SetupDiCallClassInstaller(DIF_REMOVE, set, &mut data); // dọn thiết bị chưa có driver
                return Err(e);
            }
            Ok(reboot != 0)
        })();
        SetupDiDestroyDeviceInfoList(set);
        result
    }
}
