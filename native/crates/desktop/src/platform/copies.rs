use crate::platform::config;
use passtuck_api::Slot;
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use zeroize::Zeroizing;

const COPY: &str = "copy";

static ON: Mutex<bool> = Mutex::new(false);

fn on() -> MutexGuard<'static, bool> {
    ON.lock().unwrap_or_else(PoisonError::into_inner)
}

fn folder() -> Option<PathBuf> {
    config::dir().map(|d| d.join("offline"))
}

fn file(slot: Slot, name: &str) -> Option<PathBuf> {
    let hash = Sha256::digest(format!("{}\n{name}", passtuck_api::server()));
    let name: String = hash.iter().map(|b| format!("{b:02x}")).collect();
    Some(folder()?.join(format!("{name}.{}", if slot == Slot::Copy { COPY } else { "log" })))
}

fn gone(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

fn private(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)
}

fn put(path: &Path, text: &str) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let temp = path.with_extension("tmp");
    let mut file = private(&temp)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    drop(file);
    fs::rename(&temp, path)
}

pub fn enabled() -> bool {
    *on()
}

pub fn enable(wanted: bool) -> bool {
    let mut on = on();
    *on = wanted;
    if wanted {
        return true;
    }
    let Some(entries) = folder().and_then(|d| fs::read_dir(d).ok()) else { return true };
    let old = |p: &PathBuf| p.extension().is_some_and(|e| e == COPY || e == "tmp");
    entries.flatten().map(|e| e.path()).filter(old).filter(|path| gone(path).is_err()).count() == 0
}

pub fn read(slot: Slot, name: &str) -> Option<Zeroizing<String>> {
    let _on = on();
    fs::read_to_string(file(slot, name)?).ok().map(Zeroizing::new)
}

pub fn write(slot: Slot, name: &str, value: Option<&str>) -> bool {
    let on = on();
    let Some(path) = file(slot, name) else { return false };
    match value {
        Some(_) if slot == Slot::Copy && !*on => false,
        Some(text) => put(&path, text).is_ok(),
        None => gone(&path).is_ok(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_live_only_while_the_setting_is_on() {
        let dir = std::env::temp_dir().join(format!("passtuck-copies-{}", std::process::id()));
        std::env::set_var("PASSTUCK_DATA_DIR", &dir);
        assert!(!write(Slot::Copy, "a@x.io", Some("one")));
        assert!(enable(true) && write(Slot::Copy, "a@x.io", Some("one")) && write(Slot::Copy, "a@x.io", Some("two")));
        assert!(write(Slot::Log, "user", Some("log")));
        assert_eq!(read(Slot::Copy, "a@x.io").unwrap().as_str(), "two");
        assert!(read(Slot::Copy, "b@x.io").is_none());
        let names: Vec<_> = fs::read_dir(dir.join("offline")).unwrap().flatten().map(|e| e.file_name().into_string().unwrap()).collect();
        assert!(names.len() == 2 && names.iter().all(|n| !n.contains('@')));
        assert!(enable(false) && read(Slot::Copy, "a@x.io").is_none());
        assert_eq!(read(Slot::Log, "user").unwrap().as_str(), "log");
        assert!(write(Slot::Log, "user", None) && write(Slot::Log, "user", None));
        fs::remove_dir_all(&dir).unwrap();
    }
}
