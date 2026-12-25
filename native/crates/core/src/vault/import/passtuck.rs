use super::{collect, list, passkeys, text, ImportError, Imported, ImportedItem, Result};
use crate::crypto::{open_export, SealedExport};
use crate::vault::template::TYPES;
use serde_json::Value;

pub fn import(data: Value, password: Option<&str>, now: &str) -> Result<Imported> {
    let sealed = data["encrypted"] == true;
    let data = if sealed {
        let password = password.filter(|p| !p.is_empty()).ok_or(ImportError::PasswordRequired)?;
        let file: SealedExport = serde_json::from_value(data).map_err(|_| ImportError::BadFile)?;
        let plain = open_export(&file, password).map_err(|_| ImportError::BadPassword)?;
        serde_json::from_slice(&plain).map_err(|_| ImportError::BadFile)?
    } else {
        data
    };
    let read = |it: &Value| {
        let kind = it["type"].as_str().filter(|k| TYPES.iter().any(|(t, _)| t == k))?;
        let mut item =
            ImportedItem { kind: kind.into(), name: it["name"].as_str()?.into(), notes: text(&it["notes"]), ..ImportedItem::default() };
        let fields = it["fields"].as_object().into_iter().flatten();
        item.fields = fields.filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))).collect();
        item.folder = Some(text(&it["folder"])).filter(|f| !f.is_empty());
        item.tags = list(&it["tags"]).iter().filter_map(|t| t.as_str().map(String::from)).collect();
        item.passkeys = passkeys(&it["passkeys"], now);
        item.favorite = it["favorite"] == true;
        Some(item)
    };
    Ok(collect("passtuck", list(&data["items"]).iter().map(read)))
}
