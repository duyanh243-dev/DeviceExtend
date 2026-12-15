//! Phần thuần của giao diện (không phụ thuộc cửa sổ nên chạy test được trên mọi hệ điều hành):
//! dựng JSON gửi sang trang, kiểm tra giá trị cài đặt, tách lệnh từ trang.
use crate::status::{self, Phase};
use crate::logbuf;

// ---- JSON dựng tay (chỉ cần chuỗi, số, bool) ----------------------------------------------------------------------------
pub fn jstr(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            '\u{2028}' => o.push_str("\\u2028"),
            '\u{2029}' => o.push_str("\\u2029"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

fn plugin_json(p: &status::PluginState) -> String {
    let (phase, ready_ms) = match p.phase {
        Phase::Hidden => ("hidden", 0),
        Phase::Busy => ("busy", 0),
        Phase::Ready(t) => ("ready", t.elapsed().as_millis()),
        Phase::Error => ("error", 0),
    };
    format!(
        "{{\"id\":{},\"name\":{},\"phase\":\"{}\",\"text\":{},\"progress\":{:.3},\"speed\":{},\"ready_ms\":{}}}",
        jstr(p.plugin.id()),
        jstr(p.plugin.name()),
        phase,
        jstr(&p.text),
        p.progress.unwrap_or(-1.0),
        jstr(&p.speed),
        ready_ms
    )
}

/// Phần "status", "encoder" và "plugins" của một lần cập nhật định kỳ.
pub fn status_json(st: &status::Status, encoder: &str) -> String {
    let plugins: Vec<String> = st.plugins.iter().map(plugin_json).collect();
    format!(
        "\"status\":{{\"state\":{},\"device\":{},\"resolution\":{},\"uptime\":{}}},\"encoder\":{},\"plugins\":[{}]",
        jstr(st.state),
        jstr(st.device.as_deref().unwrap_or("")),
        jstr(&status::fmt_resolution(st.resolution)),
        jstr(&status::fmt_uptime(st.started.elapsed().as_secs())),
        jstr(encoder),
        plugins.join(",")
    )
}

pub fn logs_json(lines: &[logbuf::Line]) -> String {
    let items: Vec<String> = lines.iter().map(|l| format!("{{\"tag\":{},\"msg\":{}}}", jstr(&l.tag), jstr(&l.msg))).collect();
    format!("[{}]", items.join(","))
}

pub fn note_json(is_err: bool, text: &str, restart: bool) -> String {
    format!("\"note\":{{\"err\":{is_err},\"text\":{},\"restart\":{restart}}}", jstr(text))
}

// ---- Cài đặt: 7 khoá trong config.cfg -------------------------------------------------------------------------------------
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub encoder: String,
    pub output_idx: String,
    pub show_cursor: bool,
    pub idd_auto: String,
    pub idd_url: String,
    pub scale_threads: String,
    pub security: bool,
    pub pin: String,
    pub debug: bool,
    pub tray: bool,
    /// Đã cài IddSampleDriver (chưa biết = true để không khoá nhầm)
    pub idd_present: bool,
    /// Số luồng CPU của máy (để giao diện giới hạn lựa chọn Scale Threads)
    pub cpu_threads: usize,
    /// Đã có ffmpeg dùng được (nếu chưa: giao diện hiện thanh nhắc cài)
    pub ffmpeg_present: bool,
    pub ffmpeg_installed: bool,
    pub ffmpeg_banner_hide: bool,
}

impl Settings {
    pub fn load() -> Settings {
        let c = crate::config::get();
        Settings {
            encoder: c.str("h264_server", "encoder", "auto").to_lowercase(),
            output_idx: c.str("monitor_server", "output_idx", "auto"),
            show_cursor: c.boolean("monitor_server", "show_cursor", true),
            idd_auto: match c.str("virtual_display", "idd_auto_install", "ask").to_lowercase().as_str() {
                "true" | "yes" | "1" | "on" => "true".into(),
                "false" | "no" | "0" | "off" => "false".into(),
                _ => "ask".into(),
            },
            idd_url: c.str("virtual_display", "idd_url", ""),
            scale_threads: c.num("rust", "scale_threads", 0usize).to_string(),
            security: c.boolean("security", "enabled", true),
            pin: c.str("security", "pin", "").trim().to_string(),
            debug: c.boolean("python", "debug", false),
            tray: c.boolean("gui", "keep_in_tray", true),
            idd_present: crate::idd::present().unwrap_or(true),
            cpu_threads: std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1),
            ffmpeg_present: crate::h264_server::ffmpeg_expected(),
            ffmpeg_installed: crate::h264_server::ffmpeg_present(),
            ffmpeg_banner_hide: crate::config::get().boolean("gui", "ffmpeg_banner_hide", false),
        }
    }

    pub fn json(&self) -> String {
        format!(
            "{{\"encoder\":{},\"output_idx\":{},\"show_cursor\":{},\"idd_auto\":{},\"idd_url\":{},\"scale_threads\":{},\"security\":{},\"pin\":{},\"debug\":{},\"tray\":{},\"idd_present\":{},\"cpu_threads\":{},\"ffmpeg_present\":{},\"ffmpeg_installed\":{},\"ffmpeg_banner_hide\":{}}}",
            jstr(&self.encoder),
            jstr(&self.output_idx),
            self.show_cursor,
            jstr(&self.idd_auto),
            jstr(&self.idd_url),
            jstr(&self.scale_threads),
            self.security,
            jstr(&self.pin),
            self.debug,
            self.tray,
            self.idd_present,
            self.cpu_threads,
            self.ffmpeg_present,
            self.ffmpeg_installed,
            self.ffmpeg_banner_hide
        )
    }

    pub fn store(&mut self, section: &str, key: &str, v: &str) {
        match (section, key) {
            ("h264_server", "encoder") => self.encoder = v.into(),
            ("monitor_server", "output_idx") => self.output_idx = v.into(),
            ("monitor_server", "show_cursor") => self.show_cursor = v == "true",
            ("virtual_display", "idd_auto_install") => self.idd_auto = v.into(),
            ("virtual_display", "idd_url") => self.idd_url = v.into(),
            ("rust", "scale_threads") => self.scale_threads = v.into(),
            ("security", "enabled") => self.security = v == "true",
            ("security", "pin") => self.pin = v.into(),
            ("python", "debug") => self.debug = v == "true",
            ("gui", "keep_in_tray") => self.tray = v == "true",
            _ => {}
        }
    }
}

