pub fn group_digits(number: &str, brand: &str) -> String {
    let digits: Vec<char> = number.chars().filter(char::is_ascii_digit).collect();
    let cuts: &[usize] = if brand == "amex" { &[4, 10] } else { &[4, 8, 12, 16] };
    let mut out = String::new();
    for (i, d) in digits.iter().enumerate() {
        if cuts.contains(&i) {
            out.push(' ');
        }
        out.push(*d);
    }
    out
}

pub fn detect_brand(number: &str) -> &'static str {
    let digits: String = number.chars().filter(char::is_ascii_digit).collect();
    let head = |n: usize| digits.get(..n).and_then(|d| d.parse::<u32>().ok()).unwrap_or(0);
    let (one, two, three, four) = (head(1), head(2), head(3), head(4));
    match () {
        _ if four == 9804 => "prostir",
        _ if two == 34 || two == 37 => "amex",
        _ if (353..=358).contains(&three) || four == 3528 || four == 3529 => "jcb",
        _ if two == 62 => "unionpay",
        _ if four == 6011 || (644..=649).contains(&three) || two == 65 => "discover",
        _ if (51..=55).contains(&two) || (222..=271).contains(&three) || four == 2720 => "mastercard",
        _ if two == 50 || (56..=59).contains(&two) || one == 6 => "maestro",
        _ if one == 4 => "visa",
        _ => "other",
    }
}

pub fn luhn(number: &str) -> bool {
    let digits: Vec<u32> = number.chars().filter_map(|c| c.to_digit(10)).collect();
    let sum: u32 = digits.iter().rev().enumerate().map(|(i, d)| if i % 2 == 0 { *d } else { d * 2 - if *d > 4 { 9 } else { 0 } }).sum();
    (12..=19).contains(&digits.len()) && sum % 10 == 0
}

pub fn format_expiry(value: &str, previous: &str) -> String {
    let mut digits: String = value.chars().filter(char::is_ascii_digit).take(4).collect();
    if digits.len() == 1 && digits.as_str() > "1" {
        digits.insert(0, '0');
    }
    if digits.len() >= 2 {
        match &digits[..2] {
            "00" => digits.replace_range(..2, "01"),
            month if month > "12" => digits.replace_range(..2, "12"),
            _ => {}
        }
    }
    if digits.len() > 2 || (digits.len() == 2 && value.len() >= previous.len()) {
        digits.insert(2, '/');
    }
    digits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_card_numbers() {
        for (number, brand) in [
            ("4111", "visa"),
            ("5500", "mastercard"),
            ("2210", "other"),
            ("2223", "mastercard"),
            ("3782", "amex"),
            ("3530", "jcb"),
            ("6200", "unionpay"),
            ("6011", "discover"),
            ("6759", "maestro"),
            ("9804", "prostir"),
            ("", "other"),
        ] {
            assert_eq!(detect_brand(number), brand, "{number}");
        }
        assert!(luhn("4111 1111 1111 1111") && luhn("378282246310005") && !luhn("4111 1111 1111 1112"));
    }

    #[test]
    fn formats_the_expiry_while_typing() {
        for (value, previous, out) in [
            ("1", "", "1"),
            ("5", "", "05/"),
            ("12", "1", "12/"),
            ("12", "12/", "12"),
            ("13", "1", "12/"),
            ("00", "0", "01/"),
            ("12/29", "12/2", "12/29"),
            ("12/2", "12/29", "12/2"),
        ] {
            assert_eq!(format_expiry(value, previous), out, "{value} after {previous}");
        }
    }

    #[test]
    fn groups_card_digits() {
        assert_eq!(group_digits("4111111111111111", "visa"), "4111 1111 1111 1111");
        assert_eq!(group_digits("378282246310005", "amex"), "3782 822463 10005");
    }
}
