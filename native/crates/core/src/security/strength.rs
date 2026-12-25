pub fn rate(password: &str) -> &'static str {
    const COMMON: [&str; 23] = [
        "password",
        "passw0rd",
        "qwerty",
        "qwertz",
        "azerty",
        "admin",
        "letmein",
        "welcome",
        "iloveyou",
        "monkey",
        "dragon",
        "master",
        "login",
        "secret",
        "пароль",
        "йцукен",
        "привет",
        "привіт",
        "123456",
        "123123",
        "111111",
        "000000",
        "abc123",
    ];
    const SEQUENCES: [&str; 8] = [
        "abcdefghijklmnopqrstuvwxyz",
        "qwertyuiop",
        "asdfghjkl",
        "zxcvbnm",
        "01234567890",
        "йцукенгшщзхї",
        "фівапролджє",
        "абвгдеєжзиіїйклмнопрстуфхцчшщьюя",
    ];
    if password.is_empty() {
        return "";
    }
    let low: Vec<char> = password.to_lowercase().chars().collect();
    let text: String = low.iter().collect();
    let patterns = low
        .windows(3)
        .filter(|w| {
            let (forward, backward): (String, String) = (w.iter().collect(), w.iter().rev().collect());
            (w[0] == w[1] && w[1] == w[2]) || SEQUENCES.iter().any(|s| s.contains(&forward) || s.contains(&backward))
        })
        .count() as i32;
    let cyrillic = |c: char| ('\u{400}'..='\u{4ff}').contains(&c);
    let pools: [(&dyn Fn(char) -> bool, u32); 6] = [
        (&|c| c.is_ascii_lowercase(), 26),
        (&|c| c.is_ascii_uppercase(), 26),
        (&|c| c.is_ascii_digit(), 10),
        (&|c| !c.is_ascii_alphanumeric() && !c.is_whitespace() && !cyrillic(c), 33),
        (&cyrillic, 33),
        (&|c| c.is_whitespace(), 1),
    ];
    let pool: u32 = pools.iter().filter(|(has, _)| password.chars().any(has)).map(|(_, n)| n).sum();
    let length = password.encode_utf16().count() as i32;
    let effective = (length - patterns - if COMMON.iter().any(|w| text.contains(w)) { 6 } else { 0 }).max(1);
    let unique = password.chars().collect::<std::collections::HashSet<_>>().len() as i32;
    let mut bits = f64::from(effective) * f64::from(pool.max(1)).log2();
    if unique * 2 < length {
        bits *= 0.7;
    }
    if length < 8 {
        bits = bits.min(30.0);
    }
    match bits {
        ..45.0 => "weak",
        ..70.0 => "fair",
        _ => "good",
    }
}

#[cfg(test)]
mod tests {
    use super::rate;

    #[test]
    fn rates_passwords_like_the_web_app() {
        for (password, level) in [
            ("", ""),
            ("abc", "weak"),
            ("Пароль-0!", "weak"),
            ("Tr0ub4dor&3", "good"),
            ("k9#Vq!27xLmZpR4t", "good"),
            ("sunflower9", "fair"),
        ] {
            assert_eq!(rate(password), level, "{password}");
        }
    }
}