/// `auto` hoặc số nguyên không âm
pub fn valid_output_idx(s: &str) -> Option<String> {
    let t = s.trim().to_lowercase();
    if t == "auto" || t.parse::<usize>().is_ok() {
        Some(t)
    } else {
        None
    }
}

pub fn valid_url(s: &str) -> Option<String> {
    let t = s.trim();
    if t.is_empty() || t.starts_with("http://") || t.starts_with("https://") {
        Some(t.to_string())
    } else {
        None
    }
}

/// Kiểm tra và chuẩn hoá giá trị một khoá cài đặt. Err = thông báo lỗi cho người dùng.
pub fn normalize(section: &str, key: &str, value: &str) -> Result<String, String> {
    let v = value.trim();
    let one_of = |set: &[&str], what: &str| {
        let l = v.to_lowercase();
        if set.contains(&l.as_str()) {
            Ok(l)
        } else {
            Err(format!("Invalid value for {what}."))
        }
    };
    match (section, key) {
        ("h264_server", "encoder") => one_of(&["auto", "nvenc", "x264"], "H.264 Encoder"),
        ("monitor_server", "output_idx") => valid_output_idx(v).ok_or_else(|| "Monitor Output Index must be auto, 0, 1, 2, ...".to_string()),
        ("monitor_server", "show_cursor") => one_of(&["true", "false"], "Show Cursor"),
        ("virtual_display", "idd_auto_install") => one_of(&["ask", "true", "false"], "Virtual Display Auto-Install"),
        ("virtual_display", "idd_url") => valid_url(v).ok_or_else(|| "Driver URL must start with http:// or https://".to_string()),
        ("rust", "scale_threads") => v.parse::<usize>().map(|n| n.to_string()).map_err(|_| "Scale Threads must be a whole number (0 = auto).".to_string()),
        ("security", "enabled") => one_of(&["true", "false"], "Connection Security"),
        ("security", "pin") => {
            if crate::security::valid_pin(v) {
                Ok(v.to_string())
            } else {
                Err("PIN must be empty (no PIN) or 4 to 8 digits.".to_string())
            }
        }
        ("python", "debug") => one_of(&["true", "false"], "Debug Mode"),
        ("gui", "keep_in_tray") => one_of(&["true", "false"], "Continue running in the system tray"),
        _ => Err("Unknown setting.".to_string()),
    }
}

