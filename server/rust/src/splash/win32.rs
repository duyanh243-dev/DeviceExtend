//! Native Windows layered splash window using UpdateLayeredWindow + CreateDIBSection.
//! Animates the short ~505ms staggered sequence at 60fps, then kills the timer for
//! 0% CPU idle while waiting for main-app startup to finish.

use std::ffi::c_void;
use std::ptr;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::mpsc;
use std::thread::{self, JoinHandle};
use std::time::Instant;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, DIB_RGB_COLORS, GetDC,
    GetMonitorInfoW, HBITMAP, HDC, HGDIOBJ, MONITORINFO, MONITOR_DEFAULTTOPRIMARY,
    MonitorFromPoint, ReleaseDC, SelectObject,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow, SetProcessDpiAwarenessContext,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CREATESTRUCTW, CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow,
    DispatchMessageW, GWLP_USERDATA, GetMessageW, GetWindowLongPtrW, IDC_ARROW, KillTimer,
    LoadCursorW, MSG, PostMessageW, PostQuitMessage, RegisterClassExW, SW_SHOWNOACTIVATE,
    SetTimer, SetWindowLongPtrW, ShowWindow, TranslateMessage, ULW_ALPHA, UpdateLayeredWindow,
    WM_APP, WM_DESTROY, WM_NCCREATE, WM_TIMER, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};

use super::SplashConfig;
use super::renderer::{INTRO_DURATION_MS, LOGICAL_WIN_H, LOGICAL_WIN_W, SplashRenderer};

const WM_APP_CLOSE: u32 = WM_APP + 1;
const TIMER_ANIM_ID: usize = 1;

pub struct Win32Handle {
    hwnd_raw: AtomicIsize,
    thread: Option<JoinHandle<()>>,
}

impl Win32Handle {
    pub fn close(mut self) {
        self.close_internal();
    }

    fn close_internal(&mut self) {
        let raw = self.hwnd_raw.load(Ordering::Acquire);
        if raw != 0 {
            unsafe {
                PostMessageW(raw as HWND, WM_APP_CLOSE, 0, 0);
            }
        }
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for Win32Handle {
    fn drop(&mut self) {
        self.close_internal();
    }
}

struct WindowCtx {
    renderer: SplashRenderer,
    config: SplashConfig,
    hdc_screen: HDC,
    hdc_mem: HDC,
    hbm_dib: HBITMAP,
    old_bmp: HGDIOBJ,
    dib_pixels: *mut u32,
    win_x: i32,
    win_y: i32,
    start_at: Instant,
    close_at: Option<Instant>,
    intro_done: bool,
    timer_active: bool,
}

impl WindowCtx {
    unsafe fn tick(&mut self, hwnd: HWND) -> bool {
        let now = Instant::now();
        let elapsed_ms = now.duration_since(self.start_at).as_secs_f32() * 1000.0;

        if !self.intro_done {
            let clamped = elapsed_ms.min(INTRO_DURATION_MS);
            let src = self.renderer.render_intro_frame(clamped);
            let dst = std::slice::from_raw_parts_mut(self.dib_pixels, src.len());
            dst.copy_from_slice(src);
            if elapsed_ms >= INTRO_DURATION_MS {
                self.intro_done = true;
            }
        }

        let (alpha_u8, should_destroy) = if let Some(close_at) = self.close_at {
            let fade_out = (self.config.fade_out_ms.max(1) as f32) / 1000.0;
            let t = (now.duration_since(close_at).as_secs_f32() / fade_out).clamp(0.0, 1.0);
            if t >= 1.0 {
                (0u8, true)
            } else {
                (((1.0 - t) * 255.0).round() as u8, false)
            }
        } else {
            // Subtle 90ms window-edge reveal so background never pops harshly
            let win_alpha = (elapsed_ms / 90.0).clamp(0.0, 1.0);
            ((win_alpha * 255.0).round() as u8, false)
        };

        if should_destroy {
            return false;
        }

        let ppt_dst = POINT {
            x: self.win_x,
            y: self.win_y,
        };
        let psize = SIZE {
            cx: self.renderer.width as i32,
            cy: self.renderer.height as i32,
        };
        let ppt_src = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: alpha_u8,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };

        UpdateLayeredWindow(
            hwnd,
            self.hdc_screen,
            &ppt_dst,
            &psize,
            self.hdc_mem,
            &ppt_src,
            0,
            &blend,
            ULW_ALPHA,
        );

        let still_animating = !self.intro_done || self.close_at.is_some();
        if !still_animating && self.timer_active {
            KillTimer(hwnd, TIMER_ANIM_ID);
            self.timer_active = false;
        }
        true
    }
}

impl Drop for WindowCtx {
    fn drop(&mut self) {
        unsafe {
            if !self.hdc_mem.is_null() {
                if !self.old_bmp.is_null() {
                    SelectObject(self.hdc_mem, self.old_bmp);
                }
                if !self.hbm_dib.is_null() {
                    DeleteObject(self.hbm_dib as HGDIOBJ);
                }
                DeleteDC(self.hdc_mem);
            }
            if !self.hdc_screen.is_null() {
                ReleaseDC(ptr::null_mut(), self.hdc_screen);
            }
        }
    }
}

pub fn spawn_win32_splash(config: SplashConfig) -> Win32Handle {
    let (ready_tx, ready_rx) = mpsc::channel::<isize>();

    let thread = thread::Builder::new()
        .name("deviceextend-splash-ui".to_string())
        .spawn(move || unsafe {
            run_splash_loop(config, ready_tx);
        })
        .ok();

    let hwnd_val = ready_rx.recv().unwrap_or(0);

    Win32Handle {
        hwnd_raw: AtomicIsize::new(hwnd_val),
        thread,
    }
}

unsafe fn run_splash_loop(config: SplashConfig, ready_tx: mpsc::Sender<isize>) {
    let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);

