//! Quản lý màn hình ảo IddSampleDriver (https://github.com/ge9/IddSampleDriver), chỉ Windows.
//!  - Lúc khởi động: nếu thiếu driver thì hỏi (lần đầu) hoặc tự cài (idd_auto_install = true); nếu đang bật thì tắt đi.
//!  - Có thiết bị kết nối: bật. Ngắt kết nối: tắt.
//! Cấu hình trong [virtual_display]: idd_auto_install = ask | true | false, idd_url.
#[cfg(windows)]
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub const DEFAULT_URL: &str = "https://github.com/ge9/IddSampleDriver/releases/download/0.0.1.4/IddSampleDriver.zip";
/// SHA-256 của gói 0.0.1.4. Chỉ kiểm tra khi dùng đúng DEFAULT_URL.
pub const DEFAULT_SHA256: &str = "e93b88f31ce3201814cba1fb4e11eb43e6f991f4d2a5e33145728a8dbfdd4eb7";
pub const HWID: &str = r"Root\IddSampleDriver";
pub const OPTION_TXT: &str = r"C:\IddSampleDriver\option.txt";

// ---- phần thuần túy (có kiểm thử) ---------------------------------------------------------------------------
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    Missing,
    /// ConfigManagerErrorCode (0 = đang chạy, 22 = đã tắt, 28 = chưa có driver) và instance id
    Present { code: u32, id: String },
}

impl State {
    pub fn running(&self) -> bool {
        matches!(self, State::Present { code: 0, .. })
    }
}

pub fn parse_state(out: &str) -> Option<State> {
    let line = out.lines().map(str::trim).find(|l| l.starts_with("STATE "))?;
    let rest = &line[6..];
    if rest == "missing" {
        return Some(State::Missing);
    }
    let (code, id) = rest.split_once(' ')?;
    Some(State::Present { code: code.parse().ok()?, id: id.trim().to_string() })
}

static FLAG_OVERRIDE: Mutex<Option<String>> = Mutex::new(None);

/// "true" | "false" | "ask"
pub fn auto_install_flag() -> String {
    if let Some(v) = FLAG_OVERRIDE.lock().unwrap().clone() {
        return v;
    }
    match crate::config::get().str("virtual_display", "idd_auto_install", "ask").trim().to_lowercase().as_str() {
        "true" | "yes" | "1" => "true".into(),
        "false" | "no" | "0" => "false".into(),
        _ => "ask".into(),
    }
}

/// Giao diện đổi cờ: có hiệu lực ngay trong tiến trình (config đã được ghi bởi bên gọi).
pub fn apply_flag(v: &str) {
    *FLAG_OVERRIDE.lock().unwrap() = Some(v.to_string());
}

fn save_flag(v: &str) {
    *FLAG_OVERRIDE.lock().unwrap() = Some(v.to_string());
    if let Err(e) = crate::config::set_value("virtual_display", "idd_auto_install", v) {
        println!("[idd] could not save idd_auto_install = {v} to config.cfg: {e}");
    }
}

// ---- API dùng ở nơi khác (Windows thật; nền tảng khác là hàm rỗng) -------------------------------------------
pub fn startup() {
    #[cfg(windows)]
    imp::startup();
}

/// Người dùng bấm "Install" trong Add-ons: cài ngay (bỏ qua cờ idd_auto_install), chạy ở luồng riêng.
pub fn install_async() {
    #[cfg(windows)]
    imp::install_manual();
    #[cfg(not(windows))]
    println!("[idd] The virtual display driver is only available on Windows.");
}

// 0 = chưa biết, 1 = đã cài IddSampleDriver, 2 = chưa cài
static PRESENT: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// Đã cài IddSampleDriver chưa (None = chưa kiểm tra xong). Giao diện dùng để khoá ô "Monitor Output Index".
pub fn present() -> Option<bool> {
    match PRESENT.load(std::sync::atomic::Ordering::Relaxed) {
        1 => Some(true),
        2 => Some(false),
        _ => None,
    }
}

