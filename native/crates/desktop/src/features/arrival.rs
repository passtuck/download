use crate::platform::config::{self, Config};
use crate::platform::electron::{self, Old};
use crate::platform::keychain::Keychain;
use passtuck_api::{KeyStore, Slot};

const MAX_TRIES: u8 = 3;
const WAITS: [u32; 7] = [1, 5, 15, 30, 60, 240, 0];

pub fn from_electron(mut config: Config, fresh: bool) -> Config {
    if config.arrived || config.arrivals >= MAX_TRIES {
        return config;
    }
    let Some(dir) = electron::dir() else {
        config.arrived = true;
        return config;
    };
    config.arrivals += 1;
    config::save(&config);
    if let Some(old) = electron::read(&dir) {
        config.arrived = bring(&mut config, &old, fresh, &Keychain);
        config::save(&config);
    }
    config
}

fn bring(config: &mut Config, old: &Old, fresh: bool, store: &dyn KeyStore) -> bool {
    if fresh {
        settings(config, old);
    }
    if !old.own_server() {
        return true;
    }
    let (accounts, known) = (old.accounts(), config.remembered());
    let mut saved = true;
    for (slot, name) in [(Slot::Current, "passtuck.secretKeys"), (Slot::Pending, "passtuck.secretKeys.pending")] {
        for (email, key) in old.keys(name) {
            if accounts.contains(&email) && !known.contains(&email) && store.read(slot, &email).is_none() {
                saved &= store.write(slot, &email, Some(&key));
            }
        }
    }
    if saved || config.arrivals >= MAX_TRIES {
        let last = config.email.clone();
        for email in accounts.iter().rev().filter(|e| !known.contains(e)) {
            config.remember(email);
        }
        if !last.is_empty() {
            config.remember(&last);
        }
    }
    saved
}

fn settings(config: &mut Config, old: &Old) {
    if let Some(locale) = old.value("passtuck.locale").filter(|l| ["en", "uk", "ru"].contains(l)) {
        config.locale = locale.into();
    }
    if let Some(theme) = old.value("passtuck.theme").filter(|t| ["light", "dark"].contains(t)) {
        config.theme = theme.into();
    }
    if let Some(wait) = old.value("passtuck.autolock").and_then(|v| v.parse().ok()).filter(|v| WAITS.contains(v)) {
        config.auto_lock = wait;
    }
    config.site_icons = old.value("passtuck.showSiteIcons") != Some("0");
    config.offline = old.value("passtuck.offline") != Some("off");
    config.start_hidden = old.flag("startHidden").unwrap_or(config.start_hidden);
    config.close_to_tray = old.flag("closeToTray").unwrap_or(config.close_to_tray);
    config.auto_update = old.flag("autoUpdate").unwrap_or(config.auto_update);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::electron::sample;
    use serde_json::json;
    use std::collections::HashMap;
    use std::sync::Mutex;
    use zeroize::Zeroizing;

    #[derive(Default)]
    struct Memory {
        kept: Mutex<HashMap<(bool, String), String>>,
        broken: bool,
    }

    impl KeyStore for Memory {
        fn read(&self, slot: Slot, email: &str) -> Option<Zeroizing<String>> {
            self.kept.lock().unwrap().get(&(matches!(slot, Slot::Pending), email.into())).cloned().map(Zeroizing::new)
        }

        fn write(&self, slot: Slot, email: &str, value: Option<&str>) -> bool {
            if !self.broken {
                self.kept.lock().unwrap().insert((matches!(slot, Slot::Pending), email.into()), value.unwrap().into());
            }
            !self.broken
        }
    }

    fn old(config: serde_json::Value) -> Old {
        let values = [
            ("passtuck.accounts", r#"["one@x.io","two@x.io","bad"]"#),
            ("passtuck.secretKeys", r#"{"one@x.io":"K1","two@x.io":"K2","gone@x.io":"K3"}"#),
            ("passtuck.secretKeys.pending", r#"{"one@x.io":"N1"}"#),
            ("passtuck.locale", "uk"),
            ("passtuck.theme", "system"),
            ("passtuck.autolock", "15"),
            ("passtuck.offline", "off"),
        ];
        sample(&values, config)
    }

    #[test]
    fn everything_moves_to_a_new_program() {
        let (mut config, store) = (Config::default(), Memory::default());
        assert!(bring(&mut config, &old(json!({ "closeToTray": false, "autoUpdate": false })), true, &store));
        assert_eq!(config.remembered(), ["one@x.io", "two@x.io"]);
        assert_eq!((config.locale.as_str(), config.theme.as_str(), config.auto_lock), ("uk", "", 15));
        assert!(!config.offline && !config.close_to_tray && !config.auto_update && config.site_icons && config.start_hidden);
        let kept = store.kept.lock().unwrap();
        assert_eq!(kept[&(false, "one@x.io".into())], "K1");
        assert_eq!(kept[&(false, "two@x.io".into())], "K2");
        assert_eq!(kept[&(true, "one@x.io".into())], "N1");
        assert_eq!(kept.len(), 3);
    }

    #[test]
    fn what_is_already_here_stays() {
        let (mut config, store) = (Config { locale: "en".into(), ..Config::default() }, Memory::default());
        config.remember("two@x.io");
        store.write(Slot::Current, "two@x.io", Some("NEWER"));
        assert!(bring(&mut config, &old(json!({})), false, &store));
        assert_eq!(config.remembered(), ["two@x.io", "one@x.io"]);
        assert_eq!((config.locale.as_str(), config.auto_lock, config.offline), ("en", 5, true));
        assert_eq!(store.kept.lock().unwrap()[&(false, "two@x.io".into())], "NEWER");
    }

    #[test]
    fn a_foreign_server_is_left_behind() {
        let (mut config, store) = (Config::default(), Memory::default());
        assert!(bring(&mut config, &old(json!({ "apiBase": "https://vault.example.com" })), true, &store));
        assert!(config.remembered().is_empty() && store.kept.lock().unwrap().is_empty());
        assert_eq!(config.locale, "uk");
    }

    #[test]
    fn a_failed_save_is_tried_again() {
        let mut config = Config::default();
        assert!(!bring(&mut config, &old(json!({})), true, &Memory { broken: true, ..Memory::default() }));
        assert!(config.remembered().is_empty());
        let store = Memory::default();
        assert!(bring(&mut config, &old(json!({})), false, &store));
        assert_eq!((config.remembered().len(), store.kept.lock().unwrap().len()), (2, 3));
    }
}
