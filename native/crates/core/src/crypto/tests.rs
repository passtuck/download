use super::kdf::MIN_MEMORY;
use super::*;
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use serde_json::Value;

fn vectors() -> Value {
    serde_json::from_str(include_str!("../../tests/fixtures/vectors.json")).unwrap()
}

fn text<'a>(v: &'a Value, path: &str) -> &'a str {
    v.pointer(path).and_then(Value::as_str).unwrap()
}

fn user(v: &Value) -> (Login, Key) {
    let kdf: Kdf = serde_json::from_value(v["account"]["kdf"].clone()).unwrap();
    let login = derive_login(text(v, "/password"), text(v, "/account/salt"), &kdf, None).unwrap();
    let key = unlock_user_key(&login.enc_key, text(v, "/account/protectedKey")).unwrap();
    (login, key)
}

#[test]
fn hands_a_key_to_another_person() {
    let v = vectors();
    let (_, user_key) = user(&v);
    let private = unlock_private_key(&user_key, text(&v, "/account/protectedPrivateKey")).unwrap();
    let public = text(&v, "/account/publicKey");
    let key = new_key();
    let wrapped = wrap_key_for(&PublicKey::parse(public).unwrap(), &key, "org-key|o|u").unwrap();
    assert_eq!(wrapped.starts_with("s2."), public.starts_with("h1."));
    assert!(unwrap_shared_key(&private, &wrapped, "org-key|o|u").unwrap() == key);
    assert!(unwrap_shared_key(&private, &wrapped, "org-key|o|other").is_err());
    if let Some(rest) = public.strip_prefix("h1.") {
        let old = rest.split('.').next().unwrap();
        assert!(wrap_key_for(&PublicKey::parse(old).unwrap(), &key, "x").unwrap().starts_with("s1."));
    }
    for bad in ["", "h1.", "h1.AA==.AA==", "h2.x.y", "h1.a.b.c"] {
        assert!(PublicKey::parse(bad).is_err(), "{bad}");
    }
}

#[test]
fn opens_a_web_account_down_to_the_secret() {
    let v = vectors();
    let (login, user_key) = user(&v);
    assert_eq!(login.auth_hash, text(&v, "/account/authHash"));
    let private = unlock_private_key(&user_key, text(&v, "/account/protectedPrivateKey")).unwrap();
    let org = unwrap_shared_key(&private, text(&v, "/org/orgKey"), "org-key|o1|u1").unwrap();
    let project_id = text(&v, "/project/id");
    let name: Value = decrypt_json(&org, text(&v, "/project/data"), &format!("project|{project_id}")).unwrap();
    assert_eq!(name["name"], "Big folder");
    let project = unwrap_shared_key(&private, text(&v, "/project/myKey"), &format!("project-key|{project_id}|u1")).unwrap();
    let id = text(&v, "/item/id");
    let meta: Value = decrypt_json(&project, text(&v, "/item/meta"), &format!("item-meta|{id}")).unwrap();
    assert_eq!(meta["name"], "Service 0");
    let secret: Value = decrypt_json(&project, text(&v, "/secret"), &format!("item-secret|{id}")).unwrap();
    assert_eq!(secret["fields"]["password"], "Пароль-0!");
}

#[test]
fn wraps_a_key_for_its_owner() {
    let v = vectors();
    let private = unlock_private_key(&user(&v).1, text(&v, "/account/protectedPrivateKey")).unwrap();
    let key = new_key();
    let wrapped = wrap_shared_key(&private, &key, "project-key|p|u1").unwrap();
    assert_eq!(*unwrap_shared_key(&private, &wrapped, "project-key|p|u1").unwrap(), *key);
    assert!(unwrap_shared_key(&private, &wrapped, "project-key|p|u2").is_err());
    assert!(wrapped.starts_with(if private.pq.is_some() { "s2." } else { "s1." }));
}

#[test]
fn supports_the_secret_key_and_unicode_passwords() {
    let v = vectors();
    let kdf = Kdf { alg: "argon2id".into(), memory_ki_b: MIN_MEMORY, iterations: 2, parallelism: 1 };
    let key = text(&v, "/secretKey/key");
    let login = derive_login(text(&v, "/secretKey/password"), text(&v, "/account/salt"), &kdf, Some(key)).unwrap();
    assert_eq!(login.auth_hash, text(&v, "/secretKey/authHash"));
    assert_eq!(&decrypt(&login.enc_key, text(&v, "/secretKey/probe"), "probe").unwrap()[..], b"probe");
    assert_eq!(secret_key_id(key).unwrap(), text(&v, "/secretKey/id"));
    assert_eq!(secret_key_id(&key.to_lowercase().replace('-', " ")).unwrap(), text(&v, "/secretKey/id"));
    assert!(secret_key_id("SK-AAAA").is_none());
}

#[test]
fn opens_keys_made_before_the_post_quantum_upgrade() {
    let v = vectors();
    let (_, user_key) = user(&v);
    let old = unlock_private_key(&user_key, text(&v, "/old/protectedPrivateKey")).unwrap();
    assert_eq!(STANDARD.encode(&unseal(&old, text(&v, "/old/sealed"), "old").unwrap()[..]), text(&v, "/old/expected"));
    assert_eq!(unseal(&old, text(&v, "/org/orgKey"), "org-key|o1|u1").unwrap_err(), Error::Format);
}

