use crate::i18n::{self, Lang};
use passtuck_core::billing::Sum;

fn grouped(whole: u64, gap: &str) -> String {
    let digits = whole.to_string();
    let mut out = String::new();
    for (n, c) in digits.chars().enumerate() {
        if n > 0 && (digits.len() - n) % 3 == 0 {
            out.push_str(gap);
        }
        out.push(c);
    }
    out
}

pub fn dollars(value: f64) -> String {
    let cents = (value.max(0.) * 100.).round() as u64;
    format!("${}.{:02}", grouped(cents / 100, ","), cents % 100)
}

pub fn hryvnias(value: f64) -> String {
    format!("{}\u{a0}₴", grouped(value.max(0.).round() as u64, "\u{a0}"))
}

pub fn in_dollars() -> bool {
    i18n::current() == Lang::En
}

pub fn money(sum: Sum) -> String {
    if in_dollars() {
        dollars(sum.usd)
    } else {
        hryvnias(sum.uah)
    }
}

pub fn charge(cents: f64, currency: &str) -> String {
    let cents = cents.max(0.).round() as u64;
    let (whole, rest) = (cents / 100, cents % 100);
    let symbol = match (currency, i18n::current()) {
        ("USD", Lang::En | Lang::Ru) => "$",
        ("EUR", _) => "€",
        ("UAH", Lang::Uk | Lang::Ru) => "₴",
        _ => currency,
    };
    if in_dollars() {
        let gap = if symbol == currency { "\u{a0}" } else { "" };
        format!("{symbol}{gap}{}.{rest:02}", grouped(whole, ","))
    } else {
        format!("{},{rest:02}\u{a0}{symbol}", grouped(whole, "\u{a0}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_money_like_the_web_app() {
        assert_eq!([dollars(7.42), dollars(1234.5), dollars(0.)], ["$7.42", "$1,234.50", "$0.00"]);
        assert_eq!([hryvnias(3990.), hryvnias(332.5)], ["3\u{a0}990\u{a0}₴", "333\u{a0}₴"]);
        assert_eq!([charge(1250., "USD"), charge(123456., "UAH")], ["$12.50", "UAH\u{a0}1,234.56"]);
        i18n::set(Lang::Uk);
        assert_eq!([charge(1250., "USD"), charge(123456., "UAH")], ["12,50\u{a0}USD", "1\u{a0}234,56\u{a0}₴"]);
        i18n::set(Lang::En);
    }
}