fn set_present(v: bool) {
    PRESENT.store(if v { 1 } else { 2 }, std::sync::atomic::Ordering::Relaxed);
}

/// Kiểm tra ngầm (PowerShell chậm ~1 s nên chạy luồng riêng) và ghi nhận kết quả cho `present()`.
pub fn refresh_present_async() {
    #[cfg(windows)]
    {
        let _ = std::thread::Builder::new().name("idd-detect".into()).spawn(|| {
            if let Ok(st) = imp::state() {
                set_present(matches!(st, State::Present { .. }));
            }
        });
    }
    #[cfg(not(windows))]
    set_present(false);
}

/// Bật màn hình ảo cho thiết bị vừa kết nối. Trả về tên thiết bị màn hình (vd `\\.\DISPLAY3`) nếu có.
pub fn activate() -> Option<String> {
    #[cfg(windows)]
    {
        return imp::activate();
    }
    #[allow(unreachable_code)]
    None
}

/// Tắt màn hình ảo (thiết bị ngắt kết nối hoặc thoát chương trình).
pub fn deactivate() {
    #[cfg(windows)]
    imp::deactivate();
}

#[cfg(windows)]
mod imp {
    use super::*;
    use crate::ffmpeg_dl::{base64, ps_quote};
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    static IDD_MON: Mutex<Option<String>> = Mutex::new(None);

    fn powershell(script: &str) -> Result<String, String> {
        let utf16: Vec<u8> = script.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
        let mut cmd = Command::new("powershell");
        cmd.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-EncodedCommand", &base64(&utf16)]);
        cmd.stdin(Stdio::null());
        crate::h264_server::hide_window(&mut cmd);
        let out = cmd.output().map_err(|e| format!("cannot start PowerShell: {e}"))?;
        let text = String::from_utf8_lossy(&out.stdout).to_string();
        if out.status.success() {
            Ok(text)
        } else {
            let err = String::from_utf8_lossy(&out.stderr);
            let msg = if err.trim().is_empty() { text.trim().to_string() } else { err.trim().to_string() };
            Err(msg.chars().take(500).collect())
        }
    }

    pub fn state() -> Result<State, String> {
        let script = format!(
            "$ErrorActionPreference='SilentlyContinue'; \
             $d = Get-CimInstance Win32_PnPEntity | Where-Object {{ $_.HardwareID -and (($_.HardwareID | ForEach-Object {{ $_.ToLower() }}) -contains {}) }} | Select-Object -First 1; \
             if (-not $d) {{ 'STATE missing' }} else {{ 'STATE ' + $d.ConfigManagerErrorCode + ' ' + $d.DeviceID }}",
            ps_quote(&HWID.to_lowercase())
        );
        let out = powershell(&script)?;
        parse_state(&out).ok_or_else(|| format!("unexpected PowerShell output: {}", out.trim()))
    }

    fn set_enabled(id: &str, on: bool) -> Result<(), String> {
        let cmd = if on { "Enable-PnpDevice" } else { "Disable-PnpDevice" };
        powershell(&format!("$ErrorActionPreference='Stop'; {cmd} -InstanceId {} -Confirm:$false; 'OK'", ps_quote(id))).map(|_| ())
    }

    fn monitor_names() -> Vec<String> {
        crate::winapi::list_monitors().into_iter().map(|m| m.device).collect()
    }

