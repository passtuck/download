use super::item::Item;
use std::cmp::Ordering;

fn cyrillic_first() -> bool {
    static FIRST: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    !cfg!(test)
        && *FIRST.get_or_init(|| sys_locale::get_locale().is_some_and(|l| ["ru", "uk", "be", "bg"].iter().any(|p| l.starts_with(p))))
}

fn rank(c: char, cyrillic_first: bool) -> (u8, u32) {
    const ALPHABET: &str = "абвгґдеёєжзиіїйклмнопрстуфхцчшщъыьэюя";
    let c = c.to_lowercase().next().unwrap_or(c);
    match c {
        _ if !c.is_alphanumeric() => (0, c as u32),
        '0'..='9' => (1, c as u32),
        'a'..='z' => (3, c as u32),
        _ => ALPHABET.chars().position(|a| a == c).map_or((4, c as u32), |n| (if cyrillic_first { 2 } else { 5 }, n as u32)),
    }
}

pub fn natural(a: &str, b: &str) -> Ordering {
    compare(a, b, cyrillic_first())
}

fn compare(a: &str, b: &str, cyrillic_first: bool) -> Ordering {
    let (mut a, mut b) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (a.peek().copied(), b.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, _) => return Ordering::Less,
            (_, None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let number = |it: &mut std::iter::Peekable<std::str::Chars>| {
                    let mut digits = String::new();
                    while let Some(d) = it.next_if(char::is_ascii_digit) {
                        if !(digits.is_empty() && d == '0') {
                            digits.push(d);
                        }
                    }
                    digits
                };
                let (x, y) = (number(&mut a), number(&mut b));
                let order = x.len().cmp(&y.len()).then_with(|| x.cmp(&y));
                if order != Ordering::Equal {
                    return order;
                }
            }
            (Some(x), Some(y)) => {
                let order = rank(x, cyrillic_first).cmp(&rank(y, cyrillic_first));
                if order != Ordering::Equal {
                    return order;
                }
                a.next();
                b.next();
            }
        }
    }
}

pub fn in_folder(item: &Item, query: &str) -> bool {
    let tags = item.meta.tags.iter().map(|t| format!("#{t}"));
    query.is_empty()
        || std::iter::once(item.meta.name.clone())
            .chain(item.meta.fields.values().cloned())
            .chain(tags)
            .any(|v| v.to_lowercase().contains(query))
}

pub fn everywhere(item: &Item, path: &str, label: &str, query: &str) -> bool {
    let tags: Vec<_> = item.meta.tags.iter().map(|t| t.to_lowercase()).collect();
    if let Some(tag) = query.strip_prefix('#') {
        return !tags.is_empty() && (tag.is_empty() || tags.iter().any(|t| t.starts_with(tag)));
    }
    let hay: Vec<_> = [item.meta.name.as_str(), path, label]
        .into_iter()
        .chain(item.meta.fields.values().map(String::as_str))
        .map(str::to_lowercase)
        .chain(tags)
        .collect();
    query.split_whitespace().all(|word| hay.iter().any(|h| h.contains(word)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sorts_numbers_like_people_do() {
        let mut names = vec!["Service 10", "service 2", "Альфа", "Service 1"];
        names.sort_by(|a, b| natural(a, b));
        assert_eq!(names, ["Service 1", "service 2", "Service 10", "Альфа"]);
        names.push("Іван");
        names.push("Йод");
        names.sort_by(|a, b| compare(a, b, true));
        assert_eq!(names, ["Альфа", "Іван", "Йод", "Service 1", "service 2", "Service 10"]);
    }
}
