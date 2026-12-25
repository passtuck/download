use crate::app::feedback::toast;
use crate::app::state::state;
use crate::features::offline;
use crate::features::pictures::use_icons;
use crate::i18n::{t, tf};
use crate::platform::{autostart, config, copies};
use crate::{App, Settings};
use slint::ComponentHandle;

pub(super) fn show_desktop(app: &App) {
    let page = app.global::<Settings>();
    let config = state(|s| s.config.clone());
    page.set_launch(autostart::enabled());
    page.set_start_hidden(config.start_hidden);
    page.set_offline(config.offline);
    page.set_to_tray(config.close_to_tray);
    page.set_desktop_version(tf("desk.version", &[("version", env!("CARGO_PKG_VERSION"))]).into());
}

pub fn switch(app: &App, what: &str) {
    if what == "launch" {
        autostart::set(!autostart::enabled());
    } else {
        state(|s| {
            let value = match what {
                "hidden" => &mut s.config.start_hidden,
                "offline" => &mut s.config.offline,
                "icons" => &mut s.config.site_icons,
                _ => &mut s.config.close_to_tray,
            };
            *value = !*value;
            config::save(&s.config);
        });
    }
    if what == "offline" {
        let on = state(|s| s.config.offline);
        if !copies::enable(on) {
            toast(app, &t("err.storage"));
        }
        if on {
            offline::sync_soon(app);
        }
    }
    if what == "icons" {
        let on = state(|s| s.config.site_icons);
        app.global::<Settings>().set_site_icons(on);
        return use_icons(app, on);
    }
    show_desktop(app);
}
