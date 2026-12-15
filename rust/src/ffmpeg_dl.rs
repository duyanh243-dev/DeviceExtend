//! Tự tải ffmpeg 5.1 (ffbinaries-prebuilt, bản v5.1) vào `tools/` cạnh file chạy khi chưa có.
//! Windows dùng PowerShell có sẵn; Linux dùng curl hoặc wget, rồi unzip hoặc python3 hoặc bsdtar.
//! Không thêm thư viện nào vào Cargo nên không ảnh hưởng việc build.
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub const BASE_URL: &str = "https://github.com/ffbinaries/ffbinaries-prebuilt/releases/download/v5.1/";

/// Tên hậu tố file zip trong release v5.1 theo hệ điều hành/kiến trúc. Release này không có macOS, win-32 hay linux-arm 32 bit.
pub fn asset_tag(os: &str, arch: &str) -> Option<&'static str> {
    match (os, arch) {
        ("windows", "x86_64") => Some("win-64"),
        ("linux", "x86_64") => Some("linux-64"),
        ("linux", "x86") => Some("linux-32"),
        ("linux", "aarch64") => Some("linux-arm-64"),
        _ => None,
    }
}

pub fn bin_name() -> &'static str {
    if cfg!(windows) {
        "ffmpeg.exe"
    } else {
        "ffmpeg"
    }
}

pub fn default_url() -> Option<String> {
    asset_tag(std::env::consts::OS, std::env::consts::ARCH).map(|t| format!("{BASE_URL}ffmpeg-5.1-{t}.zip"))
}

fn run(cmd: &mut Command) -> Result<(), String> {
    crate::h264_server::hide_window(cmd);
    let out = cmd.stdin(Stdio::null()).output().map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(())
    } else {
        let err = String::from_utf8_lossy(&out.stderr);
        let err = err.trim();
        Err(if err.is_empty() { format!("exit {}", out.status) } else { err.chars().take(400).collect() })
    }
}

fn which(name: &str) -> bool {
    Command::new(name).arg("--version").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok()
}

// ---- thanh tiến độ (luôn in, không phụ thuộc chế độ debug) ----------------------------------------------
fn mb(n: f64) -> String {
    format!("{:.1}", n / 1_048_576.0)
}

/// Dòng tiến độ, ví dụ `[h264] Downloading ffmpeg [#####---] 41%  12.0/29.0 MB  2.4 MB/s`. `total <= 0` = chưa biết tổng.
pub fn render_bar(label: &str, got: u64, total: i64, elapsed: f64) -> String {
    const W: usize = 24;
    let speed = if elapsed > 0.0 { got as f64 / elapsed } else { 0.0 };
    if total > 0 {
        let frac = (got as f64 / total as f64).min(1.0);
        let filled = (frac * W as f64) as usize;
        format!(
            "[h264] {label} [{}{}] {:>3}%  {}/{} MB  {} MB/s",
            "#".repeat(filled),
            "-".repeat(W - filled),
            (frac * 100.0) as u32,
            mb(got as f64),
            mb(total as f64),
            mb(speed)
        )
    } else {
        format!("[h264] {label} {} MB  {} MB/s", mb(got as f64), mb(speed))
    }
}

struct Bar {
    label: &'static str,
    tty: bool,
    t0: Instant,
    last_draw: Instant,
    last_step: i64,
    width: usize,
}

