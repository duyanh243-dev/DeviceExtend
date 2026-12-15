use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SettingsPayload {
    pub encoder: String,
    pub output_idx: String,
    pub show_cursor: bool,
    pub idd_auto: String,
    pub idd_url: String,
    pub scale_threads: String,
    pub security: bool,
    pub pin: String,
    pub tray: bool,
    pub debug: bool,
    #[serde(default = "yes")]
    pub idd_present: bool,
    #[serde(default = "four")]
    pub cpu_threads: usize,
    #[serde(default = "yes")]
    pub ffmpeg_present: bool,
    #[serde(default = "yes")]
    pub ffmpeg_installed: bool,
    #[serde(default)]
    pub ffmpeg_banner_hide: bool,
}

fn four() -> usize {
    4
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InitPayload {
    pub os: String,
    pub version: String,
    pub description: String,
    pub dark: bool,
    pub settings: SettingsPayload,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StatusPayload {
    pub state: String,
    pub device: Option<String>,
    pub resolution: String,
    pub uptime: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginItem {
    pub id: String,
    pub name: String,
    pub phase: String, // "hidden" | "downloading" | "ready" | "error"
    pub ready_ms: u64,
    pub text: String,
    pub speed: Option<String>,
    pub progress: f32, // < 0.0 for indeterminate, 0.0..=1.0 for determinate
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogEntry {
    pub tag: String,
    pub msg: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceRecord {
    pub id: String,
    pub name: String,
    pub allowed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectedClient {
    pub key: serde_json::Value,
    pub display: Option<i64>,
    pub name: Option<String>,
    pub id: Option<String>,
    pub battery: Option<u8>,
    pub charging: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotePayload {
    pub text: String,
    #[serde(default)]
    pub err: bool,
    #[serde(default)]
    pub restart: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PromptPayload {
    pub kind: Option<String>,
    pub title: String,
    pub body: String,
    pub buttons: Vec<String>,
    pub ms: Option<u64>,
}

/// Exact Rust mirror of `window.__de.push({...})`
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PushMessage {
    pub init: Option<InitPayload>,
    pub settings: Option<SettingsPayload>,
    pub status: Option<StatusPayload>,
    pub encoder: Option<String>,
    pub plugins: Option<Vec<PluginItem>>,
    pub logs: Option<Vec<LogEntry>>,
    pub devices: Option<Vec<DeviceRecord>>,
    pub clients: Option<Vec<ConnectedClient>>,
    pub note: Option<NotePayload>,
    pub prompt: Option<PromptPayload>,
    #[serde(default)]
    pub prompt_cancel: bool,
}

/// Exact Rust mirror of `window.ipc.postMessage(...)`
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UiCommand {
    Ready,
    Theme { dark: bool },
    Set { section: String, key: String, value: String },
    ClearLogs,
    PromptChoice(usize),
    RequestDevices,
    DeviceAction { id: String, action: String },
    DisconnectClient(String),
    RestartApp,
    OpenUrl(String),
    InstallFfmpeg,
    InstallIdd,
    HideFfmpegBanner,
}

impl UiCommand {
    #[allow(dead_code)]
    pub fn to_ipc_string(&self) -> String {
        match self {
            UiCommand::Ready => "ready".to_string(),
            UiCommand::Theme { dark } => {
                format!("theme\t{}", if *dark { "dark" } else { "light" })
            }
            UiCommand::Set { section, key, value } => {
                format!("set\t{section}\t{key}\t{value}")
            }
            UiCommand::ClearLogs => "clear".to_string(),
            UiCommand::PromptChoice(idx) => format!("prompt\t{idx}"),
            UiCommand::RequestDevices => "devices".to_string(),
            UiCommand::DeviceAction { id, action } => format!("device\t{id}\t{action}"),
            UiCommand::DisconnectClient(key) => format!("disconnect\t{key}"),
            UiCommand::RestartApp => "restart".to_string(),
            UiCommand::OpenUrl(url) => format!("open\t{url}"),
            UiCommand::InstallFfmpeg => "install_ffmpeg".to_string(),
            UiCommand::InstallIdd => "install_idd".to_string(),
            UiCommand::HideFfmpegBanner => "hide_ffmpeg_banner".to_string(),
        }
    }
}
