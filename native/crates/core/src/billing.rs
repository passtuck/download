use serde::{Deserialize, Serialize};

#[derive(Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Subscription {
    pub status: String,
    pub plan: String,
    pub period: String,
    pub seats: i32,
    pub next_billed_at: Option<String>,
    pub cancel_at: Option<String>,
    pub live: bool,
}

#[derive(Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Limits {
    pub members: i32,
    pub log_days: i32,
    pub totp_items: i32,
}

#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub struct Discount {
    pub percent: f64,
    pub until: Option<String>,
}

#[derive(Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Tier {
    pub name: String,
    pub month: f64,
    pub year: f64,
    pub seat_price: f64,
    pub limits: Limits,
    pub discount: Discount,
}

#[derive(Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Catalog {
    pub pro: Tier,
    pub agency: Tier,
    pub usd_rate: f64,
}

#[derive(Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Promo {
    pub code: String,
    pub percent: f64,
    pub plan: String,
    pub story: String,
    pub used_at: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Order {
    pub plan: String,
    pub period: String,
    pub seats: i32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sum {
    pub uah: f64,
    pub usd: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Quote {
    pub base: Sum,
    pub seats: Sum,
    pub percent: f64,
    pub discount: Sum,
    pub total: Sum,
    pub monthly: Sum,
}

fn cents(value: f64) -> f64 {
    (value * 100.).round() / 100.
}

impl Order {
    pub fn yearly(&self) -> bool {
        self.period == "year"
    }
}

impl Tier {
    pub fn price(&self, yearly: bool) -> f64 {
        if yearly {
            self.year
        } else {
            self.month
        }
    }

    pub fn saving(&self) -> i32 {
        if self.month > 0. && self.year > 0. {
            ((1. - self.year / (self.month * 12.)) * 100.).round() as i32
        } else {
            0
        }
    }
}

impl Catalog {
    pub fn tier(&self, plan: &str) -> &Tier {
        if plan == "agency" {
            &self.agency
        } else {
            &self.pro
        }
    }

    pub fn dollars(&self, uah: f64) -> f64 {
        let rate = if self.usd_rate > 0. { self.usd_rate } else { 45. };
        if uah > 0. {
            (uah / rate).floor() + 0.99
        } else {
            0.
        }
    }

    pub fn sum(&self, uah: f64) -> Sum {
        Sum { uah, usd: self.dollars(uah) }
    }

    pub fn seat(&self, yearly: bool) -> f64 {
        match (yearly, self.pro.month > 0.) {
            (false, _) => self.pro.seat_price,
            (true, true) => (self.pro.seat_price * self.pro.year / self.pro.month).round(),
            (true, false) => self.pro.seat_price * 12.,
        }
    }

    pub fn monthly(&self, plan: &str, yearly: bool) -> Sum {
        let price = self.sum(self.tier(plan).price(yearly));
        let months = if yearly { 12. } else { 1. };
        Sum { uah: price.uah / months, usd: cents(price.usd / months) }
    }

    pub fn quote(&self, order: &Order, percent: f64) -> Quote {
        let yearly = order.yearly();
        let base = self.sum(self.tier(&order.plan).price(yearly));
        let (seat, count) = (self.sum(self.seat(yearly)), f64::from(order.seats));
        let off = (base.uah * percent / 100.).round();
        let total = Sum { uah: base.uah - off + count * seat.uah, usd: cents(base.usd * (1. - percent / 100.) + count * seat.usd) };
        Quote {
            base,
            seats: Sum { uah: count * seat.uah, usd: cents(count * seat.usd) },
            percent,
            discount: Sum { uah: off, usd: (base.usd * percent).round() / 100. },
            total,
            monthly: Sum { uah: total.uah / 12., usd: cents(total.usd / 12.) },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn catalog() -> Catalog {
        let tier = |month, year, seat_price| Tier { month, year, seat_price, ..Tier::default() };
        Catalog { pro: tier(399., 3990., 59.), agency: tier(899., 8990., 0.), usd_rate: 45. }
    }

    fn order(plan: &str, period: &str, seats: i32) -> Order {
        Order { plan: plan.into(), period: period.into(), seats }
    }

    #[test]
    fn counts_like_the_web_app() {
        let quote = catalog().quote(&order("pro", "year", 2), 10.);
        assert_eq!(
            [quote.base.usd, quote.seats.usd, quote.discount.usd, quote.total.usd, quote.monthly.usd],
            [88.99, 27.98, 8.9, 108.07, 9.01]
        );
        assert_eq!([quote.base.uah, quote.seats.uah, quote.discount.uah, quote.total.uah], [3990., 1180., 399., 4771.]);
        let quote = catalog().quote(&order("agency", "month", 0), 20.);
        assert_eq!([quote.discount.usd, quote.total.usd, quote.total.uah], [4., 15.99, 719.]);
        assert_eq!(catalog().pro.saving(), 17);
        assert_eq!(catalog().monthly("agency", true).usd, 16.67);
    }

    #[test]
    fn survives_an_empty_catalog() {
        let quote = Catalog::default().quote(&order("pro", "year", 3), 50.);
        assert_eq!(quote.total, Sum::default());
        assert_eq!(Tier::default().saving(), 0);
    }
}
