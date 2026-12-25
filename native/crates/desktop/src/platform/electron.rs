use rusty_leveldb::env::Env;
use rusty_leveldb::{in_memory, LdbIterator, MemEnv, DB};
use serde_json::Value;
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use zeroize::Zeroizing;

const ORIGIN: &[u8] = b"_app://passtuck\0";

#[derive(Default)]
pub struct Old {
    values: HashMap<String, Zeroizing<String>>,
    config: Value,
}

pub fn dir() -> Option<PathBuf> {
    if cfg!(feature = "bench") {
        return std::env::var_os("PASSTUCK_OLD_DIR").map(PathBuf::from);
    }
    super::config::base().map(|b| b.join("Passtuck")).filter(|d| d.join("Local Storage").is_dir())
}

fn text(raw: &[u8]) -> Option<String> {
    let (kind, rest) = raw.split_first()?;
    match kind {
        0 => String::from_utf16(&rest.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect::<Vec<_>>()).ok(),
        1 => Some(rest.iter().map(|b| char::from(*b)).collect()),
        _ => None,
    }
}

fn storage(dir: &Path) -> Option<HashMap<String, Zeroizing<String>>> {
    let memory = MemEnv::new();
    for file in std::fs::read_dir(dir).ok()?.flatten() {
        let name = file.file_name();
        if name.to_string_lossy().starts_with("LO") {
            continue;
        }
        let bytes = Zeroizing::new(std::fs::read(file.path()).ok()?);
        let mut copy = memory.open_writable_file(&Path::new("db").join(name)).ok()?;
        copy.write_all(&bytes).ok()?;
        copy.flush().ok()?;
    }
    let mut options = in_memory();
    options.env = Rc::new(Box::new(memory));
    options.create_if_missing = false;
    let mut db = DB::open("db", options).ok()?;
    let mut all = db.new_iter().ok()?;
    let mut found = HashMap::new();
    all.seek(ORIGIN);
    while let Some((key, value)) = all.current() {
        let Some(name) = key.strip_prefix(ORIGIN) else { break };
        if let (Some(name), Some(value)) = (text(name).filter(|n| n.starts_with("passtuck.")), text(&value)) {
            found.insert(name, value.into());
        }
        if !all.advance() {
            break;
        }
    }
    Some(found)
}

pub fn read(dir: &Path) -> Option<Old> {
    let values = storage(&dir.join("Local Storage").join("leveldb"))?;
    let config = std::fs::read(dir.join("config.json")).ok().and_then(|b| serde_json::from_slice(&b).ok());
    Some(Old { values, config: config.unwrap_or_default() })
}

impl Old {
    pub fn value(&self, name: &str) -> Option<&str> {
        self.values.get(name).map(|v| v.as_str())
    }

    pub fn flag(&self, name: &str) -> Option<bool> {
        self.config[name].as_bool()
    }

    pub fn own_server(&self) -> bool {
        self.config["apiBase"].as_str().is_none_or(|s| s == passtuck_api::DEFAULT_SERVER)
    }

    pub fn accounts(&self) -> Vec<String> {
        let list = self.value("passtuck.accounts").and_then(|v| serde_json::from_str::<Vec<String>>(v).ok());
        let last = || self.value("passtuck.lastEmail").map(String::from).into_iter().collect();
        list.unwrap_or_else(last).into_iter().filter(|e| e.contains('@') && e.len() < 255).collect()
    }

    pub fn keys(&self, name: &str) -> HashMap<String, Zeroizing<String>> {
        self.value(name).and_then(|v| serde_json::from_str(v).ok()).unwrap_or_default()
    }
}

#[cfg(test)]
pub fn sample(values: &[(&str, &str)], config: Value) -> Old {
    Old { values: values.iter().map(|(k, v)| (k.to_string(), v.to_string().into())).collect(), config }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_read_in_both_widths() {
        assert_eq!(text(b"\x01caf\xe9").unwrap(), "café");
        assert_eq!(text(&[0, 0x56, 0x04]).unwrap(), "і");
        assert!(text(b"").is_none() && text(b"\x07x").is_none());
    }

    #[test]
    fn damaged_storage_is_skipped() {
        let dir = std::env::temp_dir().join(format!("passtuck-old-{}", std::process::id()));
        let inner = dir.join("Local Storage/leveldb");
        assert!(read(&dir).is_none());
        std::fs::create_dir_all(&inner).unwrap();
        assert!(read(&dir).is_none());
        std::fs::write(inner.join("CURRENT"), "MANIFEST-000001\n").unwrap();
        std::fs::write(inner.join("MANIFEST-000001"), [7u8; 4000]).unwrap();
        assert!(read(&dir).is_none_or(|old| old.accounts().is_empty()));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
