use std::cell::Cell;

include!(concat!(env!("OUT_DIR"), "/strings.rs"));

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Lang {
    En,
    Uk,
    Ru,
}

thread_local! {
    static CURRENT: Cell<Lang> = const { Cell::new(Lang::En) };
}

impl Lang {
    pub fn parse(id: &str) -> Option<Self> {
        match id {
            "en" => Some(Self::En),
            "uk" => Some(Self::Uk),
            "ru" => Some(Self::Ru),
            _ => None,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Uk => "uk",
            Self::Ru => "ru",
        }
    }
}

pub fn current() -> Lang {
    CURRENT.get()
}

pub fn set(lang: Lang) {
    CURRENT.set(lang);
}

pub fn find(key: &str) -> Option<&'static str> {
    let table = match current() {
        Lang::En => EN,
        Lang::Uk => UK,
        Lang::Ru => RU,
    };
    table.binary_search_by(|(k, _)| k.cmp(&key)).ok().map(|i| table[i].1)
}

pub fn t(key: &str) -> String {
    find(key).unwrap_or(key).replace("{app}", "Passtuck")
}

pub fn tf(key: &str, params: &[(&str, &str)]) -> String {
    params.iter().fold(t(key), |s, (k, v)| s.replace(&format!("{{{k}}}"), v))
}

pub fn plural(base: &str, count: i32) -> String {
    let (tens, ones) = (count % 100, count % 10);
    let rule = match current() {
        Lang::En if count == 1 => "one",
        Lang::En => "other",
        _ if ones == 1 && tens != 11 => "one",
        _ if (2..=4).contains(&ones) && !(12..=14).contains(&tens) => "few",
        _ => "many",
    };
    tf(&format!("{base}_{rule}"), &[("count", &count.to_string())])
}

pub fn month(index: usize) -> &'static str {
    const NAMES: [[&str; 12]; 3] = [
        ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sept", "Oct", "Nov", "Dec"],
        ["січ.", "лют.", "бер.", "квіт.", "трав.", "черв.", "лип.", "серп.", "вер.", "жовт.", "лист.", "груд."],
        ["янв.", "февр.", "мар.", "апр.", "мая", "июн.", "июл.", "авг.", "сент.", "окт.", "нояб.", "дек."],
    ];
    NAMES[current() as usize][index]
}

pub fn month_title(index: usize) -> &'static str {
    const NAMES: [[&str; 12]; 3] = [
        ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"],
        ["Січень", "Лютий", "Березень", "Квітень", "Травень", "Червень", "Липень", "Серпень", "Вересень", "Жовтень", "Листопад", "Грудень"],
        ["Январь", "Февраль", "Март", "Апрель", "Май", "Июнь", "Июль", "Август", "Сентябрь", "Октябрь", "Ноябрь", "Декабрь"],
    ];
    NAMES[current() as usize][index]
}

pub fn weekdays() -> [&'static str; 7] {
    match current() {
        Lang::En => ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"],
        Lang::Uk => ["Пн", "Вт", "Ср", "Чт", "Пт", "Сб", "Нд"],
        Lang::Ru => ["Пн", "Вт", "Ср", "Чт", "Пт", "Сб", "Вс"],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_has_the_same_sorted_keys() {
        let keys = |t: &[(&'static str, &str)]| t.iter().map(|(k, _)| *k).collect::<Vec<_>>();
        assert!(keys(EN).is_sorted());
        assert_eq!(keys(EN), keys(UK));
        assert_eq!(keys(EN), keys(RU));
    }

    #[test]
    fn picks_slavic_plurals() {
        set(Lang::Ru);
        let forms: Vec<_> = [1, 3, 5, 11, 21].iter().map(|n| plural("card.validYears", *n)).collect();
        set(Lang::En);
        assert!(forms[0] != forms[1] && forms[1] != forms[2]);
        assert_eq!(forms[2].replace('5', "11"), forms[3]);
        assert_eq!(forms[0].replace('1', "21"), forms[4]);
    }
}
