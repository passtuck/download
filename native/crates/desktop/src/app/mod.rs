pub mod bind;
pub mod events;
pub mod feedback;
pub mod state;
pub mod tasks;
pub mod tray;

use crate::app::events::wire;
use crate::app::state::state;
use crate::features::auth::show_quick;
use crate::features::items::clipboard::clear_clipboard;
use crate::features::preferences::{follow_system_theme, set_theme, show_account, show_language};
use crate::features::{arrival, mini, pictures, settings, updates};
use crate::i18n::{self, Lang};
use crate::platform::autostart::launched_hidden;
use crate::platform::instance::Instance;
use crate::platform::window::Dragged;
use crate::platform::{config, copies, system, window};
use crate::App;
use slint::ComponentHandle;

pub fn run() -> Result<(), slint::PlatformError> {
    let Some(instance) = Instance::claim() else { return Ok(()) };
    let config = arrival::from_electron(config::load(), !config::exists());
    copies::enable(config.offline);
    let hidden = launched_hidden() && config.start_hidden;
    i18n::set(Lang::parse(&config.locale).unwrap_or(Lang::En));
    system::prepare()?;
    let app = App::new()?;
    show_language(&app);
    set_theme(&app, Some(config.theme.as_str()).filter(|t| !t.is_empty()));
    if !config.email.is_empty() {
        show_account(&app, &config.email);
    }
    state(|s| s.config = config);
    wire(&app);
    pictures::wire(&app);
    window::shape(&app);
    window::attach(
        &app,
        follow_system_theme,
        crate::features::auth::active,
        |app, file| match file {
            Dragged::Over(over) => settings::hover_file(app, over),
            Dragged::Dropped(path) => settings::drop_file(app, path),
        },
        mini::lost_focus,
    );
    let weak = app.as_weak();
    instance.listen(move || {
        let _ = weak.upgrade_in_event_loop(|app| mini::open(&app, false));
    });
    let weak = app.as_weak();
    system::on_reopen(move || {
        let _ = weak.upgrade_in_event_loop(|app| mini::open(&app, false));
    });
    let tray = tray::create(&app);
    state(|s| s.tray = tray);
    updates::wire(&app);
    #[cfg(feature = "bench")]
    crate::dev::bench::start(&app);
    if !hidden && cfg!(feature = "bench") {
        app.show()?;
    } else if !hidden {
        mini::open(&app, false);
    }
    show_quick(&app, true);
    slint::run_event_loop_until_quit()?;
    let tray = state(|s| s.tray.take());
    drop(tray);
    clear_clipboard();
    let (session, others) = state(|s| (s.session.take(), std::mem::take(&mut s.others)));
    let open: Vec<_> = session.into_iter().chain(others.into_iter().map(|o| o.session)).collect();
    std::thread::scope(|all| {
        for session in &open {
            all.spawn(|| session.sign_out());
        }
    });
    updates::finish();
    Ok(())
}
