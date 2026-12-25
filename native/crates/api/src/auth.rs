use crate::client::{agent, read, server, Link, Session};
use crate::error::{Failure, Result};
use crate::keys::{matching, KeyStore, Keys, Slot};
use crate::offline::{drop_stale, open_copy, Known};
use passtuck_core::crypto::{self, Kdf, Login};
use serde::Deserialize;
use serde_json::json;
use std::sync::{Arc, Mutex};
use ureq::Agent;
use zeroize::Zeroizing;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Prelogin {
    pub salt: String,
    kdf: Kdf,
    secret_key_id: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LoginReply {
    token: String,
    user_id: String,
    protected_key: String,
    protected_private_key: String,
    locale: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Me {
    theme: Option<String>,
    #[serde(rename = "avatarVersion")]
    photo: Option<i64>,
}

pub struct Credentials {
    pub email: String,
    pub password: Zeroizing<String>,
    pub secret_key: Zeroizing<String>,
    pub code: String,
    pub without_key: bool,
}

pub(crate) struct Prepared {
    pub login: Login,
    pub salt: String,
    pub kdf: Kdf,
    pub secret_key: Option<Zeroizing<String>>,
    pub secret_key_id: Option<String>,
}

pub(crate) fn prelogin(agent: &Agent, base: &str, email: &str) -> Result<Prelogin> {
    read(agent.post(format!("{base}/api/auth/prelogin")).send_json(json!({ "email": email })))
}

pub(crate) fn resolve(id: Option<&str>, c: &Credentials, store: &dyn KeyStore, email: &str) -> Result<Option<Zeroizing<String>>> {
    match id {
        Some(id) => {
            let given = Some(c.secret_key.clone()).filter(|k| !k.trim().is_empty());
            let saved = [Slot::Current, Slot::Pending].into_iter().filter_map(|s| store.read(s, email));
            let Some(key) = matching(id, given.clone().into_iter().chain(saved)) else {
                let given = given.ok_or(Failure::NeedSecretKey)?;
                crypto::secret_key_id(&given).ok_or(crypto::Error::BadSecretKey)?;
                return Err(Failure::WrongSecretKey);
            };
            Ok(Some(key))
        }
        None if !c.without_key && store.read(Slot::Current, email).is_some() => Err(Failure::SecretKeyOff),
        None => Ok(None),
    }
}

pub(crate) fn complete(p: &Prepared, email: &str, code: &str, store: Arc<dyn KeyStore>) -> Result<Session> {
    let (agent, base) = (agent(), server());
    let mut body = json!({ "email": email, "authHash": p.login.auth_hash });
    if p.secret_key.is_some() {
        body["secretKeyId"] = json!(p.secret_key_id);
    }
    if !code.is_empty() {
        body["totp"] = json!(code);
    }
    let reply: LoginReply = read(agent.post(format!("{base}/api/auth/login")).send_json(body))?;
    let user_key = crypto::unlock_user_key(&p.login.enc_key, &reply.protected_key)?;
    let private = crypto::unlock_private_key(&user_key, &reply.protected_private_key)?;
    let known =
        Known { salt: p.salt.clone(), kdf: p.kdf.clone(), protected_key: reply.protected_key, secret_key_id: p.secret_key_id.clone() };
    let mut session = Session {
        agent,
        base,
        token: Zeroizing::new(reply.token),
        user_id: reply.user_id,
        private,
        user_key,
        keys: Keys::new(email.into(), store, p.secret_key.clone()),
        protected_private: reply.protected_private_key,
        link: Link { known: Mutex::new(Some(known)), ..Link::default() },
        locale: reply.locale,
        theme: None,
        photo: None,
    };
    session.load_profile();
    Ok(session)
}

pub fn sign_in(c: &Credentials, store: Arc<dyn KeyStore>) -> Result<Session> {
    let (agent, base) = (agent(), server());
    let email = c.email.trim().to_lowercase();
    let pre = prelogin(&agent, &base, &email)?;
    drop_stale(&*store, &email, &pre.salt);
    let secret_key = resolve(pre.secret_key_id.as_deref(), c, &*store, &email)?;
    let login = crypto::derive_login(&c.password, &pre.salt, &pre.kdf, secret_key.as_ref().map(|k| k.as_str()))?;
    let prepared = Prepared { login, salt: pre.salt, kdf: pre.kdf, secret_key, secret_key_id: pre.secret_key_id };
    complete(&prepared, &email, c.code.trim(), store)
}

pub fn open(c: &Credentials, store: Arc<dyn KeyStore>, down: bool) -> Result<Session> {
    if down {
        if let Some(session) = open_copy(c, &store)? {
            return Ok(session);
        }
    }
    match sign_in(c, store.clone()) {
        Err(e) if e.unreachable() => open_copy(c, &store)?.ok_or(e),
        result => result,
    }
}

impl Session {
    pub(crate) fn load_profile(&mut self) {
        let me = self.get::<Me>("/api/me").unwrap_or_default();
        (self.theme, self.photo) = (me.theme, me.photo);
    }

    pub fn sign_out(&self) {
        self.stop_copying();
        if self.is_copy() {
            return;
        }
        let _ = self
            .agent
            .post(format!("{}/api/auth/logout", self.base))
            .header("authorization", format!("Bearer {}", *self.token))
            .send_json(json!({}));
    }
}
