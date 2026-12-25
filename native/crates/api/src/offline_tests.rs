use super::*;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::OnceLock;

const PASSWORD: &str = "correct horse battery";

struct Memory {
    slots: Mutex<HashMap<(String, String), String>>,
    on: bool,
}

impl KeyStore for Memory {
    fn read(&self, slot: Slot, name: &str) -> Option<Zeroizing<String>> {
        hold(&self.slots).get(&(format!("{slot:?}"), name.into())).cloned().map(Zeroizing::new)
    }

    fn write(&self, slot: Slot, name: &str, value: Option<&str>) -> bool {
        let key = (format!("{slot:?}"), name.to_string());
        match value {
            Some(value) => hold(&self.slots).insert(key, value.into()),
            None => hold(&self.slots).remove(&key),
        };
        true
    }

    fn offline(&self) -> bool {
        self.on
    }
}

fn memory(on: bool) -> Arc<Memory> {
    Arc::new(Memory { slots: Mutex::default(), on })
}

fn vectors() -> &'static Value {
    static ALL: OnceLock<Value> = OnceLock::new();
    ALL.get_or_init(|| serde_json::from_str(include_str!("../../core/tests/fixtures/vectors.json")).unwrap())
}

struct Account {
    key: Key,
    head: Head,
}

fn account(email: &str, secret_key: Option<&str>) -> Account {
    let account = &vectors()["account"];
    let text = |name: &str| account[name].as_str().unwrap();
    let kdf: Kdf = serde_json::from_value(account["kdf"].clone()).unwrap();
    let login = crypto::derive_login(vectors()["password"].as_str().unwrap(), text("salt"), &kdf, None).unwrap();
    let key = crypto::unlock_user_key(&login.enc_key, text("protectedKey")).unwrap();
    let change = crypto::change_password(String::new(), &key, PASSWORD, secret_key).unwrap();
    let known = Known {
        salt: change.salt,
        kdf: change.kdf,
        protected_key: change.protected_key,
        secret_key_id: secret_key.and_then(crypto::secret_key_id),
    };
    let head = Head {
        user_id: format!("user-{email}"),
        known,
        protected_private_key: text("protectedPrivateKey").into(),
        locale: Some("uk".into()),
        saved_at: Utc::now().timestamp_millis(),
    };
    Account { key, head }
}

fn contents() -> Contents {
    let item = ItemCopy {
        org: "o1".into(),
        folder: "f1".into(),
        meta: "meta".into(),
        secret: "secret".into(),
        rotate_after: None,
        created_at: "2026-12-01T00:00:00.000Z".into(),
        updated_at: "2026-12-02T00:00:00.000Z".into(),
    };
    let tree = json!({ "clients": [], "projects": [{ "id": "f1", "myKey": "k" }, { "id": "f2", "myKey": null }] });
    Contents {
        orgs: json!([]),
        teams: [("o1".to_string(), TeamCopy { tree, favorites: json!(["i1"]) })].into(),
        items: [("i1".to_string(), item)].into(),
    }
}

fn put(store: &Memory, email: &str, account: &Account, contents: &Contents) {
    let data = crypto::encrypt_json(&account.key, contents, &copy_aad(&account.head.user_id)).unwrap();
    assert!((Copy { head: account.head.clone(), data }).save(store, email));
}

fn credentials(email: &str, password: &str, secret_key: &str) -> Credentials {
    Credentials {
        email: email.into(),
        password: Zeroizing::new(password.into()),
        secret_key: Zeroizing::new(secret_key.into()),
        code: String::new(),
        without_key: false,
    }
}

fn code<T>(result: Result<T>) -> String {
    match result {
        Err(Failure::Code(_, code)) => code,
        Err(e) => format!("{e:?}"),
        Ok(_) => "ok".into(),
    }
}

fn try_open(store: &Arc<Memory>, c: &Credentials) -> Result<Option<Session>> {
    let store: Arc<dyn KeyStore> = store.clone();
    open_copy(c, &store)
}

fn row(id: &str, folder: &str, at: &str, full: bool) -> Row {
    let part = |name: &str| full.then(|| format!("new-{name}"));
    Row {
        id: id.into(),
        project_id: folder.into(),
        meta: part("meta"),
        secret: part("secret"),
        rotate_after: None,
        created_at: at.into(),
        updated_at: at.into(),
    }
}

