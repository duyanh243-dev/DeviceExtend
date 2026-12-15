//! Tải một trang văn bản nhỏ qua mạng (không kéo thêm thư viện HTTP): curl, đường lui PowerShell trên Windows.
use std::process::{Command, Stdio};

pub fn get_text(url: &str) -> Result<String, String> {
    let mut cmd = Command::new("curl");
    cmd.args(["-fsSL", "--max-time", "20", url]).stdin(Stdio::null());
    crate::h264_server::hide_window(&mut cmd);
    let curl_err = match cmd.output() {
        Ok(o) if o.status.success() => return decode(o.stdout),
        Ok(o) => format!("curl: {} {}", o.status, String::from_utf8_lossy(&o.stderr).trim()),
        Err(e) => format!("curl: {e}"),
    };
    if cfg!(windows) {
        let script = format!(
            "$ProgressPreference='SilentlyContinue'; [Net.ServicePointManager]::SecurityProtocol=[Net.SecurityProtocolType]::Tls12; \
             [Console]::OutputEncoding=[Text.Encoding]::UTF8; (Invoke-WebRequest -UseBasicParsing -TimeoutSec 20 -Uri '{}').Content",
            url.replace('\'', "''")
        );
        let mut ps = Command::new("powershell");
        ps.args(["-NoProfile", "-NonInteractive", "-Command", &script]).stdin(Stdio::null());
        crate::h264_server::hide_window(&mut ps);
        return match ps.output() {
            Ok(o) if o.status.success() => decode(o.stdout),
            Ok(o) => Err(format!("{curl_err}; PowerShell: {}", String::from_utf8_lossy(&o.stderr).trim().chars().take(200).collect::<String>())),
            Err(e) => Err(format!("{curl_err}; PowerShell: {e}")),
        };
    }
    Err(curl_err)
}

fn decode(bytes: Vec<u8>) -> Result<String, String> {
    let t = String::from_utf8_lossy(&bytes).trim_start_matches('\u{feff}').to_string();
    if t.trim().is_empty() {
        Err("empty response".into())
    } else {
        Ok(t)
    }
}