    let h_instance = GetModuleHandleW(ptr::null());
    let class_name = wide_null("DeviceExtendSplashWindow");

    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(splash_wnd_proc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: h_instance,
        hIcon: ptr::null_mut(),
        hCursor: LoadCursorW(ptr::null_mut(), IDC_ARROW),
        hbrBackground: ptr::null_mut(),
        lpszMenuName: ptr::null(),
        lpszClassName: class_name.as_ptr(),
        hIconSm: ptr::null_mut(),
    };
    RegisterClassExW(&wc);

    let mut mi: MONITORINFO = std::mem::zeroed();
    mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    let hmon = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
    let has_mon = GetMonitorInfoW(hmon, &mut mi) != 0;

    let hwnd = CreateWindowExW(
        WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
        class_name.as_ptr(),
        wide_null("DeviceExtend").as_ptr(),
        WS_POPUP,
        0,
        0,
        LOGICAL_WIN_W as i32,
        LOGICAL_WIN_H as i32,
        ptr::null_mut(),
        ptr::null_mut(),
        h_instance,
        ptr::null_mut(),
    );

    if hwnd.is_null() {
        let _ = ready_tx.send(0);
        return;
    }

    let dpi = GetDpiForWindow(hwnd);
    let scale = if dpi >= 96 { dpi as f32 / 96.0 } else { 1.0 };
    let renderer = SplashRenderer::new(&config, scale);
    let win_w = renderer.width as i32;
    let win_h = renderer.height as i32;

    let (win_x, win_y) = if has_mon {
        let work = mi.rcWork;
        (
            work.left + ((work.right - work.left) - win_w) / 2,
            work.top + ((work.bottom - work.top) - win_h) / 2,
        )
    } else {
        (320, 200)
    };

    let hdc_screen = GetDC(ptr::null_mut());
    let hdc_mem = CreateCompatibleDC(hdc_screen);
    let mut bmi: BITMAPINFO = std::mem::zeroed();
    bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    bmi.bmiHeader.biWidth = win_w;
    bmi.bmiHeader.biHeight = -win_h;
    bmi.bmiHeader.biPlanes = 1;
    bmi.bmiHeader.biBitCount = 32;
    bmi.bmiHeader.biCompression = BI_RGB as u32;

    let mut ppv_bits: *mut c_void = ptr::null_mut();
    let hbm_dib = CreateDIBSection(
        hdc_screen,
        &bmi,
        DIB_RGB_COLORS,
        &mut ppv_bits,
        ptr::null_mut(),
        0,
    );

    if hbm_dib.is_null() || ppv_bits.is_null() {
        if !hdc_mem.is_null() {
            DeleteDC(hdc_mem);
        }
        if !hdc_screen.is_null() {
            ReleaseDC(ptr::null_mut(), hdc_screen);
        }
        DestroyWindow(hwnd);
        let _ = ready_tx.send(0);
        return;
    }

    let old_bmp = SelectObject(hdc_mem, hbm_dib as HGDIOBJ);

    let ctx = Box::new(WindowCtx {
        renderer,
        config,
        hdc_screen,
        hdc_mem,
        hbm_dib,
        old_bmp,
        dib_pixels: ppv_bits as *mut u32,
        win_x,
        win_y,
        start_at: Instant::now(),
        close_at: None,
        intro_done: false,
        timer_active: true,
    });

    let ctx_ptr = Box::into_raw(ctx);
    SetWindowLongPtrW(hwnd, GWLP_USERDATA, ctx_ptr as isize);

    (*ctx_ptr).tick(hwnd);
    ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    SetTimer(hwnd, TIMER_ANIM_ID, 16, None);

    let _ = ready_tx.send(hwnd as isize);

    let mut msg: MSG = std::mem::zeroed();
    while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
}

unsafe extern "system" fn splash_wnd_proc(
    hwnd: HWND,
    msg: u32,
    w_param: WPARAM,
    l_param: LPARAM,
) -> LRESULT {
    match msg {
        WM_NCCREATE => {
            let cs = l_param as *const CREATESTRUCTW;
            if !cs.is_null() {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, (*cs).lpCreateParams as isize);
            }
            1
        }
        WM_TIMER => {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut WindowCtx;
            if !ptr.is_null() && !(*ptr).tick(hwnd) {
                KillTimer(hwnd, TIMER_ANIM_ID);
                DestroyWindow(hwnd);
            }
            0
        }
        WM_APP_CLOSE => {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut WindowCtx;
            if !ptr.is_null() {
                if (*ptr).close_at.is_none() {
                    (*ptr).close_at = Some(Instant::now());
                }
                // Phần chính đã sẵn sàng: bỏ dở hoạt ảnh (nếu chưa xong), giữ khung hình hiện tại rồi mờ dần
                (*ptr).intro_done = true;
                if !(*ptr).timer_active {
                    SetTimer(hwnd, TIMER_ANIM_ID, 16, None);
                    (*ptr).timer_active = true;
                }
                if !(*ptr).tick(hwnd) {
                    KillTimer(hwnd, TIMER_ANIM_ID);
                    DestroyWindow(hwnd);
                }
            } else {
                DestroyWindow(hwnd);
            }
            0
        }
        WM_DESTROY => {
            KillTimer(hwnd, TIMER_ANIM_ID);
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut WindowCtx;
            if !ptr.is_null() {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                let _ = Box::from_raw(ptr);
            }
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, w_param, l_param),
    }
}

fn wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}
