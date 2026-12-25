use crate::client::Session;
use crate::error::Result;
use passtuck_core::billing::{Catalog, Order, Promo};
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Clone, Default)]
pub struct Offer {
    pub catalog: Catalog,
    pub gumroad: bool,
    pub promo: Option<Promo>,
}

#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub struct Preview {
    pub amount: String,
    pub currency: String,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Provider {
    provider: String,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Mine {
    promo: Option<Promo>,
}

fn link(reply: &Value) -> String {
    reply["url"].as_str().unwrap_or_default().into()
}

impl Session {
    pub fn offer(&self) -> Result<Offer> {
        let catalog = self.get("/api/plans")?;
        let provider: Provider = self.get("/api/billing/config").unwrap_or_default();
        Ok(Offer { catalog, gumroad: provider.provider == "gumroad", promo: self.promo()? })
    }

    pub fn promo(&self) -> Result<Option<Promo>> {
        let mine: Mine = self.get("/api/promo")?;
        Ok(mine.promo.filter(|p| p.used_at.is_none()))
    }

    pub fn decline_promo(&self) -> Result<()> {
        self.send("DELETE", "/api/promo", json!({})).map(drop)
    }

    fn billing(&self, action: &str, body: Value) -> Result<Value> {
        self.send("POST", &format!("/api/billing/{action}"), body)
    }

    pub fn checkout(&self, team: &str, order: &Order, dollars: bool) -> Result<String> {
        self.billing("checkout", ordered(team, order, dollars, false)).map(|r| link(&r))
    }

    pub fn preview_plan(&self, team: &str, order: &Order, dollars: bool) -> Result<Preview> {
        let reply = self.billing("change", ordered(team, order, dollars, true))?;
        Ok(serde_json::from_value(reply).unwrap_or_default())
    }

    pub fn change_plan(&self, team: &str, order: &Order, dollars: bool) -> Result<()> {
        self.billing("change", ordered(team, order, dollars, false)).map(drop)
    }

    pub fn cancel_plan(&self, team: &str) -> Result<()> {
        self.billing("cancel", json!({ "orgId": team })).map(drop)
    }

    pub fn resume_plan(&self, team: &str) -> Result<()> {
        self.billing("resume", json!({ "orgId": team })).map(drop)
    }

    pub fn billing_page(&self, team: &str) -> Result<String> {
        self.billing("portal", json!({ "orgId": team })).map(|r| link(&r))
    }
}

fn ordered(team: &str, order: &Order, dollars: bool, preview: bool) -> Value {
    let mut body = json!({
        "orgId": team,
        "plan": order.plan,
        "period": order.period,
        "seats": order.seats,
        "currency": if dollars { "USD" } else { "" },
    });
    if preview {
        body["preview"] = true.into();
    }
    body
}