    pub fn activate() -> Option<String> {
        let st = match state() {
            Ok(s) => s,
            Err(e) => {
                println!("[idd] cannot check IddSampleDriver: {e}");
                return None;
            }
        };
        let (code, id) = match st {
            State::Missing => return None,
            State::Present { code, id } => (code, id),
        };
        if code == 0 {
            // đã bật sẵn (kết nối lại): dùng màn hình đã ghi nhận nếu còn
            let known = IDD_MON.lock().unwrap().clone();
            return known.filter(|d| monitor_names().contains(d));
        }
        let before = monitor_names();
        println!("[idd] Enabling IddSampleDriver (virtual display) ...");
        if let Err(e) = set_enabled(&id, true) {
            println!("[idd] could not enable IddSampleDriver: {e}");
            return None;
        }
        let end = Instant::now() + Duration::from_secs(15);
        while Instant::now() < end {
            if let Some(new) = monitor_names().into_iter().find(|n| !before.contains(n)) {
                println!("[idd] Virtual display ready: {new}");
                std::thread::sleep(Duration::from_millis(500)); // cho Windows xếp xong màn hình mới
                *IDD_MON.lock().unwrap() = Some(new.clone());
                return Some(new);
            }
            std::thread::sleep(Duration::from_millis(300));
        }
        println!("[idd] The virtual display did not appear within 15 seconds (check Win+P -> Extend).");
        None
    }

    pub fn deactivate() {
        if let Ok(State::Present { code: 0, id }) = state() {
            println!("[idd] Disabling IddSampleDriver (virtual display) ...");
            if let Err(e) = set_enabled(&id, false) {
                println!("[idd] could not disable IddSampleDriver: {e}");
            }
        }
        *IDD_MON.lock().unwrap() = None;
    }

    fn exe_tools_dir() -> Option<PathBuf> {
        crate::paths::prepare();
        crate::paths::download_dir()
    }

    fn download_package(tools: &Path) -> Result<(), String> {
        let url = crate::config::get().opt_str("virtual_display", "idd_url").unwrap_or_else(|| DEFAULT_URL.to_string());
        let zip = tools.join("IddSampleDriver-download.zip");
        let hash_check = if url == DEFAULT_URL {
            format!(
                "$h=(Get-FileHash -Algorithm SHA256 -LiteralPath $zip).Hash; if ($h -ne '{DEFAULT_SHA256}') {{ Remove-Item -LiteralPath $zip -Force; throw ('SHA-256 mismatch, the download was refused: ' + $h) }}"
            )
        } else {
            String::new()
        };
        // gói mặc định đã tải rồi thì dùng lại (vẫn kiểm SHA-256); URL tuỳ chỉnh thì luôn tải mới
        let fetch = {
            let get = format!("Invoke-WebRequest -UseBasicParsing -Uri {} -OutFile $zip", ps_quote(&url));
            if url == DEFAULT_URL {
                format!("if (-not (Test-Path -LiteralPath $zip)) {{ {get} }}")
            } else {
                get
            }
        };
        println!("[idd] Downloading {url} (reuses data/cache/download if already there)");
        let script = format!(
            "$ErrorActionPreference='Stop'; $ProgressPreference='SilentlyContinue'; \
             [Net.ServicePointManager]::SecurityProtocol=[Net.SecurityProtocolType]::Tls12; \
             $zip={}; {fetch}; {hash_check}; \
             Expand-Archive -LiteralPath $zip -DestinationPath {} -Force; 'OK'",
            ps_quote(&zip.to_string_lossy()),
            ps_quote(&tools.to_string_lossy())
        );
        powershell(&script).map(|_| ())
    }

    fn place_option_txt(pkg: &Path) -> Result<(), String> {
        let target = Path::new(OPTION_TXT);
        if target.is_file() {
            return Ok(()); // giữ cấu hình của người dùng
        }
        std::fs::create_dir_all(target.parent().unwrap()).map_err(|e| format!("cannot create C:\\IddSampleDriver: {e}"))?;
        let src = pkg.join("option.txt");
        if src.is_file() {
            std::fs::copy(&src, target).map_err(|e| format!("cannot copy option.txt: {e}"))?;
        } else {
            std::fs::write(target, "1\n 1024, 768, 60\n 1280, 720, 60\n 1920, 1080, 60\n").map_err(|e| e.to_string())?;
        }
        println!("[idd] Created {OPTION_TXT} (monitor count and resolutions; edit it, then the virtual display reloads on the next enable).");
        Ok(())
    }