#[test]
fn opens_only_with_the_right_password_and_within_a_month() {
    let (store, email) = (memory(true), "a@x.io");
    let mut account = account(email, None);
    assert!(try_open(&store, &credentials(email, PASSWORD, "")).unwrap().is_none());
    put(&store, email, &account, &contents());
    assert!(has_copy(&*store, email));
    assert_eq!(code(try_open(&store, &credentials(email, "wrong password", ""))), "invalid_credentials");
    let session = try_open(&store, &credentials(" A@x.io ", PASSWORD, "")).unwrap().unwrap();
    assert!(session.is_copy() && session.offline() && session.token.is_empty());
    assert_eq!(session.locale.as_deref(), Some("uk"));
    account.head.saved_at -= MAX_AGE + 1000;
    put(&store, email, &account, &contents());
    assert!(!has_copy(&*store, email));
    assert_eq!(code(try_open(&store, &credentials(email, PASSWORD, ""))), "offline_expired");
    assert!(store.read(Slot::Copy, email).is_none());
}

#[test]
fn asks_for_the_secret_key_and_never_stores_a_typed_one() {
    let (store, email) = (memory(true), "b@x.io");
    let key = crypto::new_secret_key();
    put(&store, email, &account(email, Some(&key)), &contents());
    assert!(matches!(try_open(&store, &credentials(email, PASSWORD, "")), Err(Failure::NeedSecretKey)));
    let other = crypto::new_secret_key();
    assert!(matches!(try_open(&store, &credentials(email, PASSWORD, &other)), Err(Failure::WrongSecretKey)));
    assert_eq!(code(try_open(&store, &credentials(email, "wrong password", &key))), "invalid_credentials");
    assert!(try_open(&store, &credentials(email, PASSWORD, &key)).unwrap().is_some());
    assert!(store.read(Slot::Current, email).is_none());
}

#[test]
fn a_switched_off_copy_is_never_opened() {
    let (store, email) = (memory(false), "c@x.io");
    put(&store, email, &account(email, None), &contents());
    assert!(!has_copy(&*store, email));
    assert!(try_open(&store, &credentials(email, PASSWORD, "")).unwrap().is_none());
}

#[test]
fn a_copy_of_another_person_is_unreadable() {
    let (store, email) = (memory(true), "d@x.io");
    let mut account = account(email, None);
    let data = crypto::encrypt_json(&account.key, &contents(), &copy_aad(&account.head.user_id)).unwrap();
    account.head.user_id = "someone-else".into();
    assert!((Copy { head: account.head, data }).save(&*store, email));
    let session = try_open(&store, &credentials(email, PASSWORD, "")).unwrap().unwrap();
    assert!(session.opened().is_none());
}

#[test]
fn views_are_logged_sealed_and_bounded() {
    let (store, email) = (memory(true), "e@x.io");
    let account = account(email, None);
    put(&store, email, &account, &contents());
    let session = try_open(&store, &credentials(email, PASSWORD, "")).unwrap().unwrap();
    session.note("i1", "reveal", Some("copy"), Some("password"));
    session.event("i1", "open", "url");
    session.event("unknown", "copy", "login");
    let sealed = store.read(Slot::Log, &session.user_id).unwrap();
    assert!(!["itemId", "reveal", "password"].iter().any(|word| sealed.contains(word)));
    let events = session.viewed();
    assert_eq!(
        events.iter().map(|e| (e.kind.as_str(), e.action.as_deref())).collect::<Vec<_>>(),
        [("reveal", Some("copy")), ("open", None)]
    );
    let sent = serde_json::to_value(Viewed { org: String::new(), ..events[1].clone() }).unwrap();
    assert_eq!(sent.as_object().unwrap().keys().collect::<Vec<_>>(), ["itemId", "type", "field", "at"]);
    session.save_log(&vec![events[0].clone(); MAX_EVENTS]);
    session.event("i1", "copy", "login");
    let events = session.viewed();
    assert_eq!((events.len(), events.last().unwrap().kind.as_str()), (MAX_EVENTS, "copy"));
}

