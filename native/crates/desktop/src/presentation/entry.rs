use crate::i18n::{find, plural, t};
use chrono::{Datelike, Local};
use passtuck_core::vault::{FieldDef, Meta};

pub fn placeholder(kind: &str, f: &FieldDef) -> String {
    if let Some(text) = find(&format!("ph.{}", f.label)) {
        return text.into();
    }
    match (f.key, kind) {
        ("url", "social") => "https://instagram.com/...",
        ("url", _) => "https://",
        ("host", _) => "server.example.com",
        ("port", "ssh") => "22",
        ("port", "ftp") => "21",
        ("port", _) => "5432",
        ("privateKey", _) => "-----BEGIN OPENSSH PRIVATE KEY-----",
        ("domain", _) => "example.com",
        ("cardholder", _) => "TARAS SHEVCHENKO",
        ("cardNumber", _) => "0000 0000 0000 0000",
        ("expiry", _) => "MM/YY",
        ("cvv", _) => "•••",
        ("pin", _) => "••••",
        _ => "",
    }
    .into()
}

pub fn kind_label(kind: &str) -> String {
    find(&format!("type.{kind}")).map_or_else(|| t("type.note"), Into::into)
}

pub fn subtitle(meta: &Meta) -> String {
    if let (true, Some(card)) = (meta.kind == "card", &meta.card) {
        return format!("•••• {}", card.last4);
    }
    let keys: &[&str] = if meta.kind == "card" { &["bank", "cardholder"] } else { &["username", "domain", "host", "url"] };
    keys.iter().find_map(|k| meta.fields.get(*k).filter(|v| !v.is_empty()).cloned()).unwrap_or_else(|| kind_label(&meta.kind))
}

pub fn brand(meta: &Meta) -> String {
    if meta.kind != "card" {
        return String::new();
    }
    meta.card.as_ref().map(|c| c.brand.clone()).filter(|b| !b.is_empty()).unwrap_or_else(|| "other".into())
}

pub fn masked_card(meta: &Meta) -> String {
    match &meta.card {
        Some(c) if c.brand == "amex" => format!("•••• •••••• •{}", c.last4),
        Some(c) => format!("•••• •••• •••• {}", c.last4),
        None => "•••• •••• •••• ••••".into(),
    }
}

pub fn expiry(value: Option<&String>) -> (&'static str, String) {
    let parsed = value.and_then(|v| v.trim().split_once('/')).and_then(|(m, y)| Some((m.parse::<i32>().ok()?, y.parse::<i32>().ok()?)));
    let Some((month, year)) = parsed.filter(|(_, y)| (0..100).contains(y)) else { return ("", t("card.noExpiry")) };
    let now = Local::now();
    match (2000 + year - now.year()) * 12 + month - now.month() as i32 {
        ..=-1 => ("expired", t("card.expired")),
        0 => ("soon", t("card.lastMonth")),
        1 => ("soon", plural("card.validMonths", 1)),
        n if n >= 12 => ("valid", plural("card.validYears", n / 12)),
        n => ("valid", plural("card.validMonths", n)),
    }
}

pub fn field_title(field: &FieldDef) -> String {
    t(&format!("field.{}", field.label))
}
