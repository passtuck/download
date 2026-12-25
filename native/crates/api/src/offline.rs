use crate::auth::{complete, resolve, Credentials, Prepared};
use crate::client::{agent, read, server, Link, Session};
use crate::error::{Failure, Result};
use crate::keys::{KeyStore, Keys, Slot};
use chrono::{SecondsFormat, Utc};
use passtuck_core::crypto::{self, Kdf, Key};
use passtuck_core::vault::{Gate, Org, Vault};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use zeroize::Zeroizing;

const MAX_AGE: i64 = 30 * 24 * 3600 * 1000;
const MAX_EVENTS: usize = 5000;
const EVENT_BATCH: usize = 500;
const HEALTH: Duration = Duration::from_secs(6);

static LOG: Mutex<()> = Mutex::new(());

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Known {
    pub salt: String,
    pub kdf: Kdf,
    pub protected_key: String,
    pub secret_key_id: Option<String>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Head {
    user_id: String,
    #[serde(flatten)]
    known: Known,
    protected_private_key: String,
    locale: Option<String>,
    saved_at: i64,
}

struct Copy {
    head: Head,
    data: String,
}

#[derive(Default, Deserialize, Serialize)]
pub(crate) struct Contents {
    pub orgs: Value,
    pub teams: BTreeMap<String, TeamCopy>,
    pub items: BTreeMap<String, ItemCopy>,
}

#[derive(Default, Deserialize, Serialize)]
pub(crate) struct TeamCopy {
    pub tree: Value,
    pub favorites: Value,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ItemCopy {
    pub org: String,
    pub folder: String,
    pub meta: String,
    pub secret: String,
    pub rotate_after: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Row {
    id: String,
    project_id: String,
    meta: Option<String>,
    secret: Option<String>,
    rotate_after: Option<String>,
    created_at: String,
    updated_at: String,
}

#[derive(Deserialize)]
struct Rows {
    items: Vec<Row>,
}

#[derive(Clone, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Viewed {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    org: String,
    item_id: String,
    #[serde(rename = "type")]
    kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    action: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    field: Option<String>,
    at: String,
}

pub enum Again {
    Offline,
    Password,
    Open(Box<Session>),
}

pub(crate) fn hold<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

fn copy_aad(user: &str) -> String {
    format!("offline-copy|{user}")
}

fn log_aad(user: &str) -> String {
    format!("offline-log|{user}")
}

impl Copy {
    fn load(store: &dyn KeyStore, email: &str) -> Option<Self> {
        let text = store.read(Slot::Copy, email)?;
        let (head, data) = text.split_once('\n')?;
        Some(Self { head: serde_json::from_str(head).ok()?, data: data.into() })
    }

    fn save(&self, store: &dyn KeyStore, email: &str) -> bool {
        let Ok(head) = serde_json::to_string(&self.head) else { return false };
        store.write(Slot::Copy, email, Some(&format!("{head}\n{}", self.data)))
    }

    fn fresh(&self) -> bool {
        Utc::now().timestamp_millis() - self.head.saved_at <= MAX_AGE
    }

    fn open(&self, key: &Key) -> Option<Zeroizing<Vec<u8>>> {
        crypto::decrypt(key, &self.data, &copy_aad(&self.head.user_id)).ok()
    }
}

impl Contents {
    fn has_folder(&self, id: &str) -> bool {
        let folders = self.teams.values().filter_map(|t| t.tree["projects"].as_array()).flatten();
        folders.into_iter().any(|p| p["id"] == id && p["myKey"].is_string())
    }

    pub fn list(&self, folder: &str) -> Option<Vec<(&String, &ItemCopy)>> {
        self.has_folder(folder).then(|| self.items.iter().filter(|(_, i)| i.folder == folder).collect())
    }

    fn latest(&self, org: &str) -> Option<&str> {
        self.items.values().filter(|i| i.org == org).map(|i| i.updated_at.as_str()).max()
    }

    fn same(&self, row: &Row) -> Option<&ItemCopy> {
        self.items.get(&row.id).filter(|i| i.updated_at == row.updated_at)
    }

    fn covers(&self, rows: &[Row]) -> bool {
        rows.iter().all(|r| (r.meta.is_some() && r.secret.is_some()) || self.same(r).is_some())
    }

    fn take(&mut self, org: &str, team: TeamCopy, rows: Vec<Row>, known: &Self) {
        self.teams.insert(org.into(), team);
        for row in rows {
            let old = known.same(&row);
            let meta = row.meta.clone().or_else(|| old.map(|i| i.meta.clone()));
            let secret = row.secret.clone().or_else(|| old.map(|i| i.secret.clone()));
            let (Some(meta), Some(secret), true) = (meta, secret, self.has_folder(&row.project_id)) else { continue };
            let item = ItemCopy {
                org: org.into(),
                folder: row.project_id,
                meta,
                secret,
                rotate_after: row.rotate_after,
                created_at: row.created_at,
                updated_at: row.updated_at,
            };
            self.items.insert(row.id, item);
        }
    }
}

pub fn reachable() -> bool {
    let request = agent().get(format!("{}/api/health", server())).config().timeout_global(Some(HEALTH)).build();
    read::<Value>(request.call()).is_ok_and(|v| v.is_object())
}

pub fn has_copy(store: &dyn KeyStore, email: &str) -> bool {
    store.offline() && Copy::load(store, email).is_some_and(|c| c.fresh())
}

pub(crate) fn drop_copy(store: &dyn KeyStore, email: &str) {
    store.write(Slot::Copy, email, None);
}

pub(crate) fn drop_stale(store: &dyn KeyStore, email: &str, salt: &str) {
    if store.read(Slot::Copy, email).is_some() && Copy::load(store, email).is_none_or(|c| c.head.known.salt != salt) {
        drop_copy(store, email);
    }
}

pub(crate) fn open_copy(c: &Credentials, store: &Arc<dyn KeyStore>) -> Result<Option<Session>> {
    let email = c.email.trim().to_lowercase();
    let Some(copy) = Some(&**store).filter(|s| s.offline()).and_then(|s| Copy::load(s, &email)) else { return Ok(None) };
    if !copy.fresh() {
        drop_copy(&**store, &email);
        return Err(Failure::Code(0, "offline_expired".into()));
    }
    let Head { user_id, known, protected_private_key, locale, .. } = copy.head;
    let secret_key = resolve(known.secret_key_id.as_deref(), c, &**store, &email)?;
    let login = crypto::derive_login(&c.password, &known.salt, &known.kdf, secret_key.as_ref().map(|k| k.as_str()))?;
    let wrong = |_| Failure::Code(401, "invalid_credentials".into());
    let user_key = crypto::unlock_user_key(&login.enc_key, &known.protected_key).map_err(wrong)?;
    let private = crypto::unlock_private_key(&user_key, &protected_private_key).map_err(wrong)?;
    let prepared =
        Prepared { login, salt: known.salt.clone(), kdf: known.kdf.clone(), secret_key, secret_key_id: known.secret_key_id.clone() };
    Ok(Some(Session {
        agent: agent(),
        base: server(),
        token: Zeroizing::default(),
        user_id,
        private,
        user_key,
        keys: Keys::stored(email, store.clone()),
        protected_private: protected_private_key,
        link: Link { known: Mutex::new(Some(known)), prepared: Some(prepared), ..Link::default() },
        locale,
        theme: None,
        photo: None,
    }))
}

impl Session {
    pub fn is_copy(&self) -> bool {
        self.link.prepared.is_some()
    }

    pub fn offline(&self) -> bool {
        self.is_copy() || self.link.down.load(Relaxed)
    }

    pub fn back_online(&self) {
        self.link.down.store(false, Relaxed);
        *hold(&self.link.opened) = None;
    }

    pub fn take_changed(&self) -> bool {
        self.link.changed.swap(false, Relaxed)
    }

    pub(crate) fn lost(&self) {
        if !self.is_copy() && !self.link.down.load(Relaxed) && self.opened().is_some() {
            self.link.down.store(true, Relaxed);
        }
    }

    fn opened(&self) -> Option<Arc<Contents>> {
        let mut opened = hold(&self.link.opened);
        if opened.is_none() {
            let store = Some(self.keys.store()).filter(|s| s.offline())?;
            let copy = Copy::load(store, self.keys.email()).filter(|c| c.head.user_id == self.user_id && c.fresh())?;
            *opened = Some(Arc::new(serde_json::from_slice(&copy.open(&self.user_key)?).ok()?));
        }
        opened.clone()
    }

    pub(crate) fn kept<T>(&self, load: impl FnOnce() -> Result<T>, pick: impl Fn(&Contents) -> Option<T>) -> Result<(T, bool)> {
        let saved = || self.opened().and_then(|c| pick(&c));
        if self.offline() {
            if let Some(value) = saved() {
                return Ok((value, true));
            }
        }
        match load() {
            Ok(value) => {
                if self.link.down.load(Relaxed) {
                    self.back_online();
                }
                Ok((value, false))
            }
            Err(e) if e.unreachable() => {
                let value = saved().ok_or(e)?;
                self.lost();
                Ok((value, true))
            }
            Err(e) => Err(e),
        }
    }

    pub(crate) fn guarded(&self, mut vault: Vault) -> Vault {
        if self.offline() {
            vault.read_only();
        }
        vault
    }

    pub fn stop_copying(&self) {
        hold(&self.link.guard).closed = true;
    }

    pub(crate) fn forget_copy(&self) {
        let mut guard = hold(&self.link.guard);
        guard.version += 1;
        drop_copy(self.keys.store(), self.keys.email());
    }

    pub(crate) fn update_copy(&self, known: Known) {
        let mut guard = hold(&self.link.guard);
        guard.version += 1;
        let (store, email) = (self.keys.store(), self.keys.email());
        if let Some(mut copy) = Copy::load(store, email) {
            copy.head.known = known.clone();
            if copy.head.user_id != self.user_id || !copy.save(store, email) {
                drop_copy(store, email);
            }
        }
        *hold(&self.link.known) = Some(known);
    }

    fn viewed(&self) -> Vec<Viewed> {
        let sealed = self.keys.store().read(Slot::Log, &self.user_id);
        sealed.and_then(|s| crypto::decrypt_json(&self.user_key, &s, &log_aad(&self.user_id)).ok()).unwrap_or_default()
    }

    fn save_log(&self, events: &[Viewed]) {
        let sealed = crypto::encrypt_json(&self.user_key, &events, &log_aad(&self.user_id)).ok().filter(|_| !events.is_empty());
        if sealed.is_some() || events.is_empty() {
            self.keys.store().write(Slot::Log, &self.user_id, sealed.as_deref());
        }
    }

    pub(crate) fn note(&self, item: &str, kind: &str, action: Option<&str>, field: Option<&str>) {
        let Some(org) = self.opened().and_then(|c| Some(c.items.get(item)?.org.clone())) else { return };
        let _one = hold(&LOG);
        let mut events = self.viewed();
        events.push(Viewed {
            org,
            item_id: item.into(),
            kind: kind.into(),
            action: action.map(Into::into),
            field: field.map(Into::into),
            at: Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true),
        });
        let extra = events.len().saturating_sub(MAX_EVENTS);
        self.save_log(&events[extra..]);
    }

    fn send_log(&self) -> Result<()> {
        loop {
            let events = {
                let _one = hold(&LOG);
                self.viewed()
            };
            let Some(org) = events.first().map(|e| e.org.clone()) else { return Ok(()) };
            let batch: Vec<Viewed> = events.into_iter().filter(|e| e.org == org).take(EVENT_BATCH).collect();
            let sent: Vec<Viewed> = batch.iter().map(|e| Viewed { org: String::new(), ..e.clone() }).collect();
            match self.send("POST", &format!("/api/orgs/{org}/offline/events"), json!({ "events": sent })) {
                Ok(_) | Err(Failure::Code(400 | 403 | 404, _)) => {}
                Err(e) => return Err(e),
            }
            let _one = hold(&LOG);
            let mut left = self.viewed();
            left.retain(|e| !batch.contains(e));
            self.save_log(&left);
        }
    }

    fn known_now(&self, copy: Option<&Copy>) -> Result<Option<Known>> {
        let now: Value = self.get("/api/me/credentials")?;
        let same = |k: &Known| now["salt"] == k.salt.as_str();
        let known = copy.map(|c| c.head.known.clone()).filter(same).or_else(|| hold(&self.link.known).clone().filter(same));
        Ok(known.map(|k| Known { secret_key_id: now["secretKeyId"].as_str().map(Into::into), ..k }))
    }

    fn rows(&self, org: &str, since: Option<&str>) -> Result<Vec<Row>> {
        let body = since.map_or_else(|| json!({}), |s| json!({ "since": s }));
        let reply = self.send("POST", &format!("/api/orgs/{org}/offline"), body)?;
        serde_json::from_value::<Rows>(reply).map(|r| r.items).map_err(|_| Failure::Network)
    }

    fn team_rows(&self, id: &str, known: &Contents) -> Result<(TeamCopy, Vec<Row>)> {
        let team =
            TeamCopy { tree: self.get(&format!("/api/orgs/{id}/tree"))?, favorites: self.get(&format!("/api/orgs/{id}/favorites"))? };
        let rows = self.rows(id, known.latest(id))?;
        Ok((team, if known.covers(&rows) { rows } else { self.rows(id, None)? }))
    }

    fn collect(&self, known: &Contents) -> Result<Contents> {
        let mut next = Contents { orgs: self.get("/api/orgs")?, ..Contents::default() };
        let orgs: Vec<Org> = serde_json::from_value(next.orgs.clone()).map_err(|_| Failure::Network)?;
        for org in orgs.iter().filter(|o| o.gate() == Gate::Open) {
            let id = &org.id;
            match self.team_rows(id, known) {
                Ok((team, rows)) => next.take(id, team, rows, known),
                Err(Failure::Code(403 | 404, _)) => {}
                Err(e) => return Err(e),
            }
        }
        Ok(next)
    }

    pub fn sync(&self) -> Result<()> {
        if self.offline() {
            return Ok(());
        }
        let _one = hold(&self.link.syncing);
        self.send_log()?;
        let (store, email) = (self.keys.store(), self.keys.email());
        if !store.offline() {
            return Ok(());
        }
        let version = hold(&self.link.guard).version;
        let copy = Copy::load(store, email).filter(|c| c.head.user_id == self.user_id);
        let Some(known) = self.known_now(copy.as_ref())? else {
            let guard = hold(&self.link.guard);
            if !guard.closed && guard.version == version {
                drop_copy(store, email);
            }
            return Ok(());
        };
        let saved = copy.as_ref().and_then(|c| c.open(&self.user_key));
        let old: Contents = saved.as_ref().and_then(|text| serde_json::from_slice(text).ok()).unwrap_or_default();
        let next = self.collect(&old)?;
        drop(old);
        let text = Zeroizing::new(serde_json::to_vec(&next).map_err(|_| Failure::Storage)?);
        let data = match copy {
            Some(copy) if saved.as_ref() == Some(&text) => copy.data,
            _ => crypto::encrypt(&self.user_key, &text, &copy_aad(&self.user_id))?,
        };
        let head = Head {
            user_id: self.user_id.clone(),
            known,
            protected_private_key: self.protected_private.clone(),
            locale: self.locale.clone(),
            saved_at: Utc::now().timestamp_millis(),
        };
        let guard = hold(&self.link.guard);
        if guard.closed || guard.version != version || self.offline() {
            return Ok(());
        }
        if (Copy { head, data }).save(store, email) {
            Ok(())
        } else {
            Err(Failure::Storage)
        }
    }

    pub fn sign_in_again(&self) -> Again {
        let Some(prepared) = &self.link.prepared else { return Again::Password };
        let email = self.keys.email();
        let again = || {
            let pre = crate::auth::prelogin(&self.agent, &self.base, email)?;
            drop_stale(self.keys.store(), email, &pre.salt);
            if pre.salt != prepared.salt {
                return Ok(None);
            }
            complete(prepared, email, "", self.keys.shared()).map(Some)
        };
        if !reachable() {
            return Again::Offline;
        }
        match again() {
            Ok(Some(session)) => Again::Open(Box::new(session)),
            Err(e) if e.unreachable() => Again::Offline,
            _ => Again::Password,
        }
    }
}

#[cfg(test)]
#[path = "offline_tests.rs"]
mod tests;
