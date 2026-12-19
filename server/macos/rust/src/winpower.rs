use std::time::Duration;

use crate::debug;

pub fn keep_awake() -> bool {
    #[cfg(windows)]
    {
        const ES_CONTINUOUS: u32 = 0x8000_0000;
        const ES_SYSTEM_REQUIRED: u32 = 0x0000_0001;
        const ES_DISPLAY_REQUIRED: u32 = 0x0000_0002;
        let ok = unsafe {
            crate::winapi::SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED)
        } != 0;
        if ok {
            println!("[power] Keeping the PC from turning off the screen / sleeping while the server runs.");
        } else {
            println!("[power] Could not set keep-awake mode");
        }
        ok
    }
    #[cfg(target_os = "macos")]
    {
        let ok = std::process::Command::new("caffeinate")
            .args(["-d", "-i", "-w", &std::process::id().to_string()])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .is_ok();
        if ok {
            println!("[power] Keeping the Mac from sleeping while the server runs (caffeinate).");
        } else {
            println!("[power] Could not run caffeinate");
        }
        ok
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        false
    }
}

pub fn disable_power_throttling() -> bool {
    #[cfg(windows)]
    {
        #[repr(C)]
        struct PowerThrottlingState {
            version: u32,
            control_mask: u32,
            state_mask: u32,
        }
        let st = PowerThrottlingState { version: 1, control_mask: 0x1 | 0x4, state_mask: 0 };
        unsafe {
            crate::winapi::SetProcessInformation(
                crate::winapi::GetCurrentProcess(),
                4, // ProcessPowerThrottling
                &st as *const _ as *const std::ffi::c_void,
                std::mem::size_of::<PowerThrottlingState>() as u32,
            ) != 0
        }
    }
    #[cfg(not(windows))]
    {
        false
    }
}

fn health() -> Option<(f64, usize)> {
    #[cfg(windows)]
    unsafe {
        use crate::winapi as w;
        let proc = w::GetCurrentProcess();
        let mut c: w::ProcessMemoryCounters = std::mem::zeroed();
        c.cb = std::mem::size_of::<w::ProcessMemoryCounters>() as u32;
        w::K32GetProcessMemoryInfo(proc, &mut c, c.cb);
        let mut handles = 0u32;
        w::GetProcessHandleCount(proc, &mut handles);
        Some((c.private_usage as f64 / 1048576.0, handles as usize))
    }
    #[cfg(not(windows))]
    {
        let status = std::fs::read_to_string("/proc/self/status").ok()?;
        let kb: f64 = status
            .lines()
            .find(|l| l.starts_with("VmRSS:"))
            .and_then(|l| l.split_whitespace().nth(1))
            .and_then(|v| v.parse().ok())
            .unwrap_or(0.0);
        let fds = std::fs::read_dir("/proc/self/fd").map(|d| d.count()).unwrap_or(0);
        Some((kb / 1024.0, fds))
    }
}

pub fn start_health_log(tag: &'static str) {
    if !debug::enabled() {
        return;
    }
    let interval = crate::config::get().num("winpower", "health_interval", 60.0f64);
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs_f64(interval.max(1.0)));
        match health() {
            Some((mem, handles)) => debug::log(&format!("{tag} health: memory {mem:.1} MB  handles/fds {handles}")),
            None => return,
        }
    });
}

pub fn init_process(tag: &'static str) {
    use std::sync::Once;
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        disable_power_throttling();
        start_health_log(tag);
        #[cfg(windows)]
        unsafe {
            crate::winapi::timeBeginPeriod(1);
        }
    });
}
