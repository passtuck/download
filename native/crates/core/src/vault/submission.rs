use super::import::ImportedItem;
use super::template::TYPES;
use super::Ready;
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashMap;
use zeroize::Zeroize;

#[derive(Default, Deserialize)]
#[serde(default)]
struct Entry {
    #[serde(rename = "type")]
    kind: String,
    name: String,
    fields: Option<HashMap<String, Value>>,
    notes: Option<String>,
}

#[derive(Deserialize)]
struct Filled {
    #[serde(default)]
    items: Vec<Entry>,
    comment: Option<String>,
}

#[derive(Default)]
pub struct Submission {
    pub comment: String,
    pub items: Vec<Ready>,
}

fn text(value: Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text),
        _ => None,
    }
}

impl Submission {
    pub fn read(bytes: &[u8], label: impl Fn(&str) -> String) -> Option<Self> {
        let filled: Filled = serde_json::from_slice(bytes).ok()?;
        let comment = filled.comment.unwrap_or_default();
        let known = |e: &Entry| TYPES.iter().any(|(kind, _)| *kind == e.kind);
        let ready = |e: Entry| {
            let notes: Vec<String> = [e.notes.unwrap_or_default(), comment.clone()].into_iter().filter(|n| !n.is_empty()).collect();
            let fields = e.fields.unwrap_or_default().into_iter().filter_map(|(k, v)| Some((k, text(v)?))).collect();
            let name = if e.name.trim().is_empty() { label(&e.kind) } else { e.name };
            let mut item = ImportedItem { kind: e.kind, name, fields, notes: notes.join("\n\n"), ..ImportedItem::default() };
            let ready = item.ready();
            item.fields.values_mut().for_each(Zeroize::zeroize);
            item.notes.zeroize();
            ready
        };
        let items = filled.items.into_iter().filter(known).map(ready).collect();
        Some(Self { comment, items })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_only_what_a_form_may_contain() {
        let raw = r#"{"comment":"from Ann","items":[
            {"type":"hosting","name":"","fields":{"url":"https://a.b","password":"123","evil":"x","username":7},"notes":"note"},
            {"type":"card","name":"Card","fields":{"cardNumber":"4111 1111 1111 1111"}},
            {"type":"unknown","name":"No"},{"name":"No type"}]}"#;
        let found = Submission::read(raw.as_bytes(), |kind| format!("New {kind}")).unwrap();
        assert_eq!((found.items.len(), found.comment.as_str()), (2, "from Ann"));
        let first = &found.items[0];
        assert_eq!((first.meta.name.as_str(), first.secret.notes.as_str()), ("New hosting", "note\n\nfrom Ann"));
        assert_eq!(first.meta.fields.keys().collect::<Vec<_>>(), ["url"]);
        assert_eq!(first.secret.fields.keys().collect::<Vec<_>>(), ["password"]);
        assert_eq!(first.meta.secret_keys.as_deref(), Some(&["password".to_string()][..]));
        assert_eq!(found.items[1].meta.card.as_ref().unwrap().last4, "1111");
        assert_ne!(first.id, found.items[1].id);
        assert!(Submission::read(b"[]", str::to_string).is_none());
        assert!(Submission::read(b"{}", str::to_string).unwrap().items.is_empty());
    }
}