impl Bar {
    fn new(label: &'static str) -> Bar {
        use std::io::IsTerminal;
        Bar { label, tty: std::io::stdout().is_terminal(), t0: Instant::now(), last_draw: Instant::now(), last_step: -1, width: 0 }
    }
    fn update(&mut self, got: u64, total: i64, force: bool) {
        use std::io::Write;
        let line = render_bar(self.label, got, total, self.t0.elapsed().as_secs_f64());
        {
            let secs = self.t0.elapsed().as_secs_f64();
            let frac = if total > 0 { Some((got as f64 / total as f64).min(1.0) as f32) } else { None };
            let speed = if secs > 0.0 { crate::status::fmt_speed(got as f64 / secs) } else { "—".into() };
            crate::status::plugin_busy(crate::status::Plugin::Ffmpeg, format!("{}  {}/{} MB", self.label.trim(), mb(got as f64), if total > 0 { mb(total as f64) } else { "?".into() }), frac, speed);
        }
        if self.tty {
            if !force && self.last_draw.elapsed() < Duration::from_millis(100) {
                return;
            }
            self.last_draw = Instant::now();
            self.width = self.width.max(line.len());
            print!("\r{:<w$}", line, w = self.width);
            let _ = std::io::stdout().flush();
        } else {
            let step = if total > 0 { (got as i64 * 10) / total } else { (self.t0.elapsed().as_secs() / 5) as i64 };
            if force || step != self.last_step {
                self.last_step = step;
                println!("{line}");
            }
        }
    }
    fn finish(&mut self, got: u64, total: i64) {
        self.update(got, total, true);
        if self.tty {
            println!();
        }
    }
}

// ---- Windows: PowerShell tự tải + giải nén và báo tiến độ qua stdout ------------------------------------
/// Mã hóa base64 (dùng cho -EncodedCommand của PowerShell, tránh mọi rắc rối về dấu nháy/xuống dòng).
pub(crate) fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if c.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if c.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    out
}

pub(crate) fn ps_quote(p: &str) -> String {
    format!("'{}'", p.replace('\'', "''"))
}

/// Dòng stdout của script: `D got total` (tải), `X got total` (giải nén), `E thông báo lỗi`.
const PS_SCRIPT: &str = r#"
$ErrorActionPreference = 'Stop'
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
function P($tag, $got, $total) { [Console]::Out.WriteLine($tag + ' ' + $got + ' ' + $total); [Console]::Out.Flush() }
try {
  $req = [Net.HttpWebRequest]::Create(@URL@)
  $req.UserAgent = 'DevicesExtend'; $req.Timeout = 60000; $req.ReadWriteTimeout = 60000
  $resp = $req.GetResponse(); $total = $resp.ContentLength
  $in = $resp.GetResponseStream(); $out = [IO.File]::Create(@ZIP@)
  $buf = New-Object byte[] 262144; [long]$got = 0; $sw = [Diagnostics.Stopwatch]::StartNew()
  P 'D' 0 $total
  while (($n = $in.Read($buf, 0, $buf.Length)) -gt 0) {
    $out.Write($buf, 0, $n); $got += $n
    if ($sw.ElapsedMilliseconds -ge 150) { P 'D' $got $total; $sw.Restart() }
  }
  $out.Close(); $in.Close(); $resp.Close(); P 'D' $got $total
  Add-Type -AssemblyName System.IO.Compression.FileSystem
  $z = [IO.Compression.ZipFile]::OpenRead(@ZIP@)
  $e = $z.Entries | Where-Object { $_.Name -eq 'ffmpeg.exe' } | Select-Object -First 1
  if (-not $e) { throw 'the zip did not contain ffmpeg.exe' }
  $src = $e.Open(); $dst = [IO.File]::Create((Join-Path @DIR@ 'ffmpeg.exe')); $tot = $e.Length; [long]$c = 0
  P 'X' 0 $tot; $sw.Restart()
  while (($n = $src.Read($buf, 0, $buf.Length)) -gt 0) {
    $dst.Write($buf, 0, $n); $c += $n
    if ($sw.ElapsedMilliseconds -ge 150) { P 'X' $c $tot; $sw.Restart() }
  }
  $dst.Close(); $src.Close(); $z.Dispose(); P 'X' $c $tot
} catch { [Console]::Out.WriteLine('E ' + $_.Exception.Message); exit 1 }
"#;

