use super::*;

const NOW: &str = "2026-12-25T10:00:00.000Z";

fn read(name: &str, text: &str) -> Imported {
    import_file(name, text.as_bytes(), None, NOW).ok().unwrap()
}

fn code(name: &str, bytes: &[u8], password: Option<&str>) -> &'static str {
    import_file(name, bytes, password, NOW).err().unwrap().code()
}

fn zipped(files: &[(&str, &str)]) -> Vec<u8> {
    let (mut out, mut central) = (Vec::new(), Vec::new());
    for (name, text) in files {
        let data = miniz_oxide::deflate::compress_to_vec(text.as_bytes(), 6);
        let start = out.len() as u32;
        let sizes = [data.len() as u32, text.len() as u32].map(u32::to_le_bytes).concat();
        out.extend(b"PK\x03\x04\x14\0\0\0\x08\0\0\0\0\0\0\0\0\0");
        out.extend(&sizes);
        out.extend((name.len() as u32).to_le_bytes());
        out.extend(name.bytes().chain(data));
        central.extend(b"PK\x01\x02\0\0\x14\0\0\0\x08\0\0\0\0\0\0\0\0\0");
        central.extend(&sizes);
        central.extend((name.len() as u32).to_le_bytes());
        central.extend([0; 10]);
        central.extend(start.to_le_bytes());
        central.extend(name.bytes());
    }
    let (count, at, size) = (files.len() as u16, out.len() as u32, central.len() as u32);
    out.extend(central);
    out.extend(b"PK\x05\x06\0\0\0\0");
    out.extend([count, count].map(u16::to_le_bytes).concat());
    out.extend([size, at].map(u32::to_le_bytes).concat());
    out.extend([0; 2]);
    out
}

#[test]
fn splits_csv() {
    assert_eq!(csv::parse("\u{feff}a,b\n\"x, y\",\"line1\nline2\"\n"), [["a", "b"], ["x, y", "line1\nline2"]]);
    assert_eq!(csv::parse("a;b\r\n\"q\"\"t\";2"), [["a", "b"], ["q\"t", "2"]]);
}

#[test]
fn reads_every_csv_kind() {
    let cases = [
        ("bitwarden", "folder,favorite,type,name,notes,fields,reprompt,login_uri,login_username,login_password,login_totp\nWork,1,login,GitHub,my note,pin: 1234,0,https://github.com,max,s3cret,", "GitHub", "max"),
        ("1password", "Title,Url,Username,Password,OTPAuth,Favorite,Archived,Tags,Notes\nSlack,https://slack.com,me,pw,,false,false,,team chat", "Slack", "me"),
        ("lastpass", "url,username,password,totp,extra,name,grouping,fav\nhttps://x.com,u,p,,,X,Social\\Main,0", "X", "u"),
        ("chrome", "name,url,username,password,note\nfacebook.com,https://facebook.com/,me,pw,", "facebook.com", "me"),
        ("firefox", "url,username,password,httpRealm,formActionOrigin\nhttps://www.olx.ua,me,pw,,https://www.olx.ua", "olx.ua", "me"),
        ("proton", "type,name,url,email,username,password,note,totp,createTime,modifyTime,vault\nlogin,Proton,https://proton.me,me@proton.me,,pw,,,1,1,Personal", "Proton", "me@proton.me"),
        ("keepass", "Group,Title,Username,Password,URL,Notes,TOTP\nRoot/Servers,VPS,root,pw,ssh://1.2.3.4,,", "VPS", "root"),
        ("dashlane", "username,username2,username3,title,password,note,url,category,otpSecret\nme,alt,,Amazon,pw,,https://amazon.com,Shopping,", "Amazon", "me"),
        ("csv", "Service;Login;Password;URL;PIN\nBank;me;pw;bank.com;9999", "bank.com", "me"),
    ];
    for (source, text, name, user) in cases {
        let found = read("export.csv", text);
        assert_eq!((found.source, found.items[0].name.as_str(), found.items[0].fields["username"].as_str()), (source, name, user));
    }
    assert_eq!(read("a.csv", cases[2].1).items[0].folder.as_deref(), Some("Social/Main"));
    assert_eq!(read("a.csv", cases[7].1).items[0].notes, "username2: alt");
    assert_eq!(read("a.csv", cases[8].1).items[0].notes, "Service: Bank\nPIN: 9999");
}

