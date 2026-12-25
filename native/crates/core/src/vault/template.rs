use super::item::Meta;

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Text,
    Url,
    Password,
    Number,
    Totp,
    Area,
    Expiry,
    CardNumber,
    Code,
}

pub struct FieldDef {
    pub key: &'static str,
    pub label: &'static str,
    pub icon: &'static str,
    pub kind: Kind,
    pub secret: bool,
}

const fn field(key: &'static str, icon: &'static str, kind: Kind) -> FieldDef {
    FieldDef { key, label: key, icon, kind, secret: !matches!(kind, Kind::Text | Kind::Url | Kind::Number | Kind::Expiry) }
}

const fn url(label: &'static str) -> FieldDef {
    FieldDef { key: "url", label, icon: "globe", kind: Kind::Url, secret: false }
}

const USERNAME: FieldDef = field("username", "user", Kind::Text);

const PASSWORD: FieldDef = field("password", "key", Kind::Password);

const TOTP: FieldDef = field("totp", "clock", Kind::Totp);

const HOST: FieldDef = field("host", "server", Kind::Text);

const PORT: FieldDef = field("port", "server", Kind::Number);

pub fn template(kind: &str) -> Vec<FieldDef> {
    match kind {
        "login" | "social" => vec![url("url"), USERNAME, PASSWORD, TOTP],
        "hosting" => vec![url("panel"), USERNAME, PASSWORD, TOTP],
        "cms" => vec![url("adminUrl"), USERNAME, PASSWORD, TOTP],
        "ssh" => vec![HOST, PORT, USERNAME, PASSWORD, field("privateKey", "terminal", Kind::Area)],
        "ftp" => vec![HOST, PORT, USERNAME, PASSWORD],
        "database" => vec![HOST, PORT, field("database", "database", Kind::Text), USERNAME, PASSWORD],
        "domain" => vec![field("domain", "globe", Kind::Text), url("registrar"), USERNAME, PASSWORD, TOTP],
        "card" => vec![
            field("cardholder", "user", Kind::Text),
            field("cardNumber", "card", Kind::CardNumber),
            field("expiry", "clock", Kind::Expiry),
            field("cvv", "key", Kind::Code),
            field("pin", "grid", Kind::Code),
            field("bank", "briefcase", Kind::Text),
        ],
        _ => Vec::new(),
    }
}

pub fn has_field(meta: &Meta, def: &FieldDef) -> bool {
    if def.secret {
        meta.secret_keys.as_ref().is_none_or(|keys| keys.iter().any(|k| k == def.key))
    } else {
        meta.fields.get(def.key).is_some_and(|v| !v.is_empty())
    }
}

pub const TYPES: [(&str, &str); 10] = [
    ("login", "key"),
    ("hosting", "server"),
    ("ssh", "terminal"),
    ("ftp", "folder"),
    ("database", "database"),
    ("domain", "globe"),
    ("cms", "layout"),
    ("social", "users"),
    ("card", "card"),
    ("note", "note"),
];
