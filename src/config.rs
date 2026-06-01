use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Rule {
    pub parent: String,
    #[serde(default)]
    pub window_class: Option<String>,
    pub children: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    pub interval_seconds: u64,
    #[serde(default = "default_grace")]
    pub grace_seconds: u64,
    #[serde(default = "default_window_check")]
    pub use_window_check: bool,
    pub notifications: bool,
    #[serde(default)]
    pub protect_processes: Vec<String>,
    #[serde(default)]
    pub always_kill: Vec<String>,
    pub rules: Vec<Rule>,
}

fn default_grace() -> u64 { 60 }
fn default_window_check() -> bool { true }

impl Default for Config {
    fn default() -> Self {
        Config {
            interval_seconds: 30,
            grace_seconds: 60,
            use_window_check: true,
            notifications: false,
            always_kill: vec![
                "libinput-debug-events".into(),
            ],
            protect_processes: vec![
                "code".into(), "opencode".into(), "chromium".into(), "chrome".into(),
                "firefox".into(), "Xorg".into(), "systemd".into(), "xfce".into(),
                "picom".into(), "Thunar".into(), "xfdesktop".into(), "xfce4-panel".into(),
                "xfce4-taskmanager".into(), "qterminal".into(), "dbus".into(),
                "polkitd".into(), "NetworkManager".into(), "wpa_supplicant".into(),
                "lightdm".into(), "kworker".into(), "kdamond".into(), "kswapd".into(),
                "discord".into(), "slack".into(), "spotify".into(), "xfwm4".into(),
                "xfce4-session".into(), "xfce4-notifyd".into(), "xfce4-power-manager".into(),
            ],
            rules: vec![
                Rule {
                    parent: "studio".into(),
                    window_class: Some("jetbrains-studio".into()),
                    children: vec!["GradleDaemon".into()],
                },
                Rule {
                    parent: "code".into(),
                    window_class: Some("code".into()),
                    children: vec!["node".into(), "npm".into()],
                },
                Rule {
                    parent: "firefox".into(),
                    window_class: Some("firefox".into()),
                    children: vec!["firefox".into()],
                },
                Rule {
                    parent: "chromium".into(),
                    window_class: Some("chromium".into()),
                    children: vec!["chromium".into()],
                },
            ],
        }
    }
}

pub fn path() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/home/komo".into());
    PathBuf::from(home).join(".config/autosweep").join("config.json")
}

pub fn load() -> Config {
    let p = path();

    if p.exists() {
        match fs::read_to_string(&p) {
            Ok(content) => {
                match serde_json::from_str(&content) {
                    Ok(cfg) => return cfg,
                    Err(e) => {
                        eprintln!("[-] Config parse error: {}", e);
                    }
                }
            }
            Err(e) => {
                eprintln!("[-] Config read error: {}", e);
            }
        }
    }

    let cfg = Config::default();
    if let Some(parent) = p.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(&cfg) {
        let _ = fs::write(&p, json);
    }
    cfg
}