/// JSON danh sách thiết bị gửi cho trang: [{"id":..,"name":..,"allowed":true|false}]
pub fn devices_json(list: &[crate::security::Device]) -> String {
    let items: Vec<String> = list.iter().map(|d| format!("{{\"id\":{},\"name\":{},\"allowed\":{}}}", jstr(&d.id), jstr(&d.name), d.allowed)).collect();
    format!("[{}]", items.join(","))
}

/// JSON thiết bị đang kết nối; giá trị không có là null (trang hiện "n/a").
pub fn clients_json(list: &[crate::clients::ClientInfo]) -> String {
    let opt = |v: Option<String>| v.unwrap_or_else(|| "null".to_string());
    let items: Vec<String> = list
        .iter()
        .map(|c| {
            format!(
                "{{\"key\":{},\"id\":{},\"name\":{},\"display\":{},\"battery\":{},\"charging\":{}}}",
                c.key,
                opt(c.id.as_deref().map(jstr)),
                opt(c.name.as_deref().map(jstr)),
                opt(c.display.map(|v| v.to_string())),
                opt(c.battery.map(|v| v.to_string())),
                opt(c.charging.map(|v| v.to_string())),
            )
        })
        .collect();
    format!("[{}]", items.join(","))
}

/// Tách một lệnh từ trang: "set\tsection\tkey\tvalue" -> ["set","section","key","value"] (giá trị có thể rỗng)
pub fn split_ipc(msg: &str) -> Vec<&str> {
    let mut it = msg.splitn(2, '\t');
    let cmd = it.next().unwrap_or("");
    let rest = it.next().unwrap_or("");
    let mut out = vec![cmd];
    match cmd {
        "set" => out.extend(rest.splitn(3, '\t')),
        "device" => out.extend(rest.splitn(2, '\t')),
        "" => {}
        _ if rest.is_empty() => {}
        _ => out.push(rest),
    }
    out
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::status::Plugin;

    #[test]
    fn json_strings() {
        assert_eq!(jstr("a\"b\\c\nd"), "\"a\\\"b\\\\c\\nd\"");
        assert_eq!(jstr("tab\there"), "\"tab\\there\"");
        assert_eq!(jstr("\u{1}"), "\"\\u0001\"");
        assert_eq!(jstr("CẢNH BÁO"), "\"CẢNH BÁO\"");
    }

    #[test]
    fn validates_settings() {
        assert_eq!(normalize("h264_server", "encoder", " NVENC "), Ok("nvenc".into()));
        assert!(normalize("h264_server", "encoder", "gpu").is_err());
        assert_eq!(normalize("monitor_server", "output_idx", " AUTO "), Ok("auto".into()));
        assert_eq!(normalize("monitor_server", "output_idx", "2"), Ok("2".into()));
        assert!(normalize("monitor_server", "output_idx", "x").is_err());
        assert!(normalize("monitor_server", "output_idx", "-1").is_err());
        assert_eq!(normalize("virtual_display", "idd_auto_install", "false"), Ok("false".into()));
        assert!(normalize("virtual_display", "idd_auto_install", "on").is_err());
        assert_eq!(normalize("virtual_display", "idd_url", ""), Ok(String::new()));
        assert!(normalize("virtual_display", "idd_url", "ftp://x").is_err());
        assert_eq!(normalize("rust", "scale_threads", " 4 "), Ok("4".into()));
        assert!(normalize("rust", "scale_threads", "a").is_err());
        assert_eq!(normalize("gui", "keep_in_tray", " FALSE "), Ok("false".into()));
        assert!(normalize("gui", "keep_in_tray", "x").is_err());
        assert_eq!(normalize("security", "pin", "1234"), Ok("1234".into()));
        assert_eq!(normalize("security", "pin", ""), Ok(String::new()));
        assert!(normalize("security", "pin", "12").is_err());
        assert!(normalize("security", "pin", "abcd").is_err());
        assert_eq!(normalize("security", "enabled", "FALSE"), Ok("false".into()));
        assert!(normalize("main", "auto_elevate", "true").is_err()); // ngoài danh sách 7 khoá
    }

    #[test]
    fn note_has_restart_flag() {
        assert_eq!(note_json(false, "Saved", true), "\"note\":{\"err\":false,\"text\":\"Saved\",\"restart\":true}");
        assert!(note_json(true, "x", false).contains("\"restart\":false"));
    }

    #[test]
    fn splits_ipc_messages() {
        assert_eq!(split_ipc("ready"), vec!["ready"]);
        assert_eq!(split_ipc("set\trust\tscale_threads\t4"), vec!["set", "rust", "scale_threads", "4"]);
        assert_eq!(split_ipc("set\tvirtual_display\tidd_url\t"), vec!["set", "virtual_display", "idd_url", ""]);
        assert_eq!(split_ipc("open\thttps://a/b"), vec!["open", "https://a/b"]);
        assert_eq!(split_ipc("clear"), vec!["clear"]);
    }

    #[test]
    fn status_json_shape() {
        status::plugin_hide(Plugin::Ffmpeg);
        status::plugin_busy(Plugin::Idd, "Downloading \"x\"", None, "—");
        let j = status_json(&status::snapshot(), "libx264");
        assert!(j.contains("\"state\":"));
        assert!(j.contains("\"encoder\":\"libx264\""));
        assert!(j.contains("\"phase\":\"hidden\""));
        assert!(j.contains("\"phase\":\"busy\""));
        assert!(j.contains("\"progress\":-1.000"));
        assert!(j.contains("Downloading \\\"x\\\""));
        status::plugin_hide(Plugin::Idd);
    }

    #[test]
    fn devices_and_ipc() {
        let v = vec![
            crate::security::Device { id: "a-1".into(), name: "Pixel \"7\"".into(), allowed: true },
            crate::security::Device { id: "b-2".into(), name: "Tab".into(), allowed: false },
        ];
        assert_eq!(devices_json(&v), "[{\"id\":\"a-1\",\"name\":\"Pixel \\\"7\\\"\",\"allowed\":true},{\"id\":\"b-2\",\"name\":\"Tab\",\"allowed\":false}]");
        assert_eq!(devices_json(&[]), "[]");
        assert_eq!(split_ipc("device\tabc\tremove"), vec!["device", "abc", "remove"]);
        assert_eq!(split_ipc("devices"), vec!["devices"]);
        let c = crate::clients::ClientInfo { key: 7, id: None, name: Some("P\"x".into()), ip: "1.2.3.4".into(), display: Some(1), battery: None, charging: Some(true) };
        assert_eq!(clients_json(&[c]), "[{\"key\":7,\"id\":null,\"name\":\"P\\\"x\",\"display\":1,\"battery\":null,\"charging\":true}]");
        assert_eq!(clients_json(&[]), "[]");
    }
}
