use crate::client::Session;
use crate::error::{Failure, Result};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use serde::Deserialize;
use serde_json::json;

const MAX_PICTURE: u64 = 512 * 1024;

#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub struct Telegram {
    pub available: bool,
    pub bot: String,
    pub linked: bool,
    pub username: Option<String>,
    pub phone: Option<String>,
}

#[derive(Clone, Deserialize)]
pub struct TelegramLink {
    pub code: String,
    pub url: String,
}

impl Session {
    pub fn user_id(&self) -> &str {
        &self.user_id
    }

    pub fn picture(&self, path: &str) -> Result<Option<Vec<u8>>> {
        let request = self.agent.get(format!("{}/api/{path}", self.base)).header("authorization", format!("Bearer {}", *self.token));
        let mut reply = request.call().map_err(|_| Failure::Network)?;
        match reply.status().as_u16() {
            200 => reply.body_mut().with_config().limit(MAX_PICTURE).read_to_vec().map(Some).map_err(|_| Failure::Network),
            status @ (429 | 500..) => Err(Failure::Code(status, "error".into())),
            _ => Ok(None),
        }
    }

    pub fn save_photo(&self, image: &[u8]) -> Result<Option<i64>> {
        Ok(self.send("PUT", "/api/me/avatar", json!({ "image": STANDARD.encode(image) }))?["avatarVersion"].as_i64())
    }

    pub fn remove_photo(&self) -> Result<()> {
        self.send("DELETE", "/api/me/avatar", json!({})).map(|_| ())
    }

    pub fn telegram(&self) -> Result<Telegram> {
        self.get("/api/telegram")
    }

    pub fn link_telegram(&self) -> Result<TelegramLink> {
        let link: TelegramLink =
            serde_json::from_value(self.send("POST", "/api/telegram/link", json!({}))?).map_err(|_| Failure::Network)?;
        if link.url.starts_with("https://t.me/") {
            Ok(link)
        } else {
            Err(Failure::Network)
        }
    }

    pub fn unlink_telegram(&self) -> Result<()> {
        self.send("DELETE", "/api/telegram", json!({})).map(|_| ())
    }
}
