use crate::app::state::state;
use crate::features::offline;
use crate::App;
use slint::ComponentHandle;

pub fn background<T: Send + 'static>(app: &App, work: impl FnOnce() -> T + Send + 'static, done: impl FnOnce(&App, T) + Send + 'static) {
    let (weak, epoch) = (app.as_weak(), state(|s| s.epoch));
    std::thread::spawn(move || {
        let result = work();
        let _ = weak.upgrade_in_event_loop(move |app| {
            if state(|s| s.epoch) == epoch {
                done(&app, result);
            }
            offline::look(&app);
        });
    });
}
