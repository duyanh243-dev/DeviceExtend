//! Đọc config.cfg (INI). Tương ứng configparser trong tools/setup.py, nhưng đọc cho mọi mục.
use std::collections::HashMap;
use std::path::PathBuf;
use std::str::FromStr;
use std::sync::OnceLock;

#[derive(Default)]
pub struct Config {
    map: HashMap<String, HashMap<String, String>>,
    pub path: Option<PathBuf>,
}

fn strip_inline_comment(v: &str) -> &str {
    for (i, _) in v.char_indices() {
        if i > 0 {
            let b = v.as_bytes();
            if (b[i] == b'#' || b[i] == b';') && b[i - 1].is_ascii_whitespace() {
                return v[..i].trim_end();
            }
        }
    }
    v
}

impl Config {
    pub fn parse(text: &str) -> Config {
        let mut cfg = Config::default();
        let mut section = String::new();
        for raw in text.lines() {
            let line = raw.trim_start_matches('\u{feff}').trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
                continue;
            }
            if line.starts_with('[') && line.ends_with(']') {
                section = line[1..line.len() - 1].trim().to_lowercase();
                cfg.map.entry(section.clone()).or_default();
                continue;
            }
            let pos = match (line.find('='), line.find(':')) {
                (Some(a), Some(b)) => a.min(b),
                (Some(a), None) => a,
                (None, Some(b)) => b,
                (None, None) => continue,
            };
            let key = line[..pos].trim().to_lowercase();
            let val = strip_inline_comment(line[pos + 1..].trim()).to_string();
            cfg.map.entry(section.clone()).or_default().insert(key, val);
        }
        cfg
    }

    pub fn raw(&self, section: &str, key: &str) -> Option<&str> {
        self.map.get(section)?.get(key).map(|s| s.as_str())
    }

    pub fn str(&self, section: &str, key: &str, def: &str) -> String {
        self.raw(section, key).unwrap_or(def).to_string()
    }

    /// Trả về None nếu khóa không có hoặc để trống.
    pub fn opt_str(&self, section: &str, key: &str) -> Option<String> {
        self.raw(section, key).filter(|v| !v.is_empty()).map(|v| v.to_string())
    }

    pub fn num<T: FromStr>(&self, section: &str, key: &str, def: T) -> T {
        match self.raw(section, key).and_then(|v| v.parse::<T>().ok()) {
            Some(v) => v,
            None => def,
        }
    }

    pub fn boolean(&self, section: &str, key: &str, def: bool) -> bool {
        match self.raw(section, key).map(|v| v.to_lowercase()) {
            Some(v) if matches!(v.as_str(), "true" | "yes" | "1" | "on") => true,
            Some(v) if matches!(v.as_str(), "false" | "no" | "0" | "off") => false,
            _ => def,
        }
    }

    /// "left,top,right,bottom" -> Some; để trống hoặc sai định dạng -> None
    pub fn rect(&self, section: &str, key: &str) -> Option<(i32, i32, i32, i32)> {
        let v = self.raw(section, key)?;
        let p: Vec<i32> = v.split(',').filter_map(|s| s.trim().parse().ok()).collect();
        if p.len() == 4 {
            Some((p[0], p[1], p[2], p[3]))
        } else {
            None
        }
    }
}

/// Chỉ đọc `data/config.cfg` cạnh file chạy (hoặc file chỉ định bằng DEVICESEXTEND_CONFIG).
/// Cố ý không lên thư mục cha / thư mục hiện tại để khỏi đọc nhầm cấu hình của chương trình khác.
pub fn expected_path() -> Option<PathBuf> {
    crate::paths::prepare();
    crate::paths::config_path()
}

fn find_config() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("DEVICESEXTEND_CONFIG") {
        let p = PathBuf::from(p);
        if p.is_file() {
            return Some(p);
        }
    }
    expected_path().filter(|p| p.is_file())
}

// Con trỏ tới Config đã rò rỉ (leak) có chủ ý: `get()` trả `&'static`; `reload()` thay bản mới (bản cũ vẫn sống nên tham chiếu cũ không treo).
static CONFIG: std::sync::atomic::AtomicPtr<Config> = std::sync::atomic::AtomicPtr::new(std::ptr::null_mut());

/// Đổi (hoặc thêm) một khóa trong văn bản INI. Chỉ sửa đúng 1 dòng, giữ nguyên mọi chú thích.
pub fn set_in_text(text: &str, section: &str, key: &str, value: &str) -> String {
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let head = format!("[{}]", section.to_lowercase());
    let start = lines.iter().position(|l| l.trim().to_lowercase() == head);
    let new_line = format!("{key} = {value}");
    match start {
        None => {
            if lines.last().map(|l| !l.trim().is_empty()).unwrap_or(false) {
                lines.push(String::new());
            }
            lines.push(format!("[{section}]"));
            lines.push(new_line);
        }
        Some(st) => {
            let end = (st + 1..lines.len()).find(|&i| lines[i].trim_start().starts_with('[')).unwrap_or(lines.len());
            let key_lc = key.to_lowercase();
            let found = (st + 1..end).find(|&i| {
                let t = lines[i].trim_start().to_lowercase();
                t.starts_with(&key_lc) && t[key_lc.len()..].trim_start().starts_with(['=', ':'])
            });
            match found {
                Some(i) => lines[i] = new_line,
                None => {
                    let last = (st + 1..end)
                        .rev()
                        .find(|&i| {
                            let t = lines[i].trim();
                            !t.is_empty() && !t.starts_with('#') && !t.starts_with(';')
                        })
                        .unwrap_or(st);
                    lines.insert(last + 1, new_line);
                }
            }
        }
    }
    let mut out = lines.join(eol);
    out.push_str(eol);
    out
}

