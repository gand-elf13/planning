use std::collections::BTreeMap;
use std::path::Path;

#[derive(Clone, Debug)]
pub struct Config {
    pub sync_enabled: bool,
    pub sync_server: String,
    pub account: String,
    pub focus_seconds: i64,
    pub theme_mode: String, // auto|light|dark
    pub hour_24: bool,
    pub export_dir: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            sync_enabled: false,
            sync_server: "https://www.focustodo.net/".into(),
            account: String::new(),
            focus_seconds: 1500,
            theme_mode: "auto".into(),
            hour_24: true,
            export_dir: String::new(),
        }
    }
}

impl Config {
    pub fn load(path: &Path) -> Self {
        let mut cfg = Self::default();
        let Ok(text) = std::fs::read_to_string(path) else { return cfg; };
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') { continue; }
            let Some((k,v)) = line.split_once('=') else { continue; };
            let k = k.trim();
            let v = v.trim().trim_matches('"');
            match k {
                "sync_enabled" => cfg.sync_enabled = v == "true" || v == "1",
                "sync_server" => if !v.is_empty() { cfg.sync_server = v.to_string(); },
                "account" => cfg.account = v.to_string(),
                "focus_seconds" => if let Ok(n) = v.parse() { cfg.focus_seconds = n; },
                "theme_mode" => cfg.theme_mode = v.to_string(),
                "hour_24" => cfg.hour_24 = v == "true" || v == "1",
                "export_dir" => cfg.export_dir = v.to_string(),
                _ => {}
            }
        }
        cfg
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let mut out = String::new();
        out.push_str("# Planning config\n");
        out.push_str(&format!("sync_enabled = {}\n", self.sync_enabled));
        out.push_str(&format!("sync_server = {}\n", self.sync_server));
        out.push_str(&format!("account = {}\n", self.account));
        out.push_str(&format!("focus_seconds = {}\n", self.focus_seconds));
        out.push_str(&format!("theme_mode = {}\n", self.theme_mode));
        out.push_str(&format!("hour_24 = {}\n", self.hour_24));
        out.push_str(&format!("export_dir = {}\n", self.export_dir));
        crate::paths::atomic_write(path, out.as_bytes())
    }
}
