use super::{ImportError, Result};
use miniz_oxide::inflate::decompress_to_vec_with_limit;
use std::borrow::Cow;

const MAX_UNPACKED: usize = 256 * 1024 * 1024;

struct Entry<'a> {
    name: String,
    method: u16,
    size: usize,
    start: usize,
    bytes: &'a [u8],
}

fn number(bytes: &[u8], at: usize, len: usize) -> Result<usize> {
    let part = at.checked_add(len).and_then(|end| bytes.get(at..end)).ok_or(ImportError::BadFile)?;
    Ok(part.iter().rev().fold(0, |sum, b| sum << 8 | usize::from(*b)))
}

fn entries(bytes: &[u8]) -> Result<Vec<Entry<'_>>> {
    let last = bytes.len().checked_sub(22).ok_or(ImportError::BadFile)?;
    let first = bytes.len().saturating_sub(65557);
    let end = (first..=last).rev().find(|i| bytes[*i..].starts_with(b"PK\x05\x06")).ok_or(ImportError::BadFile)?;
    let (count, mut at) = (number(bytes, end + 10, 2)?, number(bytes, end + 16, 4)?);
    let mut out = Vec::new();
    for _ in 0..count {
        if number(bytes, at, 4)? != 0x0201_4b50 {
            return Err(ImportError::BadFile);
        }
        let name_len = number(bytes, at + 28, 2)?;
        let name = bytes.get(at + 46..at + 46 + name_len).ok_or(ImportError::BadFile)?;
        out.push(Entry {
            name: String::from_utf8_lossy(name).into_owned(),
            method: number(bytes, at + 10, 2)? as u16,
            size: number(bytes, at + 20, 4)?,
            start: number(bytes, at + 42, 4)?,
            bytes,
        });
        at += 46 + name_len + number(bytes, at + 30, 2)? + number(bytes, at + 32, 2)?;
    }
    Ok(out)
}

impl<'a> Entry<'a> {
    fn open(&self) -> Result<Cow<'a, [u8]>> {
        let start = self.start + 30 + number(self.bytes, self.start + 26, 2)? + number(self.bytes, self.start + 28, 2)?;
        let raw = start.checked_add(self.size).and_then(|end| self.bytes.get(start..end)).ok_or(ImportError::BadFile)?;
        match self.method {
            0 => Ok(raw.into()),
            8 => decompress_to_vec_with_limit(raw, MAX_UNPACKED).map(Into::into).map_err(|_| ImportError::BadFile),
            _ => Err(ImportError::BadFile),
        }
    }
}

pub fn entry(bytes: &[u8]) -> Result<(String, Cow<'_, [u8]>)> {
    let all = entries(bytes)?;
    let file = |name: &str| all.iter().find(|e| e.name == name || e.name.ends_with(&format!("/{name}")));
    let kind = |ending: &str| all.iter().find(|e| e.name.ends_with(ending));
    let found = file("export.data").or_else(|| file("data.json")).or_else(|| kind(".json")).or_else(|| kind(".csv"));
    let found = found.ok_or(ImportError::UnknownFormat)?;
    Ok((found.name.clone(), found.open()?))
}
