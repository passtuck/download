use crate::app::bind::bind;
use crate::app::feedback::toast;
use crate::app::state::state;
use crate::app::tasks::background;
use crate::features::folders;
use crate::features::team::{refused, same_place, TEAM};
use crate::i18n::{self, t, tf, Lang};
use crate::platform::browser;
use crate::presentation::money::{charge, dollars, in_dollars, money};
use crate::presentation::{dates, errors};
use crate::{App, Ask, Billing, OrderLine, PlanCard, Team};
use passtuck_api::{Failure, Offer, Session};
use passtuck_core::billing::{Order, Subscription, Tier};
use passtuck_core::vault::Org;
use slint::{ComponentHandle, SharedString};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const PRICING: &str = "https://passtuck.com/pricing";
const PLANS: [&str; 2] = ["pro", "agency"];
const MOST_SEATS: i32 = 1000;
const LOOK_AGAIN: Duration = Duration::from_secs(10);

#[derive(Default)]
pub struct BillingState {
    offer: Option<Offer>,
    order: Order,
    seen: Option<(String, Order)>,
    paying: Option<(Instant, String)>,
}

pub fn wire(app: &App) {
    let page = app.global::<Billing>();
    page.on_pricing(|| {
        browser::open(PRICING);
    });
    bind!(app, page.on_pick_plan, |n| choose(app, |o| o.plan = PLANS[usize::from(n == 1)].into()));
    bind!(app, page.on_pick_period, |n| choose(app, |o| o.period = if n == 1 { "year" } else { "month" }.into()));
    bind!(app, page.on_step, |by| choose(app, |o| o.seats = (o.seats + by).clamp(0, MOST_SEATS)));
    bind!(app, page.on_seats_edited, || type_seats(app));
    bind!(app, page.on_apply, || apply(app));
    bind!(app, page.on_cancel, || ask_cancel(app));
    bind!(app, page.on_resume, || act(app, |session, team| session.resume_plan(team), "bill.resumeDone"));
    bind!(app, page.on_portal, || send(app, |session, team| session.billing_page(team), |app, url| visit(app, &url)));
}

fn subscription(org: &Org) -> Option<Subscription> {
    org.plan.as_ref()?.billing.clone().filter(|b| b.live)
}

pub fn show_badge(app: &App) {
    let plan = state(|s| s.vault.org.plan.as_ref().map(|p| p.plan.clone())).unwrap_or_default();
    let page = app.global::<Billing>();
    page.set_plan(plan.as_str().into());
    page.set_plan_label(
        match plan.as_str() {
            "free" => "Free",
            "pro" => "Pro",
            "agency" => "Agency",
            _ => "",
        }
        .into(),
    );
}

pub fn clear(app: &App) {
    state(|s| s.billing = BillingState::default());
    let page = app.global::<Billing>();
    page.set_ready(false);
    page.set_busy(false);
    page.set_plan("".into());
    page.set_plan_label("".into());
}

pub fn open(app: &App) {
    show(app);
    let Some((session, team)) = target() else { return };
    let (owner, id) = (Arc::downgrade(&session), team);
    background(
        app,
        move || session.offer(),
        move |app, result| {
            if !same_place(app, &owner, &id) {
                return;
            }
            match result {
                Ok(offer) => {
                    state(|s| s.billing.offer = Some(offer));
                    show(app);
                }
                Err(e) => refused(app, e),
            }
        },
    );
}

fn target() -> Option<(Arc<Session>, String)> {
    state(|s| {
        if s.vault.org.role != "owner" {
            return None;
        }
        Some((s.session.clone()?, s.vault.org.id.clone()))
    })
}

fn begin(org: &Org, offer: &Offer) -> Order {
    if let Some(live) = subscription(org) {
        return Order { plan: live.plan, period: live.period, seats: live.seats };
    }
    let included = offer.catalog.pro.limits.members;
    let members = org.plan.as_ref().map_or(0, |p| p.usage.members);
    let seats = if included > 0 { (members - included).clamp(0, MOST_SEATS) } else { 0 };
    Order { plan: "pro".into(), period: "year".into(), seats }
}

fn plan_name(plan: &str, tier: &Tier) -> String {
    if i18n::current() == Lang::Uk && !tier.name.is_empty() {
        tier.name.clone()
    } else {
        t(if plan == "agency" { "plan.agency" } else { "plan.pro" })
    }
}

fn points(tier: &Tier) -> [String; 3] {
    let line = |n: i32, some: &str, all: &str| if n > 0 { tf(some, &[("n", &n.to_string())]) } else { t(all) };
    [
        line(tier.limits.members, "bill.f.members", "bill.f.membersAll"),
        line(tier.limits.totp_items, "bill.f.totp", "bill.f.totpAll"),
        line(tier.limits.log_days, "bill.f.log", "bill.f.logAll"),
    ]
}

fn extra(order: &Order, gumroad: bool) -> i32 {
    if order.plan == "pro" && !gumroad {
        order.seats
    } else {
        0
    }
}

