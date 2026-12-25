use crate::features::{mini, updates};
use crate::i18n::t;
use crate::{App, Tray};
use slint::ComponentHandle;

pub fn show_language(tray: &Tray) {
    tray.set_open_text(t("tray.open").into());
    tray.set_full_text(t("mini.expand").into());
    tray.set_quit_text(t("desk.quit").into());
}

pub fn create(app: &App) -> Option<Tray> {
    let tray = Tray::new().ok()?;
    tray.set_name(if cfg!(target_os = "macos") { "" } else { "Passtuck" }.into());
    show_language(&tray);
    let weak = app.as_weak();
    tray.on_open(move || {
        if let Some(app) = weak.upgrade() {
            mini::open(&app, true);
        }
    });
    let weak = app.as_weak();
    tray.on_full(move || {
        if let Some(app) = weak.upgrade() {
            mini::expand(&app);
        }
    });
    let weak = app.as_weak();
    tray.on_update(move || {
        if let Some(app) = weak.upgrade() {
            updates::from_tray(&app);
        }
    });
    tray.on_quit(|| {
        let _ = slint::quit_event_loop();
    });
    Some(tray)
}
