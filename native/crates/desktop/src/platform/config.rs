use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct Config {
    pub email: String,
    pub accounts: Vec<String>,
    pub locale: String,
    pub theme: String,
    pub auto_lock: u32,
    pub start_hidden: bool,
    pub close_to_tray: bool,
    pub site_icons: bool,
    pub offline: bool,
    pub auto_update: bool,
    pub arrived: bool,
    pub arrivals: u8,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            email: String::new(),
            accounts: Vec::new(),
            locale: String::new(),
            theme: String::new(),
            auto_lock: 5,
            start_hidden: true,
            close_to_tray: true,
            site_icons: true,
            offline: true,
            auto_update: true,
            arrived: false,
            arrivals: 0,
        }
    }
}

const MAX_ACCOUNTS: usize = 8;

impl Config {
    pub fn remembered(&self) -> Vec<String> {
        let last = Some(&self.email).filter(|e| !e.is_empty() && !self.accounts.contains(e));
        last.into_iter().chain(&self.accounts).take(MAX_ACCOUNTS).cloned().collect()
    }

    pub fn remember(&mut self, email: &str) {
        let known = self.remembered().into_iter().filter(|e| e != email);
        self.accounts = std::iter::once(email.to_string()).chain(known).take(MAX_ACCOUNTS).collect();
        self.email = email.into();
    }

    pub fn forget(&mut self, email: &str) {
        self.accounts = self.remembered().into_iter().filter(|e| e != email).collect();
        self.email = self.accounts.first().cloned().unwrap_or_default();
    }
}

pub fn dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("PASSTUCK_DATA_DIR") {
        return Some(dir.into());
    }
    base().map(|b| b.join("Passtuck Native"))
}

pub fn base() -> Option<PathBuf> {
    #[cfg(windows)]
    let base = std::env::var_os("APPDATA").map(PathBuf::from);
    #[cfg(target_os = "macos")]
    let base = std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support"));
    #[cfg(all(unix, not(target_os = "macos")))]
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")));
    base
}

pub fn exists() -> bool {
    dir().is_some_and(|d| d.join("config.json").exists())
}

pub fn load() -> Config {
    dir().and_then(|d| fs::read(d.join("config.json")).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

pub fn save(config: &Config) {
    let Some(dir) = dir() else { return };
    let write = || -> std::io::Result<()> {
        fs::create_dir_all(&dir)?;
        let temp = dir.join("config.json.tmp");
        fs::write(&temp, serde_json::to_vec_pretty(config)?)?;
        fs::rename(temp, dir.join("config.json"))
    };
    let _ = write();
}

#[cfg(test)]
mod tests {
    use super::Config;

    #[test]
    fn accounts_are_kept_latest_first() {
        let mut config = Config { email: "old@x.io".into(), ..Config::default() };
        assert_eq!(config.remembered(), ["old@x.io"]);
        config.remember("new@x.io");
        assert_eq!(config.remembered(), ["new@x.io", "old@x.io"]);
        config.remember("old@x.io");
        assert_eq!(config.remembered(), ["old@x.io", "new@x.io"]);
        config.forget("old@x.io");
        assert_eq!((config.email.as_str(), config.remembered().len()), ("new@x.io", 1));
        config.forget("new@x.io");
        assert!(config.email.is_empty() && config.remembered().is_empty());
        (0..12).for_each(|n| config.remember(&format!("{n}@x.io")));
        assert_eq!(config.remembered().len(), 8);
    }
}