/// Ghi một khóa vào file config.cfg đang dùng (nếu có file). Giữ nguyên chú thích.
pub fn set_value(section: &str, key: &str, value: &str) -> std::io::Result<()> {
    let path = get().path.clone().or_else(expected_path).ok_or_else(|| std::io::Error::other("no config path"))?;
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    std::fs::write(&path, set_in_text(&text, section, key, value))
}

/// Bản mẫu nhúng sẵn lúc build (cùng file `config.cfg` ở gốc repo), dùng để tự tạo file khi chưa có.
pub const DEFAULT_CONFIG: &str = include_str!("../../config.cfg");

pub fn get() -> &'static Config {
    use std::sync::atomic::Ordering;
    let p = CONFIG.load(Ordering::Acquire);
    if !p.is_null() {
        return unsafe { &*p };
    }
    let fresh = Box::into_raw(Box::new(load()));
    match CONFIG.compare_exchange(std::ptr::null_mut(), fresh, Ordering::AcqRel, Ordering::Acquire) {
        Ok(_) => unsafe { &*fresh },
        Err(existing) => {
            drop(unsafe { Box::from_raw(fresh) });
            unsafe { &*existing }
        }
    }
}

/// Đọc lại file (sau khi bước thiết lập ghi khoá mới). Các giá trị module đã tự nhớ từ trước thì không đổi.
pub fn reload() {
    CONFIG.store(Box::into_raw(Box::new(load())), std::sync::atomic::Ordering::Release);
}

fn load() -> Config {
    {
        let mut path = find_config();
        if path.is_none() && std::env::var_os("DEVICESEXTEND_CONFIG").is_none() {
            // chưa có config.cfg cạnh file chạy -> tạo từ bản mẫu để người dùng có file mà sửa
            if let Some(p) = expected_path() {
                match std::fs::write(&p, DEFAULT_CONFIG) {
                    Ok(()) => {
                        println!("[config] config.cfg not found, created a default one: {}", p.display());
                        path = Some(p);
                    }
                    Err(e) => println!("[config] cannot create {}: {e}", p.display()),
                }
            }
        }
        let mut cfg = match &path {
            Some(p) => match std::fs::read_to_string(p) {
                Ok(t) => Config::parse(&t),
                Err(e) => {
                    println!("[config] cannot read {}: {e}, using defaults", p.display());
                    Config::default()
                }
            },
            None => {
                println!("[config] config.cfg not found, using defaults");
                Config::default()
            }
        };
        cfg.path = path;
        cfg
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_in_text_keeps_comments() {
        let t = "# top\n[a]\n# c1\nx = 1\n\n[b]\nidd = ask   # note\ny = 2\n";
        let r = set_in_text(t, "b", "idd", "false");
        assert_eq!(r, "# top\n[a]\n# c1\nx = 1\n\n[b]\nidd = false\ny = 2\n");
        let r = set_in_text(t, "a", "z", "9"); // khóa mới đặt sau dòng cuối của mục, trước dòng trống
        assert_eq!(r, "# top\n[a]\n# c1\nx = 1\nz = 9\n\n[b]\nidd = ask   # note\ny = 2\n");
        let r = set_in_text(t, "new", "k", "v");
        assert!(r.ends_with("y = 2\n\n[new]\nk = v\n"));
        assert_eq!(set_in_text("[a]\r\nx=1\r\n", "a", "x", "2"), "[a]\r\nx = 2\r\n");
        // đọc lại bằng chính parser
        assert_eq!(Config::parse(&set_in_text(t, "b", "idd", "true")).str("b", "idd", ""), "true");
    }

    #[test]
    fn embedded_default_matches_builtin_defaults() {
        let c = Config::parse(DEFAULT_CONFIG);
        assert_eq!(c.num("monitor_server", "monitor_port", 0u16), 1212);
        assert_eq!(c.num("h264_server", "fps", 0u32), 60);
        assert_eq!(c.num("h264_server", "bitrate_kbps", 0u32), 10000);
        assert_eq!(c.num("session_ctl", "ctrl_port", 0u16), 1218);
        assert_eq!(c.opt_str("h264_server", "ffmpeg_path"), None);
    }

    #[test]
    fn parses_sections_and_types() {
        let c = Config::parse(
            "# c\n[Python]\nuse_venv = yes\ndebug = False\n[h264_server]\nFPS=60\nffmpeg_path =\nx = 1.5 # note\nrect = 1, 2,3,4\n",
        );
        assert_eq!(c.num("h264_server", "fps", 0u32), 60);
        assert!(!c.boolean("python", "debug", true));
        assert!(c.boolean("python", "use_venv", false));
        assert_eq!(c.opt_str("h264_server", "ffmpeg_path"), None);
        assert_eq!(c.num("h264_server", "x", 0f64), 1.5);
        assert_eq!(c.rect("h264_server", "rect"), Some((1, 2, 3, 4)));
        assert_eq!(c.num("h264_server", "missing", 7u16), 7);
        assert_eq!(c.num("h264_server", "ffmpeg_path", 9u16), 9);
    }
}