pub fn show(app: &App) {
    let page = app.global::<Billing>();
    let found = state(|s| {
        let org = s.vault.org.clone();
        let offer = s.billing.offer.clone()?;
        let start = begin(&org, &offer);
        let mark = (org.id.clone(), start.clone());
        if s.billing.seen.as_ref() != Some(&mark) {
            s.billing.order = start;
            s.billing.seen = Some(mark);
        }
        Some((org, offer, s.billing.order.clone()))
    });
    let Some((org, offer, order)) = found else { return page.set_ready(false) };
    let live = subscription(&org);
    show_current(app, live.as_ref(), &offer);
    let catalog = &offer.catalog;
    let (tier, yearly) = (catalog.tier(&order.plan), order.yearly());
    let gumroad = offer.gumroad && live.is_none();
    let order = Order { seats: extra(&order, gumroad), ..order };
    let sale = Some(tier.discount.percent).filter(|p| *p > 0. && tier.discount.until.as_deref().is_none_or(dates::ahead)).unwrap_or(0.);
    let promo = offer.promo.as_ref().filter(|p| p.plan.is_empty() || p.plan == order.plan);
    let gift = promo.map_or(0., |p| p.percent);
    let quote = catalog.quote(&order, if live.is_some() { 0. } else { sale.max(gift) });

    let cards = PLANS.map(|id| {
        let tier = catalog.tier(id);
        let [a, b, c] = points(tier).map(SharedString::from);
        PlanCard {
            name: plan_name(id, tier).into(),
            price: money(catalog.monthly(id, yearly)).into(),
            bill: if yearly { tf("bill.billedYear", &[("sum", &money(catalog.sum(tier.year)))]) } else { t("bill.billedMonth") }.into(),
            members: a,
            totp: b,
            log: c,
            on: order.plan == id,
            mine: live.as_ref().is_some_and(|b| b.plan == id),
        }
    });
    let [first, second] = cards;
    page.set_first(first);
    page.set_second(second);
    page.set_yearly(yearly);
    page.set_saving(Some(tier.saving()).filter(|n| *n > 0).map(|n| format!("−{n}%")).unwrap_or_default().into());
    page.set_with_seats(order.plan == "pro" && tier.limits.members > 0 && !gumroad);
    page.set_seats(order.seats);
    page.set_seats_text(order.seats.to_string().into());
    let members = org.plan.as_ref().map_or(0, |p| p.usage.members);
    page.set_seats_hint(
        tf(
            "bill.seatsHint",
            &[
                ("included", &tier.limits.members.to_string()),
                ("price", &money(catalog.sum(catalog.seat(yearly)))),
                ("members", &members.to_string()),
            ],
        )
        .into(),
    );
    let line = |name: String, sum: String, good: bool| OrderLine { name: name.into(), sum: sum.into(), good };
    let period = t(if yearly { "bill.yearShort" } else { "bill.monthShort" });
    let mut lines = vec![line(format!("{} · {period}", plan_name(&order.plan, tier)), money(quote.base), false)];
    if order.seats > 0 {
        lines.push(line(tf("bill.sum.seats", &[("n", &order.seats.to_string())]), money(quote.seats), false));
    }
    if quote.percent > 0. {
        let percent = quote.percent.to_string();
        let name = match promo.filter(|_| gift >= sale) {
            Some(p) => tf("bill.promo", &[("code", &p.code), ("p", &percent)]),
            None => tf("bill.discount", &[("p", &percent)]),
        };
        lines.push(line(name, format!("−{}", money(quote.discount)), true));
    }
    page.set_lines(crate::presentation::models::model(lines));
    page.set_total(money(quote.total).into());
    let mut notes = Vec::new();
    if yearly {
        notes.push(tf("bill.eqMonth", &[("sum", &money(quote.monthly))]));
    }
    if !in_dollars() {
        notes.push(tf("bill.orUsd", &[("sum", &dollars(quote.total.usd))]));
    }
    page.set_note(notes.join(" · ").into());
    page.set_no_stack(live.is_none() && sale > 0. && gift > 0.);
    let same = live.as_ref().is_some_and(|b| b.plan == order.plan && b.period == order.period && b.seats == order.seats);
    page.set_same(same);
    page.set_secure(t(if gumroad { "bill.secureGumroad" } else { "bill.secure" }).into());
    page.set_fine(if gumroad { tf("bill.gumroad", &[("team", &org.name)]) } else { t("bill.paddle") }.into());
    page.set_ready(true);
}