#[test]
fn encrypts_with_a_fresh_nonce_and_bound_context() {
    let key = [7u8; 32];
    let value = serde_json::json!({ "name": "Пароль" });
    let (a, b) = (encrypt_json(&key, &value, "x|1").unwrap(), encrypt_json(&key, &value, "x|1").unwrap());
    assert_ne!(a, b);
    assert_eq!(decrypt_json::<serde_json::Value>(&key, &a, "x|1").unwrap(), value);
    assert!(decrypt_json::<serde_json::Value>(&key, &a, "x|2").is_err());
}

#[test]
fn rejects_tampering_and_weak_parameters() {
    let v = vectors();
    let (login, user_key) = user(&v);
    let private = unlock_private_key(&user_key, text(&v, "/account/protectedPrivateKey")).unwrap();
    assert_eq!(unseal(&private, text(&v, "/org/orgKey"), "org-key|o1|u2").unwrap_err(), Error::Decrypt);
    assert_eq!(decrypt(&login.enc_key, text(&v, "/account/protectedKey"), "user/key/v2").unwrap_err(), Error::Decrypt);
    assert_eq!(decrypt(&login.enc_key, "v1.a.b.c", "").unwrap_err(), Error::Format);
    let weak = Kdf { alg: "argon2id".into(), memory_ki_b: 1024, iterations: 2, parallelism: 1 };
    assert!(matches!(derive_login("x", "AAAA", &weak, None), Err(Error::WeakKdf)));
}

#[test]
fn changes_the_password_but_not_the_key() {
    let v = vectors();
    let (login, key) = user(&v);
    let change = change_password(login.auth_hash.clone(), &key, "нове довге гасло 42", None).unwrap();
    let next = derive_login("нове довге гасло 42", &change.salt, &change.kdf, None).unwrap();
    assert_eq!((change.auth_hash, change.new_auth_hash), (login.auth_hash, next.auth_hash));
    assert_eq!(unlock_user_key(&next.enc_key, &change.protected_key).unwrap(), key);
}

#[test]
fn opens_the_vault_with_a_new_recovery_key() {
    let (_, key) = user(&vectors());
    let kit = create_recovery(&key).unwrap();
    assert_eq!(kit.code.len(), 39);
    assert_eq!(open_recovery(&kit.code.to_lowercase(), &kit.key).unwrap(), key);
    assert_eq!(recovery_auth(&kit.code.to_lowercase()).unwrap(), kit.auth);
    assert!(recovery_auth("ABCD-EFGH").is_err());
    assert!(open_recovery(&create_recovery(&key).unwrap().code, &kit.key).is_err());
}

#[test]
fn keeps_a_secret_key_for_other_devices() {
    let (user_key, other) = (new_key(), new_key());
    let key = new_secret_key();
    assert_eq!(key.len(), 42);
    assert!(key.starts_with("SK-"));
    assert_ne!(*key, *new_secret_key());
    assert_eq!(*normalize_secret_key(&key.to_lowercase().replace('-', " ")).unwrap(), *key);
    let wrapped = wrap_secret_key(&user_key, &key).unwrap();
    assert_eq!(*unwrap_secret_key(&user_key, &wrapped).unwrap(), *key);
    assert!(unwrap_secret_key(&other, &wrapped).is_err());
    assert!(wrap_secret_key(&user_key, "SK-1234").is_err());
}

#[test]
fn seals_an_export_with_its_own_password() {
    let file = seal_export("тест".as_bytes(), "file password").unwrap();
    assert_eq!(open_export(&file, "file password").unwrap().as_slice(), "тест".as_bytes());
    assert!(open_export(&file, "other password").is_err());
}

#[test]
fn device_unlock_is_bound_to_the_secret_and_the_user() {
    let secret = STANDARD.encode([7u8; 32]);
    let key = new_key();
    let sealed = seal_user_key(&secret, "u1", &key).unwrap();
    assert_eq!(unseal_user_key(&secret, "u1", &sealed).unwrap(), key);
    assert!(unseal_user_key(&secret, "u2", &sealed).is_err());
    assert!(unseal_user_key(&STANDARD.encode([8u8; 32]), "u1", &sealed).is_err());
    assert!(seal_user_key(&STANDARD.encode([7u8; 16]), "u1", &key).is_err());
}

#[test]
fn opens_only_its_own_request() {
    let folder = new_key();
    let (public, protected) = new_request_key(&folder, "r1").unwrap();
    assert!(public.starts_with("h1."));
    let sealed = wrap_key_for(&PublicKey::parse(&public).unwrap(), &Key::new([9; 32]), "request|r1").unwrap();
    assert_eq!(open_submission(&folder, "r1", &protected, &sealed).unwrap()[..], [9; 32]);
    assert!(open_submission(&folder, "r2", &protected, &sealed).is_err());
    assert!(open_submission(&new_key(), "r1", &protected, &sealed).is_err());
}
