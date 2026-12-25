use crate::client::Session;
use crate::error::{Failure, Result};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use passtuck_core::crypto::{decrypt_json, wrap_key_for, Key, PublicKey};
use passtuck_core::vault::{Meta, Org};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;

#[derive(Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Member {
    pub user_id: String,
    pub email: String,
    pub role: String,
    pub role_id: Option<String>,
    pub status: String,
    pub joined_at: String,
    pub removed_at: Option<String>,
    #[serde(rename = "twoFactorEnabled")]
    pub protected: bool,
    pub avatar_version: Option<i64>,
}

#[derive(Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Role {
    pub id: String,
    pub name: String,
    pub preset: Option<String>,
    pub perms: Vec<String>,
    pub member_count: i32,
}

#[derive(Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Invite {
    pub id: String,
    pub role_id: Option<String>,
    pub email: String,
}

#[derive(Default)]
pub struct Team {
    pub members: Vec<Member>,
    pub roles: Vec<Role>,
    pub invites: Vec<Invite>,
    pub folders: HashMap<String, Vec<String>>,
}

pub struct OrgAccess {
    pub id: String,
    pub key: Key,
    pub folders: HashMap<String, Key>,
}

#[derive(Default)]
pub struct RoleChange {
    pub id: String,
    pub team: Option<Vec<String>>,
    pub folders: Option<Vec<String>>,
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TeamPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub website: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contact_email: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub require2fa: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub require_approval: Option<bool>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Lookup {
    registered: bool,
    user_id: Option<String>,
    public_key: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Newcomer {
    user_id: String,
    public_key: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FolderTask {
    project_id: String,
    user_id: String,
    public_key: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct KeyTasks {
    pending_members: Vec<Newcomer>,
    project_keys: Vec<FolderTask>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SealedLeaverItem {
    id: String,
    project_id: String,
    meta: String,
    last_viewed_at: Option<String>,
    rotated: bool,
    checked: bool,
}

#[derive(Deserialize)]
struct SealedLeaver {
    items: Vec<SealedLeaverItem>,
}

#[derive(Clone)]
pub struct LeaverItem {
    pub id: String,
    pub folder: String,
    pub name: String,
    pub viewed: Option<String>,
    pub rotated: bool,
    pub checked: bool,
}

#[derive(Clone, Default)]
pub struct Leaver {
    pub user: String,
    pub items: Vec<LeaverItem>,
}

fn parse<T: serde::de::DeserializeOwned>(value: Value) -> Result<T> {
    serde_json::from_value(value).map_err(|_| Failure::Network)
}

pub(crate) fn part(id: &str) -> String {
    url::form_urlencoded::byte_serialize(id.as_bytes()).collect()
}

impl Session {
    pub fn orgs(&self) -> Result<Vec<Org>> {
        self.get("/api/orgs")
    }

    pub fn team(&self, team: &str, invites: bool, grants: bool) -> Result<Team> {
        let path = format!("/api/orgs/{}", part(team));
        let granted = if grants { self.grants(team, "org", team)? } else { Vec::new() };
        Ok(Team {
            members: self.get(&format!("{path}/members"))?,
            roles: self.get(&format!("{path}/roles"))?,
            invites: if invites { self.get(&format!("{path}/invites"))? } else { Vec::new() },
            folders: granted.into_iter().filter(|g| g.subject_kind == "role").map(|g| (g.subject_id, g.perms)).collect(),
        })
    }

    fn org_key_for(&self, team: &OrgAccess, user: &str, public: &str) -> Result<String> {
        Ok(wrap_key_for(&PublicKey::parse(public)?, &team.key, &format!("org-key|{}|{user}", team.id))?)
    }

    pub fn add_member(&self, team: &OrgAccess, email: &str, role: &str) -> Result<bool> {
        let path = format!("/api/orgs/{}", part(&team.id));
        let found: Lookup = parse(self.send("POST", &format!("{path}/lookup"), json!({ "email": email }))?)?;
        let (true, Some(user), Some(public)) = (found.registered, found.user_id, found.public_key) else { return Ok(false) };
        let key = self.org_key_for(team, &user, &public)?;
        self.send("POST", &format!("{path}/members"), json!({ "userId": user, "roleId": role, "orgKey": key }))?;
        Ok(true)
    }

    pub fn hand_out_keys(&self, team: &OrgAccess) -> Result<bool> {
        let path = format!("/api/orgs/{}", part(&team.id));
        let tasks: KeyTasks = self.get(&format!("{path}/key-tasks"))?;
        for m in &tasks.pending_members {
            let key = self.org_key_for(team, &m.user_id, &m.public_key)?;
            self.send("POST", &format!("{path}/members/{}/activate", part(&m.user_id)), json!({ "orgKey": key }))?;
        }
        let mut folders: HashMap<&str, Vec<Value>> = HashMap::new();
        for task in &tasks.project_keys {
            let Some(key) = team.folders.get(&task.project_id) else { continue };
            let aad = format!("project-key|{}|{}", task.project_id, task.user_id);
            let wrapped = wrap_key_for(&PublicKey::parse(&task.public_key)?, key, &aad)?;
            folders.entry(&task.project_id).or_default().push(json!({ "userId": task.user_id, "wrappedKey": wrapped }));
        }
        for (folder, grants) in folders {
            self.send("POST", &format!("/api/projects/{}/keys", part(folder)), json!({ "grants": grants }))?;
        }
        Ok(!tasks.pending_members.is_empty() || !tasks.project_keys.is_empty())
    }

    pub fn set_role(&self, team: &str, user: &str, role: Option<&str>, was_owner: bool) -> Result<()> {
        let body = match role {
            None => json!({ "owner": true }),
            Some(role) if was_owner => json!({ "owner": false, "roleId": role }),
            Some(role) => json!({ "roleId": role }),
        };
        self.send("PATCH", &format!("/api/orgs/{}/members/{}", part(team), part(user)), body).map(|_| ())
    }

    fn leaver(&self, team: &OrgAccess, user: &str, reply: Value) -> Result<Leaver> {
        let sealed: SealedLeaver = parse(reply)?;
        let open = |i: SealedLeaverItem| {
            let key = team.folders.get(&i.project_id);
            let meta = key.and_then(|k| decrypt_json::<Meta>(k, &i.meta, &format!("item-meta|{}", i.id)).ok());
            LeaverItem {
                name: meta.map_or_else(|| "—".into(), |m| m.name),
                id: i.id,
                folder: i.project_id,
                viewed: i.last_viewed_at,
                rotated: i.rotated,
                checked: i.checked,
            }
        };
        Ok(Leaver { user: user.into(), items: sealed.items.into_iter().map(open).collect() })
    }

    pub fn remove_member(&self, team: &OrgAccess, user: &str) -> Result<Leaver> {
        let reply = self.send("POST", &format!("/api/orgs/{}/members/{}/remove", part(&team.id), part(user)), json!({}))?;
        self.leaver(team, user, reply)
    }

    pub fn offboarding(&self, team: &OrgAccess, user: &str) -> Result<Leaver> {
        let reply = self.get(&format!("/api/orgs/{}/offboarding/{}", part(&team.id), part(user)))?;
        self.leaver(team, user, reply)
    }

    pub fn revoke_invite(&self, id: &str) -> Result<()> {
        self.send("DELETE", &format!("/api/invites/{}", part(id)), json!({})).map(|_| ())
    }

    pub fn create_role(&self, team: &str, name: &str) -> Result<()> {
        self.send("POST", &format!("/api/orgs/{}/roles", part(team)), json!({ "name": name, "perms": [] })).map(|_| ())
    }

    pub fn rename_role(&self, team: &str, role: &str, name: &str) -> Result<()> {
        self.send("PUT", &format!("/api/orgs/{}/roles/{}", part(team), part(role)), json!({ "name": name })).map(|_| ())
    }

    pub fn change_role(&self, team: &str, change: &RoleChange) -> Result<()> {
        let path = format!("/api/orgs/{}", part(team));
        if let Some(perms) = &change.folders {
            let body = json!({ "targetKind": "org", "targetId": team, "subjectKind": "role", "subjectId": change.id, "perms": perms });
            self.send("PUT", &format!("{path}/grants"), body)?;
        }
        if let Some(perms) = &change.team {
            self.send("PUT", &format!("{path}/roles/{}", part(&change.id)), json!({ "perms": perms }))?;
        }
        Ok(())
    }

    pub fn delete_role(&self, team: &str, role: &str) -> Result<()> {
        self.send("DELETE", &format!("/api/orgs/{}/roles/{}", part(team), part(role)), json!({})).map(|_| ())
    }

    pub fn update_team(&self, team: &str, patch: &TeamPatch) -> Result<()> {
        let body = serde_json::to_value(patch).map_err(|_| Failure::Network)?;
        self.send("PATCH", &format!("/api/orgs/{}", part(team)), body).map(|_| ())
    }

    pub fn save_logo(&self, team: &str, image: &[u8]) -> Result<()> {
        self.send("PUT", &format!("/api/orgs/{}/avatar", part(team)), json!({ "image": STANDARD.encode(image) })).map(|_| ())
    }

    pub fn remove_logo(&self, team: &str) -> Result<()> {
        self.send("DELETE", &format!("/api/orgs/{}/avatar", part(team)), json!({})).map(|_| ())
    }
}