fn download_windows(url: &str, zip: &str, dir: &str) -> Result<(), String> {
    use std::io::{BufRead, BufReader};
    let script = PS_SCRIPT.replace("@URL@", &ps_quote(url)).replace("@ZIP@", &ps_quote(zip)).replace("@DIR@", &ps_quote(dir));
    let utf16: Vec<u8> = script.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
    let mut cmd = Command::new("powershell");
    cmd.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-EncodedCommand", &base64(&utf16)]);
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    crate::h264_server::hide_window(&mut cmd);
    println!("[h264] Connecting to github.com ...");
    let mut child = cmd.spawn().map_err(|e| format!("cannot start PowerShell: {e}"))?;
    let mut bars: [Option<(Bar, u64, i64)>; 2] = [None, None];
    let mut error = String::new();
    if let Some(out) = child.stdout.take() {
        for line in BufReader::new(out).lines().map_while(Result::ok) {
            let mut it = line.splitn(3, ' ');
            let (tag, a, b) = (it.next().unwrap_or(""), it.next().unwrap_or(""), it.next().unwrap_or(""));
            if tag == "E" {
                error = line[2.min(line.len())..].to_string();
                continue;
            }
            let (idx, label) = match tag {
                "D" => (0, "Downloading ffmpeg"),
                "X" => (1, "Extracting ffmpeg  "),
                _ => continue,
            };
            let (got, total) = (a.parse::<u64>().unwrap_or(0), b.trim().parse::<i64>().unwrap_or(0));
            let slot = bars[idx].get_or_insert_with(|| (Bar::new(label), 0, 0));
            slot.1 = got;
            slot.2 = total;
            slot.0.update(got, total, got == 0);
        }
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    for slot in bars.iter_mut().flatten() {
        let total = if slot.2 > 0 { slot.2 } else { slot.1 as i64 };
        if status.success() {
            slot.0.finish(slot.1, total);
        } else if slot.0.tty {
            println!();
        }
    }
    if status.success() {
        Ok(())
    } else if error.is_empty() {
        Err(format!("PowerShell exit {status}"))
    } else {
        Err(error)
    }
}

fn download_windows_simple(url: &str, zip: &str, dir: &str) -> Result<(), String> {
    let script = format!(
        "$ErrorActionPreference='Stop'; $ProgressPreference='SilentlyContinue'; \
         [Net.ServicePointManager]::SecurityProtocol=[Net.SecurityProtocolType]::Tls12; \
         Invoke-WebRequest -UseBasicParsing -Uri {} -OutFile {}; \
         Expand-Archive -LiteralPath {} -DestinationPath {} -Force",
        ps_quote(url),
        ps_quote(zip),
        ps_quote(zip),
        ps_quote(dir)
    );
    let utf16: Vec<u8> = script.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
    run(Command::new("powershell").args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-EncodedCommand", &base64(&utf16)]))
}

/// Tải zip về (giữ lại) và giải nén vào `tools_dir` (= data/cache/download); trả về đường dẫn file ffmpeg.
pub fn download(url: &str, tools_dir: &Path) -> Result<PathBuf, String> {
    std::fs::create_dir_all(tools_dir).map_err(|e| format!("cannot create {}: {e}", tools_dir.display()))?;
    let zip = tools_dir.join("ffmpeg-download.zip");
    let (zip_s, dir_s) = (zip.to_string_lossy().to_string(), tools_dir.to_string_lossy().to_string());
    let result = if cfg!(windows) {
        download_windows(url, &zip_s, &dir_s).or_else(|e| {
            // đường lui: cách đơn giản, không có thanh tiến độ
            println!("[h264] Download with progress failed ({e}). Retrying the simple way (no progress bar, please wait) ...");
            download_windows_simple(url, &zip_s, &dir_s)
        })
    } else {
        fetch_and_unzip_unix(url, &zip_s, &dir_s)
    };
    if result.is_err() {
        let _ = std::fs::remove_file(&zip); // tải dở / hỏng thì bỏ; tải xong thì GIỮ lại trong data/cache/download
    }
    result?;
    let bin = tools_dir.join(bin_name());
    if !bin.is_file() {
        return Err(format!("the zip did not contain {}", bin_name()));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755));
    }
    Ok(bin)
}