    /// Đưa chứng chỉ của gói driver vào kho tin cậy của máy (giống installCert.bat nhưng chạy ngầm, không hiện cửa sổ, không dừng chờ phím).
    fn trust_certificate(pkg: &Path) -> Result<(), String> {
        let cer = std::fs::read_dir(pkg)
            .map_err(|e| format!("cannot read {}: {e}", pkg.display()))?
            .filter_map(Result::ok)
            .map(|e| e.path())
            .find(|p| p.extension().map(|x| x.eq_ignore_ascii_case("cer")).unwrap_or(false));
        let Some(cer) = cer else { return Ok(()) };
        for store in ["root", "TrustedPublisher"] {
            let mut cmd = Command::new("certutil");
            cmd.args(["-addstore", "-f", store]).arg(&cer).stdin(Stdio::null());
            crate::h264_server::hide_window(&mut cmd);
            let out = cmd.output().map_err(|e| format!("cannot run certutil: {e}"))?;
            if !out.status.success() {
                let text = String::from_utf8_lossy(&out.stdout);
                return Err(format!("certutil -addstore {store} failed ({}): {}", out.status, text.trim().chars().take(300).collect::<String>()));
            }
        }
        println!("[idd] Driver certificate added to the Windows trusted stores.");
        Ok(())
    }

    fn step(text: &str) {
        crate::status::plugin_busy(crate::status::Plugin::Idd, text, None, "—");
    }

    fn install() -> Result<(), String> {
        step("Downloading IddSampleDriver ...");
        let tools = exe_tools_dir().ok_or("cannot find the program folder")?;
        std::fs::create_dir_all(&tools).map_err(|e| format!("cannot create {}: {e}", tools.display()))?;
        download_package(&tools)?;
        step("Preparing the driver ...");
        let pkg = tools.join("IddSampleDriver");
        let inf = pkg.join("iddsampledriver.inf");
        if !inf.is_file() {
            return Err(format!("{} not found in the package", inf.display()));
        }
        place_option_txt(&pkg)?;
        step("Trusting the driver certificate ...");
        trust_certificate(&pkg)?;
        step("Installing the driver ...");
        match state()? {
            State::Missing => {
                println!("[idd] Installing the driver directly ...");
                let reboot = crate::devinstall::install(&inf, HWID)?;
                if reboot {
                    println!("[idd] Windows asks for a restart to finish the installation.");
                }
            }
            State::Present { code: 0, .. } | State::Present { code: 22, .. } => {}
            State::Present { .. } => {
                println!("[idd] The device exists without a working driver, updating the driver ...");
                crate::devinstall::update_driver(&inf, HWID)?;
            }
        }
        match state()? {
            State::Missing => Err("the device did not appear after installing".into()),
            State::Present { .. } => Ok(()),
        }
    }

