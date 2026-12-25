use super::{collect, joined, list, or, text, ImportError, Imported, ImportedItem, Raw, Result};
use crate::vault::card::{detect_brand, group_digits};
use serde_json::Value;

pub fn import(data: &Value) -> Result<Imported> {
    match () {
        _ if data.get("accounts").is_some() => one_password(data),
        _ if data.get("vaults").is_some() => proton(data),
        _ if data.get("items").is_some() || data.get("encrypted").is_some() => bitwarden(data),
        _ => Err(ImportError::UnknownFormat),
    }
}

fn labelled(name: &str, value: &str) -> String {
    if value.is_empty() {
        String::new()
    } else {
        format!("{name}: {value}")
    }
}

fn card_number(number: &str) -> String {
    let digits: String = number.chars().filter(char::is_ascii_digit).take(19).collect();
    group_digits(&digits, detect_brand(&digits))
}

fn expiry(month: &Value, year: &Value) -> String {
    let digits = |v: &Value| {
        let text = v.as_str().map_or_else(|| v.as_u64().map(|n| n.to_string()).unwrap_or_default(), String::from);
        text.chars().filter(char::is_ascii_digit).collect::<String>()
    };
    let (month, year) = (digits(month), digits(year));
    if month.is_empty() || year.is_empty() {
        return String::new();
    }
    format!("{:0>2}/{}", &month[..month.len().min(2)], &year[year.len().saturating_sub(2)..])
}

fn built(kind: &str, name: String, fields: &[(&str, String)], notes: String, folder: Option<String>) -> Option<ImportedItem> {
    let mut item = ImportedItem { kind: kind.into(), name, notes, folder: folder.filter(|f| !f.is_empty()), ..ImportedItem::default() };
    item.fields.extend(fields.iter().filter(|(_, v)| !v.is_empty()).map(|(k, v)| (k.to_string(), v.clone())));
    Some(item)
}

fn bitwarden(data: &Value) -> Result<Imported> {
    if data["encrypted"] == true {
        return Err(ImportError::EncryptedExport);
    }
    let items = data["items"].as_array().ok_or(ImportError::UnknownFormat)?;
    let named = |all: &str, id: &Value| {
        let id = id.as_str()?;
        list(&data[all]).iter().find(|f| f["id"] == id).map(|f| text(&f["name"])).filter(|n| !n.is_empty())
    };
    let read = |it: &Value| {
        let folder = named("folders", &it["folderId"]).or_else(|| named("collections", &it["collectionIds"][0]));
        let extra: Vec<String> = list(&it["fields"]).iter().map(|f| labelled(&text(&f["name"]), &text(&f["value"]))).collect();
        let (name, notes) = (text(&it["name"]), text(&it["notes"]));
        let kind = it["type"].as_u64().unwrap_or_default();
        let lines = |details: Vec<String>, between: &str| joined([notes.clone()].into_iter().chain(details).chain(extra.clone()), between);
        match kind {
            5 if it["sshKey"].is_object() => {
                let public = labelled("public key", &text(&it["sshKey"]["publicKey"]));
                built("ssh", or(name, "SSH"), &[("privateKey", text(&it["sshKey"]["privateKey"]))], lines(vec![public], "\n\n"), folder)
            }
            3 if it["card"].is_object() => {
                let c = &it["card"];
                let fields = [
                    ("cardholder", text(&c["cardholderName"])),
                    ("cardNumber", card_number(&text(&c["number"]))),
                    ("expiry", expiry(&c["expMonth"], &c["expYear"])),
                    ("cvv", text(&c["code"])),
                ];
                built("card", or(name, "Card"), &fields, lines(Vec::new(), "\n"), folder)
            }
            3 | 4 => {
                let details = it["identity"].as_object().filter(|_| kind == 4).into_iter().flatten();
                let details = details.map(|(k, v)| labelled(k, &text(v))).collect();
                built("note", or(name, "Note"), &[], lines(details, "\n"), folder)
            }
            _ => {
                let login = &it["login"];
                let uris: Vec<String> = list(&login["uris"]).iter().map(|u| text(&u["uri"])).collect();
                let others = uris.iter().skip(1).map(|u| labelled("url", u));
                Raw {
                    name,
                    url: uris.iter().find(|u| !u.is_empty()).cloned().unwrap_or_default(),
                    username: text(&login["username"]),
                    password: text(&login["password"]),
                    totp: text(&login["totp"]),
                    notes,
                    folder,
                    kind: if kind == 2 { "note" } else { "login" }.into(),
                    extra: others.chain(extra).collect(),
                }
                .finish()
            }
        }
    };
    Ok(collect("bitwarden", items.iter().map(read)))
}

struct OpField {
    id: String,
    title: String,
    label: String,
    kind: String,
    value: String,
}

