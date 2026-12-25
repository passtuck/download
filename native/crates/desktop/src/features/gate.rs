use crate::app::state::state;
use crate::features::{folders, mini, settings};
use crate::i18n::tf;
use crate::App;
use passtuck_core::vault::Gate;

pub const GATE: &str = "gate";

pub fn closed() -> bool {
    state(|s| s.vault.gate != Gate::Open)
}

pub fn rest(app: &App) {
    let (gate, team) = state(|s| (s.vault.gate, s.vault.org.name.clone()));
    let (kind, text) = match gate {
        Gate::Open => {
            app.set_section("home".into());
            if app.get_compact() && app.get_signed_in() {
                mini::begin(app);
            }
            return;
        }
        Gate::TwoFactor => ("twofa", "gate.tfaText"),
        Gate::Pending => ("pending", "gate.pendingText"),
    };
    if app.get_section() != GATE {
        settings::clear(app);
    }
    app.set_gate(kind.into());
    app.set_gate_text(tf(text, &[("org", &team)]).into());
    app.set_section(GATE.into());
}

pub fn retry(app: &App) {
    folders::reload(app, None);
}