#[test]
fn unchanged_rows_keep_their_saved_secret() {
    let known = contents();
    let same = "2026-12-02T00:00:00.000Z";
    assert!(known.covers(&[row("i1", "f1", same, false), row("i2", "f1", "2026-12-03T00:00:00.000Z", true)]));
    assert!(!known.covers(&[row("i1", "f1", "2026-12-03T00:00:00.000Z", false)]));
    assert!(!known.covers(&[row("i9", "f1", same, false)]));
    let team = || TeamCopy { tree: known.teams["o1"].tree.clone(), favorites: json!([]) };
    let mut next = Contents::default();
    next.take("o1", team(), vec![row("i1", "f1", same, false), row("i2", "f1", same, true), row("i3", "f2", same, true)], &known);
    assert_eq!(next.items.keys().collect::<Vec<_>>(), ["i1", "i2"]);
    assert_eq!((next.items["i1"].secret.as_str(), next.items["i2"].secret.as_str()), ("secret", "new-secret"));
    assert_eq!(next.list("f1").unwrap().len(), 2);
    assert!(next.list("f2").is_none() && next.list("f3").is_none());
}

type Answer = Box<dyn FnMut(&str, &str) -> (u16, Value) + Send>;

fn answers() -> &'static Mutex<HashMap<String, Answer>> {
    static ALL: OnceLock<Mutex<HashMap<String, Answer>>> = OnceLock::new();
    ALL.get_or_init(|| {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        std::env::set_var("PASSTUCK_SERVER_URL", format!("http://{}", listener.local_addr().unwrap()));
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                std::thread::spawn(move || {
                    let mut bytes = Vec::new();
                    let mut part = [0; 4096];
                    let (path, token, body) = loop {
                        let n = stream.read(&mut part).unwrap_or(0);
                        bytes.extend_from_slice(&part[..n]);
                        let text = String::from_utf8_lossy(&bytes).into_owned();
                        let Some((head, body)) = text.split_once("\r\n\r\n") else {
                            if n == 0 {
                                return;
                            }
                            continue;
                        };
                        let value = |name: &str| {
                            head.lines()
                                .find_map(|l| l.split_once(": ").filter(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.to_string()))
                        };
                        let length: usize = value("content-length").and_then(|v| v.parse().ok()).unwrap_or(0);
                        if body.len() >= length {
                            let path = head.split(' ').nth(1).unwrap().to_string();
                            break (path, value("authorization").unwrap_or_default().replace("Bearer ", ""), body.to_string());
                        }
                    };
                    let (status, reply) = hold(answers()).get_mut(&token).map_or((401, json!({})), |f| f(&path, &body));
                    if status == 0 {
                        return;
                    }
                    let reply = reply.to_string();
                    let _ = write!(stream, "HTTP/1.1 {status} X\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{reply}", reply.len());
                });
            }
        });
        Mutex::default()
    })
}

fn online(store: &Arc<Memory>, email: &str, account: &Account, answer: Answer) -> Session {
    hold(answers()).insert(email.into(), answer);
    Session {
        agent: agent(),
        base: server(),
        token: Zeroizing::new(email.into()),
        user_id: account.head.user_id.clone(),
        private: crypto::unlock_private_key(&account.key, &account.head.protected_private_key).unwrap(),
        user_key: account.key.clone(),
        keys: Keys::stored(email.into(), store.clone()),
        protected_private: account.head.protected_private_key.clone(),
        link: Link { known: Mutex::new(Some(account.head.known.clone())), ..Link::default() },
        locale: None,
        theme: None,
        photo: None,
    }
}

fn team_answers(salt: String, seen: Arc<Mutex<Vec<String>>>) -> Answer {
    Box::new(move |path, body| {
        hold(&seen).push(format!("{path} {body}").trim().to_string());
        match path {
            "/api/me/credentials" => (200, json!({ "salt": salt, "secretKeyId": null })),
            "/api/orgs" => (
                200,
                json!([{ "id": "o1", "status": "active", "orgKey": "k" }, { "id": "o2", "status": "active", "orgKey": "k", "twofaMissing": true }, { "id": "o3", "status": "active", "orgKey": "k" }]),
            ),
            "/api/orgs/o1/tree" => (200, json!({ "clients": [], "projects": [{ "id": "f1", "myKey": "k" }] })),
            "/api/orgs/o1/favorites" => (200, json!([])),
            "/api/orgs/o1/offline" => {
                let at = "2026-12-02T00:00:00.000Z";
                let mut item =
                    json!({ "id": "i1", "projectId": "f1", "rotateAfter": null, "createdAt": at, "updatedAt": at, "hasTotp": false });
                if !body.contains("since") {
                    (item["meta"], item["secret"]) = (json!("m"), json!("s"));
                }
                (200, json!({ "items": [item] }))
            }
            "/api/orgs/o1/offline/events" => (200, json!({ "ok": true })),
            _ => (404, json!({ "error": "not_found" })),
        }
    })
}

