use crate::client::Session;
use crate::error::Result;
use crate::team::{part, Member, Role};
use serde::Deserialize;
use serde_json::Value;

pub const LOG_PAGE: usize = 100;

#[derive(Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LogEntry {
    pub id: i64,
    pub user_id: Option<String>,
    pub email: Option<String>,
    pub project_id: Option<String>,
    pub item_id: Option<String>,
    pub action: String,
    pub details: Value,
    pub ip: Option<String>,
    pub at: String,
}

#[derive(Clone, Default, PartialEq)]
pub struct LogQuery {
    pub before: Option<i64>,
    pub user: Option<String>,
    pub actions: Option<&'static str>,
    pub from: Option<String>,
    pub to: Option<String>,
}

impl Session {
    pub fn log(&self, team: &str, query: &LogQuery) -> Result<Vec<LogEntry>> {
        let mut text = url::form_urlencoded::Serializer::new(String::new());
        text.append_pair("limit", &LOG_PAGE.to_string());
        let before = query.before.map(|id| id.to_string());
        let parts = [
            ("before", before.as_deref()),
            ("userId", query.user.as_deref()),
            ("actions", query.actions),
            ("from", query.from.as_deref()),
            ("to", query.to.as_deref()),
        ];
        text.extend_pairs(parts.into_iter().filter_map(|(k, v)| Some((k, v?))));
        self.get(&format!("/api/orgs/{}/log?{}", part(team), text.finish()))
    }

    pub fn people(&self, team: &str) -> Result<(Vec<Member>, Vec<Role>)> {
        let path = format!("/api/orgs/{}", part(team));
        Ok((self.get(&format!("{path}/members"))?, self.get(&format!("{path}/roles"))?))
    }
}
