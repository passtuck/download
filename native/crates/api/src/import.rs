use crate::client::Session;
use crate::error::{Failure, Result};
use crate::folders::{new_folder, new_group};
use crate::items::sealed;
use passtuck_core::crypto::Key;
use passtuck_core::security::random;
use passtuck_core::vault::{Imported, ImportedItem, Vault};
use serde_json::json;

const CHUNK: usize = 200;
const NAME: usize = 100;

pub enum Place {
    Folders { group: String, unnamed: String },
    New(String),
    Existing(String, Key),
}

#[derive(Default)]
pub struct Uploaded {
    pub count: usize,
    pub folder: Option<String>,
    pub pending: bool,
    pub error: Option<Failure>,
}

struct Upload<'a> {
    session: &'a Session,
    vault: &'a Vault,
    source: &'a str,
    progress: &'a dyn Fn(usize),
    done: Uploaded,
}

impl Upload<'_> {
    fn folder(&self, name: &str, group: Option<&str>) -> Result<(String, Key)> {
        let id = random::uuid();
        let name: String = name.chars().take(NAME).collect();
        let (change, key) = new_folder(self.vault, self.session, &id, &name, group)?;
        self.session.apply(change)?;
        Ok((id, key))
    }

    fn send(&mut self, (folder, key): (String, Key), items: &[&ImportedItem]) -> Result<()> {
        self.done.folder.get_or_insert_with(|| folder.clone());
        let mut favorites = Vec::new();
        for part in items.chunks(CHUNK) {
            let mut rows = Vec::with_capacity(part.len());
            for item in part {
                let ready = item.ready();
                let mut row = sealed(&key, &ready)?;
                row["id"] = json!(ready.id);
                rows.push(row);
                if item.favorite {
                    favorites.push(ready.id);
                }
            }
            let reply = self.session.send(
                "POST",
                &format!("/api/projects/{folder}/items/bulk"),
                json!({ "items": rows, "source": self.source }),
            )?;
            self.done.pending |= reply["pending"].as_bool().unwrap_or(false);
            self.done.count += part.len();
            (self.progress)(self.done.count);
        }
        for id in favorites {
            let _ = self.session.favorite(&id, true);
        }
        Ok(())
    }

    fn run(&mut self, items: &[ImportedItem], place: Place) -> Result<()> {
        let all: Vec<&ImportedItem> = items.iter().collect();
        match place {
            Place::Existing(id, key) => self.send((id, key), &all),
            Place::New(name) => {
                let folder = self.folder(&name, None)?;
                self.send(folder, &all)
            }
            Place::Folders { group, unnamed } => {
                let names = folder_names(items);
                let parent = random::uuid();
                let parent = (names.len() > 1).then_some(parent.as_str());
                if let Some(id) = parent {
                    self.session.apply(new_group(self.vault, id, &group)?)?;
                }
                for name in names {
                    let folder = self.folder(if name.is_empty() { &unnamed } else { name }, parent)?;
                    let inside: Vec<&ImportedItem> =
                        all.iter().copied().filter(|i| i.folder.as_deref().unwrap_or_default() == name).collect();
                    self.send(folder, &inside)?;
                }
                Ok(())
            }
        }
    }
}

pub fn folder_names(items: &[ImportedItem]) -> Vec<&str> {
    let mut seen = std::collections::HashSet::new();
    items.iter().map(|i| i.folder.as_deref().unwrap_or_default()).filter(|n| seen.insert(*n)).collect()
}

impl Session {
    pub fn import(&self, vault: &Vault, found: &Imported, place: Place, progress: &dyn Fn(usize)) -> Uploaded {
        let mut upload = Upload { session: self, vault, source: found.source, progress, done: Uploaded::default() };
        upload.done.error = upload.run(&found.items, place).err();
        upload.done
    }
}