    fn handle_missing() {
        match auto_install_flag().as_str() {
            "false" => {
                println!("[idd] IddSampleDriver (virtual display) is not installed. idd_auto_install = false, not installing.");
                return;
            }
            "true" => {}
            _ => {
                if !crate::prompt::interactive() {
                    println!("[idd] IddSampleDriver is not installed and there is nobody to ask. Set idd_auto_install = true in config.cfg to install it automatically.");
                    return;
                }
                let body = format!(
                    "The virtual display driver IddSampleDriver is not installed.\nInstalling it will: download the driver package ({DEFAULT_URL}),\nadd its certificate to the Windows trusted root and trusted publisher stores (certutil, runs in the background) and install the driver."
                );
                let yes = crate::prompt::choose("Virtual display", &format!("{body}\n\nInstall it automatically now, and every time it is missing?"), &["Yes", "No"], 1) == 0;
                save_flag(if yes { "true" } else { "false" });
                if !yes {
                    println!("[idd] OK, idd_auto_install = false. Set it to true in config.cfg to change your mind.");
                    return;
                }
            }
        }
        loop {
            match install() {
                Ok(()) => {
                    println!("[idd] IddSampleDriver installed.");
                    super::set_present(true);
                    crate::status::plugin_ready(crate::status::Plugin::Idd, "Virtual display driver installed");
                    if let Ok(State::Present { code: 0, id }) = state() {
                        let _ = set_enabled(&id, false); // chỉ bật khi có thiết bị kết nối
                    }
                    return;
                }
                Err(e) => {
                    println!("ERR: An error occurred while installing IddSampleDriver");
                    println!("[idd] Details: {e}");
                    crate::status::plugin_error(crate::status::Plugin::Idd, format!("Install failed: {e}"));
                    if !crate::prompt::interactive() {
                        return;
                    }
                    if crate::prompt::choose("Virtual display", &format!("An error occurred while installing IddSampleDriver.\n\n{e}"), &["Retry", "Skip"], 0) == 0 {
                        continue;
                    }
                    // người dùng bỏ qua sau khi lỗi: chuyển cờ sang false để không hỏi lại mỗi lần chạy
                    save_flag("false");
                    crate::status::plugin_hide(crate::status::Plugin::Idd);
                    println!("[idd] Skipped. idd_auto_install is now false; set it back to true in config.cfg to try again.");
                    return;
                }
            }
        }
    }

    pub fn install_manual() {
        static RUNNING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if RUNNING.swap(true, std::sync::atomic::Ordering::SeqCst) {
            return;
        }
        let _ = std::thread::Builder::new().name("idd-install".into()).spawn(|| {
            if !crate::winapi::is_admin() {
                println!("[idd] Not running as Admin: cannot install the virtual display driver.");
                crate::status::plugin_error(crate::status::Plugin::Idd, "Install failed: run the app as Administrator");
            } else {
                match install() {
                    Ok(()) => {
                        println!("[idd] IddSampleDriver installed.");
                        super::set_present(true);
                        crate::status::plugin_ready(crate::status::Plugin::Idd, "Virtual display driver installed");
                        if let Ok(State::Present { code: 0, id }) = state() {
                            let _ = set_enabled(&id, false);
                        }
                    }
                    Err(e) => {
                        println!("[idd] Details: {e}");
                        crate::status::plugin_error(crate::status::Plugin::Idd, format!("Install failed: {e}"));
                    }
                }
            }
            RUNNING.store(false, std::sync::atomic::Ordering::SeqCst);
        });
    }

    pub fn startup() {
        if !crate::output::needs_virtual() {
            return; // output_idx = 0: chỉ màn hình chính
        }
        if !crate::winapi::is_admin() {
            println!("[idd] Not running as Admin: the virtual display cannot be managed (install/enable/disable).");
            return;
        }
        match state() {
            Ok(State::Missing) => handle_missing(),
            Ok(State::Present { code: 0, id }) => {
                println!("[idd] IddSampleDriver was already on -> turning it off until a device connects.");
                if let Err(e) = set_enabled(&id, false) {
                    println!("[idd] could not disable IddSampleDriver: {e}");
                }
            }
            Ok(_) => {}
            Err(e) => println!("[idd] cannot check IddSampleDriver: {e}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_state_lines() {
        assert_eq!(parse_state("junk\nSTATE missing\n"), Some(State::Missing));
        assert_eq!(
            parse_state("STATE 22 ROOT\\DISPLAY\\0001\r\n"),
            Some(State::Present { code: 22, id: r"ROOT\DISPLAY\0001".into() })
        );
        assert!(parse_state("STATE 0 ROOT\\DISPLAY\\0000").unwrap().running());
        assert!(!parse_state("STATE 28 X").unwrap().running());
        assert_eq!(parse_state("nothing here"), None);
        assert_eq!(parse_state("STATE abc X"), None);
    }

    #[test]
    fn hash_constant_is_sha256() {
        assert_eq!(DEFAULT_SHA256.len(), 64);
        assert!(DEFAULT_SHA256.chars().all(|c| c.is_ascii_hexdigit()));
    }
}
