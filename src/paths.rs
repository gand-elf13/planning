use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct Paths {
    pub config_dir: PathBuf,
    pub data_dir: PathBuf,
    pub state_dir: PathBuf,
    pub config_file: PathBuf,
    pub tasks_file: PathBuf,
    pub plans_file: PathBuf,
    pub sync_dir: PathBuf,
    pub sync_base_file: PathBuf,
    pub sync_meta_file: PathBuf,
    pub sync_conflicts_file: PathBuf,
    pub sync_session_file: PathBuf,
}

impl Paths {
    pub fn discover() -> Self {
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
        let config_home = abs_env("XDG_CONFIG_HOME").unwrap_or_else(|| home.join(".config"));
        let data_home = abs_env("XDG_DATA_HOME").unwrap_or_else(|| home.join(".local/share"));
        let state_home = abs_env("XDG_STATE_HOME").unwrap_or_else(|| home.join(".local/state"));
        let config_dir = config_home.join("planning");
        let data_dir = data_home.join("planning");
        let state_dir = state_home.join("planning");
        let sync_dir = state_dir.join("sync");
        Self {
            config_file: config_dir.join("config"),
            tasks_file: data_dir.join("tasks.jsonl"),
            plans_file: data_dir.join("plans.json"),
            sync_base_file: sync_dir.join("base.jsonl"),
            sync_meta_file: sync_dir.join("meta.json"),
            sync_conflicts_file: sync_dir.join("conflicts.jsonl"),
            sync_session_file: sync_dir.join("session.json"),
            config_dir,
            data_dir,
            state_dir,
            sync_dir,
        }
    }

    pub fn ensure_dirs(&self) -> std::io::Result<()> {
        for d in [&self.config_dir, &self.data_dir, &self.state_dir, &self.sync_dir] {
            std::fs::create_dir_all(d)?;
        }
        Ok(())
    }
}

fn abs_env(key: &str) -> Option<PathBuf> {
    let v = std::env::var_os(key)?;
    let p = PathBuf::from(v);
    if p.is_absolute() { Some(p) } else { None }
}

pub fn atomic_write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() { std::fs::create_dir_all(parent)?; }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}
