use crate::i18n::{self, Lang};
use chrono::{DateTime, Datelike, Local, Timelike};

fn local(value: &str) -> Option<DateTime<Local>> {
    DateTime::parse_from_rfc3339(value).ok().map(|d| d.with_timezone(&Local))
}

fn day_text(at: &DateTime<Local>) -> String {
    let year = match i18n::current() {
        Lang::En => "",
        Lang::Uk => " р.",
        Lang::Ru => " г.",
    };
    format!("{} {} {}{year}", at.day(), i18n::month(at.month0() as usize), at.year())
}

fn full_text(at: &DateTime<Local>) -> String {
    format!("{}, {:02}:{:02}", day_text(at), at.hour(), at.minute())
}

pub fn day(value: &str) -> String {
    local(value).as_ref().map(day_text).unwrap_or_default()
}

pub fn date(value: &str) -> String {
    local(value).as_ref().map(full_text).unwrap_or_default()
}

pub fn ahead(value: &str) -> bool {
    local(value).is_some_and(|at| at > Local::now())
}

fn span_of(days: i64) -> &'static str {
    match days {
        ..=0 => "mini.today",
        1 => "mini.yesterday",
        2..=7 => "mini.week",
        8..=30 => "mini.month",
        _ => "mini.earlier",
    }
}

pub fn span(value: &str) -> &'static str {
    local(value).map_or("mini.earlier", |at| span_of((Local::now().date_naive() - at.date_naive()).num_days()))
}

pub fn age_days(value: &str) -> i64 {
    local(value).map_or(0, |at| (Local::now() - at).num_days())
}

pub fn stamp() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

pub fn now() -> String {
    full_text(&Local::now())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_days_like_the_extension() {
        assert_eq!(
            [-1, 0, 1, 2, 7, 8, 30, 31].map(span_of).map(|k| &k[5..]),
            ["today", "today", "yesterday", "week", "week", "month", "month", "earlier"]
        );
        assert_eq!([span(&stamp()), span(""), span("2020-01-01T00:00:00Z")], ["mini.today", "mini.earlier", "mini.earlier"]);
    }
}