/// Linux: curl/wget tự vẽ thanh tiến độ của chúng (stderr nối thẳng ra console); giải nén thì báo một dòng.
fn fetch_and_unzip_unix(url: &str, zip: &str, dir: &str) -> Result<(), String> {
    println!("[h264] Connecting to github.com ... (progress bar below)");
    let status = if which("curl") {
        Command::new("curl").args(["-fL", "--retry", "2", "--progress-bar", "-o", zip, url]).stdin(Stdio::null()).status()
    } else if which("wget") {
        Command::new("wget").args(["-q", "--show-progress", "-O", zip, url]).stdin(Stdio::null()).status()
    } else {
        return Err("neither curl nor wget is installed (sudo apt install curl)".into());
    };
    match status {
        Ok(s) if s.success() => {}
        Ok(s) => return Err(format!("download failed ({s})")),
        Err(e) => return Err(e.to_string()),
    }
    println!("[h264] Download finished. Extracting ffmpeg ... (about a few seconds)");
    if which("unzip") {
        run(Command::new("unzip").args(["-oq", zip, "-d", dir]))
    } else if which("python3") {
        run(Command::new("python3").args(["-c", "import sys,zipfile; zipfile.ZipFile(sys.argv[1]).extractall(sys.argv[2])", zip, dir]))
    } else if which("bsdtar") {
        run(Command::new("bsdtar").args(["-xf", zip, "-C", dir]))
    } else {
        Err("no unzip tool found (sudo apt install unzip)".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asset_names() {
        assert_eq!(asset_tag("windows", "x86_64"), Some("win-64"));
        assert_eq!(asset_tag("linux", "x86_64"), Some("linux-64"));
        assert_eq!(asset_tag("linux", "aarch64"), Some("linux-arm-64"));
        assert_eq!(asset_tag("macos", "aarch64"), None);
        assert_eq!(asset_tag("windows", "x86"), None);
    }

    #[test]
    fn quoting() {
        assert_eq!(ps_quote(r"C:\a'b"), r"'C:\a''b'");
    }

    #[test]
    fn base64_known_values() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
        // "Write-Host 1" ở dạng UTF-16LE, như PowerShell -EncodedCommand mong đợi
        let u: Vec<u8> = "Write-Host 1".encode_utf16().flat_map(|c| c.to_le_bytes()).collect();
        assert_eq!(base64(&u), "VwByAGkAdABlAC0ASABvAHMAdAAgADEA");
    }

    #[test]
    fn bar_text() {
        let l = render_bar("Downloading ffmpeg", 12 * 1_048_576, 24 * 1_048_576, 6.0);
        assert!(l.contains(" 50%") && l.contains("12.0/24.0 MB") && l.contains("2.0 MB/s"), "{l}");
        assert_eq!(l.matches('#').count(), 12);
        let l = render_bar("x", 3 * 1_048_576, -1, 1.0);
        assert!(!l.contains('%') && l.contains("3.0 MB"), "{l}");
        assert!(render_bar("x", 5, 5, 0.0).contains("100%"));
    }

    #[test]
    fn ps_script_has_all_placeholders() {
        for p in ["@URL@", "@ZIP@", "@DIR@"] {
            assert!(PS_SCRIPT.contains(p));
        }
    }

    /// Cần mạng: `cargo test -- --ignored`
    #[test]
    #[ignore]
    fn real_download() {
        let dir = std::env::temp_dir().join("devicesextend-dl-test");
        let _ = std::fs::remove_dir_all(&dir);
        let bin = download(&default_url().unwrap(), &dir.join("tools")).unwrap();
        let out = Command::new(&bin).arg("-version").output().unwrap();
        assert!(String::from_utf8_lossy(&out.stdout).contains("ffmpeg version 5.1"));
    }
}