#[test]
fn reads_bitwarden_json() {
    let data = json!({ "encrypted": false, "folders": [{ "id": "f1", "name": "Clients" }], "items": [
        { "type": 1, "name": "Hetzner", "folderId": "f1", "notes": null, "login": { "username": "admin", "password": "pw", "uris": [{ "uri": "https://hetzner.com" }, { "uri": "https://robot.hetzner.com" }] }, "fields": [{ "name": "customer", "value": "K123" }] },
        { "type": 3, "name": "Visa", "card": { "cardholderName": "Max", "number": "4111111111111111", "code": "123", "expMonth": "7", "expYear": "2029" } },
        { "type": 5, "name": "Server key", "sshKey": { "privateKey": "KEY", "publicKey": "ssh-ed25519 AAA" } },
    ] });
    let found = read("export.json", &data.to_string());
    assert_eq!(found.items[0].folder.as_deref(), Some("Clients"));
    assert_eq!(found.items[0].notes, "url: https://robot.hetzner.com\ncustomer: K123");
    let card = &found.items[1].fields;
    assert_eq!((card["cardNumber"].as_str(), card["expiry"].as_str(), card["cvv"].as_str()), ("4111 1111 1111 1111", "07/29", "123"));
    let ready = found.items[1].ready();
    assert_eq!(ready.meta.card.unwrap().last4, "1111");
    assert!(!ready.meta.fields.contains_key("cardNumber") && ready.secret.fields.contains_key("cardNumber"));
    assert_eq!(found.items[2].kind, "ssh");
}

#[test]
fn reads_archives() {
    let one = json!({ "accounts": [{ "vaults": [{ "attrs": { "name": "Private" }, "items": [
        { "categoryUuid": "001", "overview": { "title": "Google", "url": "https://accounts.google.com" }, "details": {
            "loginFields": [{ "designation": "username", "value": "me" }, { "designation": "password", "value": "gpw" }],
            "sections": [{ "fields": [{ "title": "one-time password", "value": { "totp": "JBSWY3DP" } }, { "title": "recovery", "value": { "concealed": "R-1" } }] }] } },
        { "state": "archived", "categoryUuid": "001", "overview": { "title": "Old" } },
    ] }] }] });
    let found = import_file("x.1pux", &zipped(&[("export.attributes", "{}"), ("export.data", &one.to_string())]), None, NOW).ok().unwrap();
    assert_eq!((found.source, found.items.len(), found.skipped), ("1password", 1, 1));
    assert_eq!((found.items[0].fields["totp"].as_str(), found.items[0].notes.as_str()), ("JBSWY3DP", "recovery: R-1"));
    let proton = json!({ "vaults": { "v": { "name": "Work", "items": [{ "state": 1, "data": { "type": "login", "metadata": { "name": "Jira" }, "content": { "itemEmail": "a@b.c", "itemUsername": "ab", "password": "pw", "urls": ["https://jira.com"] } } }] } } });
    let found = import_file("p.zip", &zipped(&[("Proton Pass/data.json", &proton.to_string())]), None, NOW).ok().unwrap();
    assert_eq!((found.source, found.items[0].notes.as_str()), ("proton", "email: a@b.c"));
}

#[test]
fn opens_own_exports_only_with_the_password() {
    let passkey =
        json!({ "id": "abc", "rpId": "x.com", "userName": "u", "displayName": "U", "createdAt": NOW, "userHandle": "", "privateKey": "K" });
    let mut broken = passkey.clone();
    broken["id"] = json!("a/b");
    let plain = json!({ "format": "passtuck", "version": 1, "items": [{ "type": "login", "name": "A", "fields": { "password": "p" }, "notes": "", "folder": "G / F", "favorite": true, "tags": ["x"], "passkeys": [passkey, broken] }, { "type": "alien", "name": "B" }] });
    let sealed = serde_json::to_vec(&crate::crypto::seal_export(plain.to_string().as_bytes(), "file password").unwrap()).unwrap();
    assert_eq!(code("a.json", &sealed, None), "password_required");
    assert_eq!(code("a.json", &sealed, Some("wrong")), "bad_password");
    let found = import_file("a.json", &sealed, Some("file password"), NOW).ok().unwrap();
    assert_eq!((found.items.len(), found.skipped, found.items[0].favorite), (1, 1, true));
    let ready = found.items[0].ready();
    assert_eq!((ready.meta.passkeys.len(), ready.secret.passkeys.len()), (1, 1));
    assert!(ready.meta.passkey_tag.is_some() && ready.meta.passkeys[0].get("privateKey").is_none());
}

#[test]
fn refuses_what_it_cannot_read() {
    assert_eq!(code("a.csv", b"a,b\n1,2", None), "unknown_format");
    assert_eq!(code("a.csv", b"", None), "empty");
    assert_eq!(code("a.json", b"{", None), "bad_file");
    assert_eq!(code("a.json", br#"{"encrypted":true,"data":"x"}"#, None), "encrypted_export");
    let archive = zipped(&[("data.json", "{\"items\":[]}")]);
    assert_eq!(code("a.zip", &archive, None), "empty");
    for end in 0..archive.len() {
        assert!(import_file("a.zip", &archive[..end], None, NOW).is_err());
        let mut torn = archive.clone();
        torn[end] ^= 0xff;
        let _ = import_file("a.zip", &torn, None, NOW);
    }
}
