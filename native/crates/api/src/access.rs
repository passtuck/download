use crate::client::Session;
use crate::error::Result;
use crate::team::{part, Member, Role};
use serde::Deserialize;
use serde_json::json;

#[derive(Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Grant {
    pub target_kind: String,
    pub target_id: String,
    pub subject_kind: String,
    pub subject_id: String,
    pub perms: Vec<String>,
    pub expires_at: Option<String>,
    pub inherited: bool,
}

#[derive(Clone, PartialEq)]
pub struct Target {
    pub team: String,
    pub kind: &'static str,
    pub id: String,
}

#[derive(Clone, Default)]
pub struct Access {
    pub grants: Vec<Grant>,
    pub members: Vec<Member>,
    pub roles: Vec<Role>,
}

impl Session {
    pub(crate) fn grants(&self, team: &str, kind: &str, id: &str) -> Result<Vec<Grant>> {
        self.get(&format!("/api/orgs/{}/grants?targetKind={kind}&targetId={}", part(team), part(id)))
    }

    pub fn access(&self, target: &Target) -> Result<Access> {
        let team = part(&target.team);
        Ok(Access {
            grants: self.grants(&target.team, target.kind, &target.id)?,
            members: self.get(&format!("/api/orgs/{team}/members"))?,
            roles: self.get(&format!("/api/orgs/{team}/roles"))?,
        })
    }

    pub fn set_grant(&self, target: &Target, subject: (&str, &str), perms: &[String], until: Option<&str>) -> Result<()> {
        let body = json!({
            "targetKind": target.kind,
            "targetId": target.id,
            "subjectKind": subject.0,
            "subjectId": subject.1,
            "perms": perms,
            "expiresAt": until,
        });
        self.send("PUT", &format!("/api/orgs/{}/grants", part(&target.team)), body).map(drop)
    }

    pub fn set_restricted(&self, target: &Target, restricted: bool) -> Result<()> {
        let body = json!({ "targetKind": target.kind, "targetId": target.id, "restricted": restricted });
        self.send("PUT", &format!("/api/orgs/{}/restricted", part(&target.team)), body).map(drop)
    }
}
