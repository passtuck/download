use crate::client::Session;
use crate::error::Result;
use crate::offline::{Contents, TeamCopy};
use passtuck_core::crypto;
use passtuck_core::security::random;
use passtuck_core::vault::{Folder, Gate, Group, Org, Vault};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::atomic::Ordering::Relaxed;

#[derive(Deserialize)]
struct Client {
    id: String,
    data: String,
    #[serde(default)]
    perms: Vec<String>,
    #[serde(default)]
    restricted: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Project {
    id: String,
    client_id: Option<String>,
    data: String,
    my_key: Option<String>,
    #[serde(default)]
    perms: Vec<String>,
    #[serde(default)]
    restricted: bool,
    #[serde(default)]
    rotate_count: i32,
    #[serde(default)]
    submitted_requests: i32,
}

#[derive(Deserialize)]
struct Tree {
    clients: Vec<Client>,
    projects: Vec<Project>,
}

#[derive(Deserialize)]
pub(crate) struct Named {
    pub name: String,
}

impl Session {
    pub fn new_team(&self, name: &str) -> Result<String> {
        let id = random::uuid();
        let key = crypto::new_key();
        let wrapped = crypto::wrap_shared_key(&self.private, &key, &format!("org-key|{id}|{}", self.user_id))?;
        self.send("POST", "/api/orgs", json!({ "id": id, "name": name, "orgKey": wrapped }))?;
        Ok(id)
    }

    pub fn vault(&self, wanted: Option<&str>) -> Result<Vault> {
        let (orgs, _): (Vec<Org>, _) = self.kept(|| self.get("/api/orgs"), |c| serde_json::from_value(c.orgs.clone()).ok())?;
        let known = orgs.iter().find(|o| Some(o.id.as_str()) == wanted);
        let found = known.or_else(|| orgs.iter().find(|o| o.gate() == Gate::Open)).or(orgs.first()).cloned();
        let Some(org) = found else {
            return Ok(self.guarded(Vault { orgs, ..Vault::default() }));
        };
        let gate = org.gate();
        if gate != Gate::Open {
            return Ok(self.guarded(Vault { gate, org: Org { perms: Vec::new(), ..org }, orgs, ..Vault::default() }));
        }
        let wrapped = org.org_key.clone().unwrap_or_default();
        let org_key = crypto::unwrap_shared_key(&self.private, &wrapped, &format!("org-key|{}|{}", org.id, self.user_id))?;
        let team = |c: &Contents, part: fn(&TeamCopy) -> &Value| c.teams.get(&org.id).map(|t| part(t).clone());
        let (tree, _): (Tree, _) =
            self.kept(|| self.get(&format!("/api/orgs/{}/tree", org.id)), |c| serde_json::from_value(team(c, |t| &t.tree)?).ok())?;
        let (favorites, _) = self
            .kept(|| self.get(&format!("/api/orgs/{}/favorites", org.id)), |c| serde_json::from_value(team(c, |t| &t.favorites)?).ok())
            .unwrap_or_default();
        let groups = tree
            .clients
            .into_iter()
            .map(|c| {
                let named: Named = crypto::decrypt_json(&org_key, &c.data, &format!("client|{}", c.id))?;
                Ok(Group { id: c.id, name: named.name, perms: c.perms, restricted: c.restricted })
            })
            .collect::<Result<_>>()?;
        let folders = tree
            .projects
            .into_iter()
            .map(|p| {
                let named: Named = crypto::decrypt_json(&org_key, &p.data, &format!("project|{}", p.id))?;
                let aad = format!("project-key|{}|{}", p.id, self.user_id);
                let key = p.my_key.as_ref().map(|k| crypto::unwrap_shared_key(&self.private, k, &aad)).transpose()?;
                Ok(Folder {
                    id: p.id,
                    name: named.name,
                    group: p.client_id,
                    key,
                    perms: p.perms,
                    restricted: p.restricted,
                    rotate: p.rotate_count,
                    submitted: p.submitted_requests,
                })
            })
            .collect::<Result<_>>()?;
        self.link.changed.store(true, Relaxed);
        Ok(self.guarded(Vault { gate, orgs, org, org_key, groups, folders, favorites }))
    }
}
