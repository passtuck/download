use crate::auth::Prepared;
use crate::error::{Failure, Result};
use crate::keys::Keys;
use crate::offline::{Contents, Known};
use passtuck_core::crypto::{Key, PrivateKey};
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
use ureq::Agent;
use zeroize::Zeroizing;

pub const DEFAULT_SERVER: &str = "https://app.passtuck.com";

const SYSTEM: &str = if cfg!(windows) {
    "Windows"
} else if cfg!(target_os = "macos") {
    "Macintosh"
} else {
    "Linux"
};

const WATCHED: [&str; 5] = ["/api/orgs", "/api/projects", "/api/clients", "/api/items", "/api/changes"];

const MAX_BODY: u64 = 64 * 1024 * 1024;

#[derive(Default)]
pub(crate) struct Guard {
    pub closed: bool,
    pub version: u32,
}

#[derive(Default)]
pub(crate) struct Link {
    pub known: Mutex<Option<Known>>,
    pub prepared: Option<Prepared>,
    pub down: AtomicBool,
    pub changed: AtomicBool,
    pub opened: Mutex<Option<Arc<Contents>>>,
    pub guard: Mutex<Guard>,
    pub syncing: Mutex<()>,
}

pub struct Session {
    pub(crate) agent: Agent,
    pub(crate) base: String,
    pub(crate) token: Zeroizing<String>,
    pub(crate) user_id: String,
    pub(crate) private: PrivateKey,
    pub(crate) user_key: Key,
    pub(crate) keys: Keys,
    pub(crate) protected_private: String,
    pub(crate) link: Link,
    pub locale: Option<String>,
    pub theme: Option<String>,
    pub photo: Option<i64>,
}

pub fn page(path: &str) -> String {
    server() + path
}

pub fn server() -> String {
    let test = if cfg!(any(test, feature = "bench")) { std::env::var("PASSTUCK_SERVER_URL").ok() } else { None };
    test.and_then(|v| url::Url::parse(&v).ok()).map_or_else(|| DEFAULT_SERVER.into(), |u| u.origin().ascii_serialization())
}

pub(crate) fn agent() -> Agent {
    let tls = TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build();
    Agent::config_builder()
        .tls_config(tls)
        .http_status_as_error(false)
        .max_redirects(0)
        .user_agent(format!("PasstuckNative/{} ({SYSTEM})", env!("CARGO_PKG_VERSION")))
        .timeout_global(Some(Duration::from_secs(30)))
        .build()
        .into()
}

pub(crate) fn read<T: DeserializeOwned>(reply: std::result::Result<ureq::http::Response<ureq::Body>, ureq::Error>) -> Result<T> {
    let mut reply = reply.map_err(|_| Failure::Network)?;
    let status = reply.status().as_u16();
    let body = reply.body_mut().with_config().limit(MAX_BODY);
    if !(200..300).contains(&status) {
        let value: Value = body.read_json().unwrap_or_default();
        return Err(Failure::Code(status, value["error"].as_str().unwrap_or("error").into()));
    }
    body.read_json().map_err(|_| Failure::Network)
}

impl Session {
    pub(crate) fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T> {
        if self.is_copy() {
            return Err(Failure::Network);
        }
        let reply = self.agent.get(format!("{}{path}", self.base)).header("authorization", format!("Bearer {}", *self.token)).call();
        if reply.is_err() {
            self.lost();
        }
        read(reply)
    }

    pub(crate) fn send(&self, method: &str, path: &str, body: Value) -> Result<Value> {
        if self.is_copy() {
            return Err(Failure::Network);
        }
        let request = ureq::http::Request::builder()
            .method(method)
            .uri(format!("{}{path}", self.base))
            .header("authorization", format!("Bearer {}", *self.token))
            .header("content-type", "application/json")
            .body(body.to_string())
            .map_err(|_| Failure::Network)?;
        let reply = self.agent.run(request);
        if reply.is_err() {
            self.lost();
        }
        let value = read(reply)?;
        if WATCHED.iter().any(|p| path.starts_with(p)) && !path.contains("/offline") && !path.ends_with("/events") {
            self.link.changed.store(true, Relaxed);
        }
        Ok(value)
    }
}
