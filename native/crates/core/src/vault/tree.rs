use crate::billing::Subscription;
use crate::crypto::{decrypt_json, encrypt_json, Key, Result};
use serde::Deserialize;
use serde_json::json;
use std::collections::HashSet;

#[derive(Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Quota {
    pub log_days: i32,
    pub members: i32,
    pub totp_items: i32,
}

#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub struct Plan {
    pub plan: String,
    pub billing: Option<Subscription>,
    pub limits: Quota,
    pub usage: Quota,
}

#[derive(Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Org {
    pub id: String,
    pub name: String,
    pub status: String,
    pub role: String,
    pub perms: Vec<String>,
    pub require_approval: bool,
    pub pending_approvals: i32,
    pub org_key: Option<String>,
    pub twofa_missing: bool,
    pub avatar_version: Option<i64>,
    pub require2fa: bool,
    pub description: String,
    pub website: String,
    pub contact_email: String,
    pub created_at: String,
    pub owner_email: Option<String>,
    pub member_count: Option<i32>,
    pub plan: Option<Plan>,
}

impl Org {
    pub fn can(&self, perm: &str) -> bool {
        self.perms.iter().any(|p| p == perm)
    }

    pub fn gate(&self) -> Gate {
        if self.twofa_missing {
            Gate::TwoFactor
        } else if self.status != "active" || self.org_key.is_none() {
            Gate::Pending
        } else {
            Gate::Open
        }
    }
}

pub struct Group {
    pub id: String,
    pub name: String,
    pub perms: Vec<String>,
    pub restricted: bool,
}

impl Group {
    pub fn can(&self, perm: &str) -> bool {
        self.perms.iter().any(|p| p == perm)
    }
}

pub struct Folder {
    pub id: String,
    pub name: String,
    pub group: Option<String>,
    pub key: Option<Key>,
    pub perms: Vec<String>,
    pub restricted: bool,
    pub rotate: i32,
    pub submitted: i32,
}

impl Folder {
    pub fn can(&self, perm: &str) -> bool {
        self.perms.iter().any(|p| p == perm)
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum Gate {
    #[default]
    Open,
    TwoFactor,
    Pending,
}

#[derive(Default)]
pub struct Vault {
    pub gate: Gate,
    pub orgs: Vec<Org>,
    pub org: Org,
    pub org_key: Key,
    pub groups: Vec<Group>,
    pub folders: Vec<Folder>,
    pub favorites: HashSet<String>,
}

impl Vault {
    pub fn read_only(&mut self) {
        for org in self.orgs.iter_mut().chain([&mut self.org]) {
            org.perms.clear();
            org.pending_approvals = 0;
        }
        self.groups.iter_mut().for_each(|g| g.perms.retain(|p| p == "view"));
        self.folders.iter_mut().for_each(|f| f.perms.retain(|p| p == "view"));
    }

    pub fn seal_name(&self, aad: &str, name: &str) -> Result<String> {
        encrypt_json(&self.org_key, &json!({ "name": name }), aad)
    }

    pub fn seal_label(&self, name: &str) -> Result<String> {
        encrypt_json(&self.org_key, &json!({ "name": name }), &format!("log-label|{}", self.org.id))
    }

    pub fn open_label(&self, sealed: &str) -> Option<String> {
        let label: serde_json::Value = decrypt_json(&self.org_key, sealed, &format!("log-label|{}", self.org.id)).ok()?;
        Some(label["name"].as_str()?.into())
    }

    pub fn closed_above(&self, folder: &Folder) -> bool {
        self.groups.iter().any(|g| g.restricted && Some(&g.id) == folder.group.as_ref())
    }

    pub fn can_create_folders(&self) -> bool {
        self.org.can("folders.create")
    }

    pub fn path(&self, folder: &Folder) -> String {
        let group = folder.group.as_ref().and_then(|id| self.groups.iter().find(|g| g.id == *id));
        group.map_or_else(|| folder.name.clone(), |g| format!("{} / {}", g.name, folder.name))
    }
}