fn op_fields(it: &Value) -> Vec<OpField> {
    let mut out = Vec::new();
    for section in list(&it["details"]["sections"]) {
        for f in list(&section["fields"]) {
            let Some((kind, raw)) = f["value"].as_object().and_then(|v| v.iter().next()) else { continue };
            let value = raw.as_str().map_or_else(|| raw.as_number().map(ToString::to_string).unwrap_or_default(), String::from);
            if value.is_empty() {
                continue;
            }
            let (id, title) = (text(&f["id"]), text(&f["title"]));
            let label = or(or(title.clone(), &id), &text(&section["title"]));
            let title = if f["title"].is_string() { title } else { id.clone() }.to_lowercase();
            out.push(OpField { id: id.to_lowercase(), title, label, kind: kind.clone(), value });
        }
    }
    out
}

fn op_card(it: &Value, folder: Option<String>) -> Option<ImportedItem> {
    let (mut fields, mut notes) = (Vec::new(), vec![text(&it["details"]["notesPlain"])]);
    for f in op_fields(it) {
        match f.id.as_str() {
            "cardholder" => fields.push(("cardholder", f.value)),
            "ccnum" => fields.push(("cardNumber", card_number(&f.value))),
            "cvv" => fields.push(("cvv", f.value)),
            "pin" => fields.push(("pin", f.value)),
            "bank" => fields.push(("bank", f.value)),
            "expiry" if f.value.len() == 6 && f.value.bytes().all(|b| b.is_ascii_digit()) => {
                fields.push(("expiry", expiry(&f.value[4..].into(), &f.value[..4].into())));
            }
            "type" => {}
            _ => notes.push(labelled(&f.label, &f.value)),
        }
    }
    built("card", or(text(&it["overview"]["title"]), "Card"), &fields, joined(notes, "\n"), folder)
}

fn op_item(it: &Value, folder: Option<String>) -> Option<ImportedItem> {
    if it["state"] == "archived" {
        return None;
    }
    if it["categoryUuid"] == "002" {
        return op_card(it, folder);
    }
    let (overview, details) = (&it["overview"], &it["details"]);
    let login = |what: &str| list(&details["loginFields"]).iter().find(|f| f["designation"] == what).and_then(|f| f["value"].as_str());
    let mut raw = Raw {
        name: text(&overview["title"]),
        url: overview["url"].as_str().map_or_else(|| text(&overview["urls"][0]["url"]), String::from),
        username: login("username").unwrap_or_default().into(),
        password: login("password").map_or_else(|| text(&details["password"]), String::from),
        notes: text(&details["notesPlain"]),
        folder,
        kind: if it["categoryUuid"] == "003" { "note" } else { "login" }.into(),
        ..Raw::default()
    };
    for f in op_fields(it) {
        let (kind, title) = (f.kind.as_str(), f.title.as_str());
        match () {
            _ if kind == "totp" && raw.totp.is_empty() => raw.totp = f.value,
            _ if raw.username.is_empty() && matches!(title, "username" | "email" | "user") => raw.username = f.value,
            _ if raw.password.is_empty() && kind == "concealed" && matches!(title, "password" | "") => raw.password = f.value,
            _ if raw.url.is_empty() && (kind == "url" || matches!(title, "url" | "website" | "server")) => raw.url = f.value,
            _ => raw.extra.push(labelled(&f.label, &f.value)),
        }
    }
    raw.finish()
}

fn one_password(data: &Value) -> Result<Imported> {
    let accounts = data["accounts"].as_array().ok_or(ImportError::UnknownFormat)?;
    let vaults = accounts.iter().flat_map(|a| list(&a["vaults"]));
    let items = vaults.flat_map(|v| list(&v["items"]).iter().map(|it| op_item(it, v["attrs"]["name"].as_str().map(String::from))));
    Ok(collect("1password", items))
}

fn proton(data: &Value) -> Result<Imported> {
    let vaults = data["vaults"].as_object().ok_or(ImportError::UnknownFormat)?;
    let read = |it: &Value, folder: Option<String>| {
        let (d, c) = (&it["data"], &it["data"]["content"]);
        if !d.is_object() || it["state"] == 2 {
            return None;
        }
        let email = text(&c["itemEmail"]);
        let user = or(text(&c["itemUsername"]), &text(&c["username"]));
        let mut extra = vec![if user.is_empty() { String::new() } else { labelled("email", &email) }];
        extra.extend(list(&d["extraFields"]).iter().map(|f| labelled(&text(&f["fieldName"]), &text(&f["data"]["content"]))));
        Raw {
            name: text(&d["metadata"]["name"]),
            url: text(&c["urls"][0]),
            username: or(user, &email),
            password: text(&c["password"]),
            totp: text(&c["totpUri"]),
            notes: text(&d["metadata"]["note"]),
            folder,
            kind: if d["type"] == "note" { "note" } else { "login" }.into(),
            extra,
        }
        .finish()
    };
    let items = vaults.values().flat_map(|v| list(&v["items"]).iter().map(|it| read(it, v["name"].as_str().map(String::from))));
    Ok(collect("proton", items))
}