fn show_current(app: &App, live: Option<&Subscription>, offer: &Offer) {
    let page = app.global::<Billing>();
    page.set_live(live.is_some());
    let Some(live) = live else { return };
    let mut title = format!(
        "{} · {}",
        plan_name(&live.plan, offer.catalog.tier(&live.plan)),
        t(if live.period == "year" { "bill.yearly" } else { "bill.monthly" })
    );
    if live.seats > 0 {
        title += &format!(" · {}", tf("bill.seatsN", &[("n", &live.seats.to_string())]));
    }
    let (note, warn) = match (&live.cancel_at, &live.next_billed_at) {
        _ if live.status == "past_due" => (t("bill.pastDue"), true),
        (Some(at), _) => (tf("bill.cancelAt", &[("date", &dates::day(at))]), true),
        (None, Some(at)) => (tf("bill.nextAt", &[("date", &dates::day(at))]), false),
        (None, None) => (String::new(), false),
    };
    page.set_current(title.into());
    page.set_current_note(note.into());
    page.set_current_warn(warn);
    page.set_ending(live.cancel_at.is_some());
}

fn choose(app: &App, change: impl FnOnce(&mut Order)) {
    if !app.global::<Billing>().get_busy() {
        state(|s| change(&mut s.billing.order));
        show(app);
    }
}

fn type_seats(app: &App) {
    let text = app.global::<Billing>().get_seats_text();
    let digits: String = text.chars().filter(char::is_ascii_digit).take(6).collect();
    let seats = digits.parse().unwrap_or(0).min(MOST_SEATS);
    choose(app, |o| o.seats = seats);
}

fn chosen() -> Order {
    state(|s| {
        let gumroad = s.billing.offer.as_ref().is_some_and(|o| o.gumroad) && subscription(&s.vault.org).is_none();
        let order = &s.billing.order;
        Order { seats: extra(order, gumroad), ..order.clone() }
    })
}

fn send<T: Send + 'static>(
    app: &App,
    work: impl FnOnce(&Session, &str) -> Result<T, Failure> + Send + 'static,
    done: impl FnOnce(&App, T) + Send + 'static,
) {
    let page = app.global::<Billing>();
    if page.get_busy() {
        return;
    }
    let Some((session, team)) = target() else { return };
    page.set_busy(true);
    app.global::<Team>().set_error("".into());
    let (owner, id) = (Arc::downgrade(&session), team.clone());
    background(
        app,
        move || work(&session, &team),
        move |app, result| {
            app.global::<Billing>().set_busy(false);
            if !same_place(app, &owner, &id) {
                return;
            }
            match result {
                Ok(value) => done(app, value),
                Err(e) => refused(app, e),
            }
        },
    );
}

fn act(app: &App, work: impl FnOnce(&Session, &str) -> Result<(), Failure> + Send + 'static, text: &'static str) {
    send(app, work, move |app, ()| {
        toast(app, &t(text));
        folders::reload(app, None);
    });
}

fn visit(app: &App, url: &str) {
    if !browser::open(url) {
        app.global::<Team>().set_error(errors::text(&Failure::Code(400, "billing_unavailable".into())).into());
    }
}

fn apply(app: &App) {
    let (order, usd) = (chosen(), in_dollars());
    if !app.global::<Billing>().get_live() {
        return send(
            app,
            move |session, team| session.checkout(team, &order, usd),
            |app, url| {
                state(|s| {
                    let plan = s.vault.org.plan.as_ref().map(|p| p.plan.clone()).unwrap_or_default();
                    s.billing.paying = Some((Instant::now(), plan));
                });
                visit(app, &url);
            },
        );
    }
    send(
        app,
        move |session, team| session.preview_plan(team, &order, usd),
        |app, preview| {
            let amount = preview.amount.parse::<f64>().unwrap_or(0.);
            let currency = if preview.currency.is_empty() { "USD" } else { &preview.currency };
            let text = if amount > 0. { tf("bill.changeCharge", &[("sum", &charge(amount, currency))]) } else { t("bill.changeFree") };
            ask(app, "plan-change", "bill.changeTitle", text, "bill.changeConfirm");
        },
    );
}

fn ask(app: &App, kind: &str, title: &str, text: String, action: &str) {
    let ask = Ask { shown: true, title: t(title).into(), text: text.into(), action: t(action).into(), kind: kind.into(), ..Ask::default() };
    app.set_ask(ask);
}

fn ask_cancel(app: &App) {
    let next = state(|s| subscription(&s.vault.org).and_then(|b| b.next_billed_at));
    let date = next.map_or_else(|| "—".into(), |at| dates::day(&at));
    ask(app, "plan-cancel", "bill.cancelTitle", tf("bill.cancelText", &[("date", &date)]), "bill.cancel");
}

pub fn change(app: &App) {
    let (order, usd) = (chosen(), in_dollars());
    act(app, move |session, team| session.change_plan(team, &order, usd), "bill.changed");
}

pub fn cancel(app: &App) {
    act(app, |session, team| session.cancel_plan(team), "bill.cancelDone");
}

pub fn returned(app: &App) {
    let due = state(|s| {
        let now = s.vault.org.plan.as_ref().map(|p| p.plan.clone()).unwrap_or_default();
        let (at, before) = s.billing.paying.as_mut()?;
        if *before != now {
            s.billing.paying = None;
            return None;
        }
        (at.elapsed() > LOOK_AGAIN).then(|| *at = Instant::now())
    });
    if due.is_some() && app.get_section() == TEAM {
        folders::reload(app, None);
    }
}