#[test]
fn a_sync_saves_what_the_server_gives_and_sends_the_log() {
    let (store, email, seen) = (memory(true), "sync@x.io", Arc::<Mutex<Vec<String>>>::default());
    let account = account(email, None);
    let _ = answers();
    let session = online(&store, email, &account, team_answers(account.head.known.salt.clone(), seen.clone()));
    session.sync().unwrap();
    let copy = Copy::load(&*store, email).unwrap();
    let saved: Contents = serde_json::from_slice(&copy.open(&account.key).unwrap()).unwrap();
    assert_eq!((saved.items["i1"].secret.as_str(), saved.teams.len()), ("s", 1));
    let cold = try_open(&store, &credentials(email, PASSWORD, "")).unwrap().unwrap();
    cold.event("i1", "copy", "login");
    hold(&seen).clear();
    session.sync().unwrap();
    let asked = hold(&seen).clone();
    assert!(asked[0].starts_with("/api/orgs/o1/offline/events") && asked[0].contains("\"type\":\"copy\"") && !asked[0].contains("\"org\""));
    assert_eq!(asked.iter().filter(|a| a.starts_with("/api/orgs/o1/offline {")).count(), 1);
    assert!(store.read(Slot::Log, &session.user_id).is_none());
    assert_eq!(Copy::load(&*store, email).unwrap().data, copy.data);
    assert!(!session.take_changed());
}

#[test]
fn a_copy_with_an_old_password_is_deleted() {
    let (store, email) = (memory(true), "salt@x.io");
    let account = account(email, None);
    let _ = answers();
    put(&store, email, &account, &contents());
    let session = online(&store, email, &account, team_answers("another".into(), Arc::default()));
    session.sync().unwrap();
    assert!(store.read(Slot::Copy, email).is_none());
}

#[test]
fn a_finished_session_or_a_new_password_stops_a_running_sync() {
    for close in [true, false] {
        let (store, email) = (memory(true), if close { "stop@x.io" } else { "change@x.io" });
        let account = account(email, None);
        let _ = answers();
        let wait = Arc::new(std::sync::Barrier::new(2));
        let (inner, mut plain) = (wait.clone(), team_answers(account.head.known.salt.clone(), Arc::default()));
        let answer: Answer = Box::new(move |path, body| {
            if path == "/api/orgs/o1/tree" {
                inner.wait();
                inner.wait();
            }
            plain(path, body)
        });
        let session = online(&store, email, &account, answer);
        std::thread::scope(|all| {
            let work = all.spawn(|| session.sync());
            wait.wait();
            if close {
                session.stop_copying();
            } else {
                session.forget_copy();
            }
            wait.wait();
            work.join().unwrap().unwrap();
        });
        assert!(store.read(Slot::Copy, email).is_none());
    }
}

#[test]
fn a_lost_connection_switches_to_the_copy_and_back() {
    let (store, email) = (memory(true), "lost@x.io");
    let account = account(email, None);
    let _ = answers();
    let up = Arc::new(Mutex::new(false));
    let state = up.clone();
    let answer: Answer = Box::new(move |_, _| if *hold(&state) { (200, json!([])) } else { (0, json!({})) });
    let session = online(&store, email, &account, answer);
    assert_eq!(code(session.vault(None)), "Network");
    assert!(!session.offline());
    put(&store, email, &account, &contents());
    assert_eq!(session.vault(None).unwrap().orgs.len(), 0);
    assert!(session.offline() && !session.is_copy());
    assert!(session.sync().is_ok() && session.offline());
    *hold(&up) = true;
    session.back_online();
    assert!(!session.offline() && hold(&session.link.opened).is_none());
    session.vault(None).unwrap();
    assert!(!session.offline());
}
