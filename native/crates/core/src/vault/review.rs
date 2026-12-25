use super::item::{passkey_label, Meta, Secret};
use super::template::{template, FieldDef};

#[derive(Default)]
pub struct Review {
    pub id: String,
    pub kind: String,
    pub folder: String,
    pub to: Option<String>,
    pub item: Option<String>,
    pub here: Option<String>,
    pub status: String,
    pub comment: Option<String>,
    pub created_at: String,
    pub decided_at: Option<String>,
    pub decided_by: Option<String>,
    pub author: Option<String>,
    pub mine: bool,
    pub stale: bool,
    pub before: Option<Meta>,
    pub after: Option<Meta>,
    pub secret: Option<Secret>,
    pub names: Vec<String>,
    pub count: usize,
}

pub enum Label {
    Name,
    Type,
    Field(FieldDef),
    Notes,
    Passkeys,
    Tags,
}

pub struct Line {
    pub label: Label,
    pub before: String,
    pub after: String,
    pub secret: bool,
}

impl Review {
    pub fn pending(&self) -> bool {
        self.status == "pending"
    }

    pub fn update(&self) -> bool {
        self.kind == "item.update"
    }

    pub fn has_secrets(&self) -> bool {
        self.secret.is_some() && matches!(self.kind.as_str(), "item.update" | "item.create")
    }

    pub fn meta(&self) -> Option<&Meta> {
        self.after.as_ref().or(self.before.as_ref())
    }

    pub fn lines(&self, old: Option<&Secret>) -> Vec<Line> {
        let mut lines = Vec::new();
        if self.meta().is_none() || self.kind == "item.move" {
            return lines;
        }
        let blank = Meta::default();
        let before = self.before.as_ref().filter(|_| matches!(self.kind.as_str(), "item.update" | "item.delete")).unwrap_or(&blank);
        let after = self.after.as_ref().filter(|_| matches!(self.kind.as_str(), "item.update" | "item.create")).unwrap_or(&blank);
        let plain = |label, before: &str, after: &str| Line { label, before: before.into(), after: after.into(), secret: false };
        lines.push(plain(Label::Name, &before.name, &after.name));
        if self.update() && before.kind != after.kind {
            lines.push(plain(Label::Type, &before.kind, &after.kind));
        }
        let mut fields: Vec<FieldDef> = Vec::new();
        for def in [before, after].into_iter().flat_map(|m| template(&m.kind)) {
            if fields.iter().all(|f| f.key != def.key) {
                fields.push(def);
            }
        }
        let new = self.secret.as_ref().filter(|_| self.has_secrets());
        for def in fields {
            let (b, a) = if def.secret {
                let Some(new) = new else { continue };
                (old.and_then(|s| s.fields.get(def.key)), new.fields.get(def.key))
            } else {
                (before.fields.get(def.key), after.fields.get(def.key))
            };
            let (b, a) = (b.map_or("", String::as_str), a.map_or("", String::as_str));
            if !a.is_empty() || !b.is_empty() {
                let secret = def.secret;
                lines.push(Line { secret, ..plain(Label::Field(def), b, a) });
            }
        }
        if let Some(new) = new {
            let notes = old.map_or("", |s| s.notes.as_str());
            if !new.notes.is_empty() || !notes.is_empty() {
                lines.push(Line { secret: true, ..plain(Label::Notes, notes, &new.notes) });
            }
        }
        let passkeys = |m: &Meta| m.passkeys.iter().map(passkey_label).collect::<Vec<_>>().join("\n");
        let tags = |m: &Meta| m.tags.iter().map(|x| format!("#{x}")).collect::<Vec<_>>().join(" ");
        for (label, b, a) in [(Label::Passkeys, passkeys(before), passkeys(after)), (Label::Tags, tags(before), tags(after))] {
            if !b.is_empty() || !a.is_empty() {
                lines.push(plain(label, &b, &a));
            }
        }
        if self.update() {
            lines.retain(|l| (l.secret && old.is_none()) || l.before != l.after);
        }
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn meta(name: &str, user: &str, tags: &[&str]) -> Meta {
        serde_json::from_value(json!({ "type": "login", "name": name, "fields": { "username": user }, "tags": tags })).unwrap()
    }

    fn secret(password: &str, notes: &str) -> Secret {
        serde_json::from_value(json!({ "fields": { "password": password }, "notes": notes })).unwrap()
    }

    fn keys(lines: &[Line]) -> Vec<&str> {
        let key = |l: &Line| match &l.label {
            Label::Name => "name",
            Label::Type => "type",
            Label::Field(f) => f.key,
            Label::Notes => "notes",
            Label::Passkeys => "passkeys",
            Label::Tags => "tags",
        };
        lines.iter().map(key).collect()
    }

    fn review(kind: &str) -> Review {
        Review {
            kind: kind.into(),
            before: Some(meta("Old", "ann", &["a"])),
            after: Some(meta("New", "ann", &["a"])),
            secret: Some(secret("two", "same")),
            ..Review::default()
        }
    }

    #[test]
    fn an_edit_lists_only_what_differs() {
        let r = review("item.update");
        assert_eq!(keys(&r.lines(None)), ["name", "password", "notes"]);
        let old = secret("one", "same");
        let lines = r.lines(Some(&old));
        assert_eq!(keys(&lines), ["name", "password"]);
        assert_eq!((lines[1].before.as_str(), lines[1].after.as_str(), lines[1].secret), ("one", "two", true));
        let removed = Review { secret: Some(secret("", "same")), ..review("item.update") };
        assert_eq!(keys(&removed.lines(Some(&old))), ["name", "password"]);
    }

    #[test]
    fn a_changed_type_shows_the_fields_of_both() {
        let mut r = review("item.update");
        let after = r.after.as_mut().unwrap();
        after.kind = "ftp".into();
        after.fields.insert("host".into(), "h".into());
        assert_eq!(keys(&r.lines(None)), ["name", "type", "password", "host", "notes"]);
    }

    #[test]
    fn new_and_deleted_entries_show_one_side() {
        let lines = review("item.create").lines(None);
        assert_eq!(keys(&lines), ["name", "username", "password", "notes", "tags"]);
        assert!(lines.iter().all(|l| l.before.is_empty()));
        let lines = Review { after: None, secret: None, ..review("item.delete") }.lines(None);
        assert_eq!(keys(&lines), ["name", "username", "tags"]);
        assert!(lines.iter().all(|l| l.after.is_empty()));
        assert!(review("item.move").lines(None).is_empty());
    }
}
