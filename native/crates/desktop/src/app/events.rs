use crate::app::bind::bind;
use crate::app::feedback::toast;
use crate::app::state::{state, SEARCH};
use crate::features::auth::{lock, quick_edited, quick_unlock, sign_in};
use crate::features::editor::{
    add_item, cancel_edit, change_row, change_tags, edit_item, edited, editing, generate, look_tags, pick_tag, save, show_draft,
    show_passkeys, show_rows,
};
use crate::features::items::actions::{ask_remove, copy_field, event, favorite};
use crate::features::items::detail::{open_item, show_notes, toggle_field};
use crate::features::items::list::show_items;
use crate::features::navigation::{find, go, home, open_view, soon_text};
use crate::features::preferences::set_locale;
use crate::features::sidebar::{open_row, toggle};
use crate::features::teams::pick_team;
use crate::features::{
    access, accounts, approvals, billing, folders, gate, log, mini, moves, offline, promo, recover, report, requests, settings, team, tour,
    trash,
};
use crate::platform::window;
use crate::{App, Gen, Settings, Tags};
use slint::{CloseRequestResponse, ComponentHandle, SharedString};

fn close(app: &App) {
    if app.get_compact() {
        return mini::close(app);
    }
    window::close(app, state(|s| s.tray.is_some() && s.config.close_to_tray));
}

pub fn wire(app: &App) {
    macro_rules! on {
        ($register:ident, $f:expr $(, $arg:ident)?) => {
            let weak = app.as_weak();
            app.$register(move |$($arg)?| {
                if let Some(app) = weak.upgrade() {
                    #[allow(clippy::redundant_closure_call)]
                    $f(&app $(, &$arg)?);
                }
            });
        };
    }
    let page = app.global::<Settings>();
    macro_rules! page {
        ($register:ident, $f:path) => {
            let weak = app.as_weak();
            page.$register(move || {
                if let Some(app) = weak.upgrade() {
                    $f(&app);
                }
            });
        };
        ($register:ident, $f:path, $arg:ident) => {
            let weak = app.as_weak();
            page.$register(move |$arg| {
                if let Some(app) = weak.upgrade() {
                    $f(&app, &$arg);
                }
            });
        };
    }
    page!(on_begin, settings::begin, mode);
    page!(on_cancel, settings::cancel);
    page!(on_submit, settings::submit);
    page!(on_copy_secrets, settings::copy_secrets);
    page!(on_save_secrets, settings::save_secrets);
    page!(on_print_secrets, settings::print_secrets);
    page!(on_key_next, settings::key_next);
    page!(on_key_back, settings::key_back);
    page!(on_export, settings::export);
    let weak = app.as_weak();
    page.on_pick_format(move |n| {
        if let Some(app) = weak.upgrade() {
            settings::pick_format(&app, n);
        }
    });
    page!(on_choose_file, settings::choose_file);
    page!(on_unlock_file, settings::unlock_file);
    page!(on_cancel_file, settings::cancel_file);
    page!(on_import, settings::import);
    let weak = app.as_weak();
    page.on_pick_place(move |n| {
        if let Some(app) = weak.upgrade() {
            settings::pick_place(&app, n);
        }
    });
    page!(on_switch, settings::switch, what);
    page.on_quit(|| {
        let _ = slint::quit_event_loop();
    });
    page!(on_done, settings::done);
    let weak = app.as_weak();
    page.on_pick_wait(move |n| {
        if let Some(app) = weak.upgrade() {
            settings::pick_wait(&app, n);
        }
    });
    let weak = app.as_weak();
    page.on_pick_policy(move |n| {
        if let Some(app) = weak.upgrade() {
            settings::pick_policy(&app, n);
        }
    });
    let weak = app.as_weak();
    page.on_pick_method(move |n| {
        if let Some(app) = weak.upgrade() {
            settings::pick_method(&app, n);
        }
    });
    page!(on_choose_photo, settings::choose_photo);
    page!(on_remove_photo, settings::remove_photo);
    page!(on_grab_photo, settings::grab_photo);
    page!(on_cancel_photo, settings::cancel_photo);
    page!(on_save_photo, settings::save_photo);
    page!(on_connect_telegram, settings::connect_telegram);
    page!(on_unlink_telegram, settings::unlink_telegram);
    page!(on_open_telegram, settings::open_telegram);
    let weak = app.as_weak();
    page.on_drag_photo(move |x, y| {
        if let Some(app) = weak.upgrade() {
            settings::drag_photo(&app, x, y);
        }
    });
    let weak = app.as_weak();
    page.on_zoom_photo(move |zoom| {
        if let Some(app) = weak.upgrade() {
            settings::zoom_photo(&app, zoom);
        }
    });
    page!(on_pin_edited, settings::pin_edited);
    page!(on_cancel_method, settings::cancel_method);
    page!(on_confirm_method, settings::confirm_method);
    page!(on_open, settings::open, section);
    page!(on_open_tab, settings::open_tab, tab);
    page!(on_pick_theme, settings::pick_theme, theme);
    page!(on_password_edited, settings::password_edited);
    page!(on_change_password, settings::change_password);
    page!(on_revoke, settings::end_device, id);
    page!(on_note_start, settings::start_note, id);
    page!(on_note_save, settings::save_note);
    page!(on_note_cancel, settings::cancel_note);
    page!(on_revoke_others, settings::ask_end_others);
    report::wire(app);
    team::wire(app);
    log::wire(app);
    mini::wire(app);
    billing::wire(app);
    promo::wire(app);
    tour::wire(app);
    accounts::wire(app);
    offline::wire(app);
    recover::wire(app);
    moves::wire(app);
    access::wire(app);
    requests::wire(app);
    approvals::wire(app);
    on!(on_cancel_pending, approvals::cancel_pending);
    on!(on_checked, report::ask_checked);
    on!(on_retry_gate, gate::retry);
    on!(on_sign_in, sign_in);
    on!(on_quick_unlock, quick_unlock);
    on!(on_quick_edited, quick_edited);
    on!(on_step_back, |app: &App| {
        state(|s| s.without_key = false);
        app.set_step("".into());
        app.set_code("".into());
        app.set_login_error("".into());
    });
    on!(
        on_browse,
        |_: &App, path: &SharedString| {
            let _ = webbrowser::open(&passtuck_api::page(path));
        },
        path
    );
    on!(on_set_locale, |app: &App, id: &SharedString| set_locale(app, id), id);
    on!(on_lock, lock);
    on!(on_toggle, |app: &App, id: &SharedString| toggle(app, id), id);
    on!(on_open_row, open_row, row);
    on!(on_go, |app: &App, id: &SharedString| go(app, id), id);
    on!(on_open_item, |app: &App, id: &SharedString| open_item(app, id), id);
    on!(on_filter_edited, |app: &App| {
        show_items(app);
        app.invoke_reset_list();
    });
    on!(on_find_edited, find);
    on!(on_find_cancelled, home);
    on!(on_copy_field, |app: &App, key: &SharedString| copy_field(app, key), key);
    on!(on_toggle_field, |app: &App, key: &SharedString| toggle_field(app, key), key);
    on!(on_show_notes, show_notes);
    on!(on_open_site, |app: &App| {
        event(app, "open", "url");
        let _ = webbrowser::open(app.get_detail().site.as_str());
    });
    on!(on_favorite, favorite);
    on!(on_remove_item, ask_remove);
    on!(on_answered, folders::answered);
    on!(on_submit_form, folders::submit);
    on!(on_remove_folder, folders::remove_open);
    on!(on_restore, trash::restore);
    on!(on_purge, trash::ask_purge);
    on!(on_shaped, window::shape);
    let weak = app.as_weak();
    app.on_act(move |what, row| {
        if let Some(app) = weak.upgrade() {
            folders::act(&app, &what, &row);
        }
    });
    on!(on_open_folder, |app: &App| {
        let found = state(|s| s.current().map(|(f, i)| (f.id.clone(), i.id.clone())));
        if let Some((folder, item)) = found {
            open_view(app, &folder);
            open_item(app, &item);
        }
    });
    on!(
        on_pick_tag,
        |app: &App, tag: &SharedString| {
            if app.get_compact() {
                return mini::search_for(app, &format!("#{tag}"));
            }
            app.set_find(format!("#{tag}").into());
            open_view(app, SEARCH);
        },
        tag
    );
    on!(on_pick_team, |app: &App, id: &SharedString| pick_team(app, id), id);
    let not_yet = |app: &App| toast(app, soon_text().1);
    on!(on_soon, not_yet);
    on!(on_edit_item, edit_item);
    on!(on_add_item, add_item);
    on!(on_new_team, |app: &App| folders::open_form(app, "org", "", "ws.newOrg", "", None));
    let tags = app.global::<Tags>();
    bind!(app, tags.on_look, |typed| look_tags(app, &typed));
    bind!(app, tags.on_pick, |tag| pick_tag(app, &tag));
    on!(on_cancel_edit, cancel_edit);
    on!(on_save, save);
    on!(
        on_pick_type,
        |app: &App, kind: &SharedString| {
            editing(|e| e.kind = kind.as_str().into());
            show_rows(app);
            show_draft(app);
        },
        kind
    );
    on!(on_name_edited, show_draft);
    on!(on_edited, |app: &App, n: &i32| edited(app, *n), n);
    on!(
        on_toggle_edit,
        |app: &App, n: &i32| change_row(app, *n, |e, row| {
            if !e.shown.remove(row.key.as_str()) {
                e.shown.insert(row.key.as_str().into());
            }
        }),
        n
    );
    on!(
        on_generate,
        |app: &App, n: &i32| {
            generate(app, &Gen { length: 20, lower: true, upper: true, digits: true, symbols: true, ..Gen::default() });
            change_row(app, *n, |e, row| e.generator = if row.generator { None } else { Some(row.key.as_str().into()) });
        },
        n
    );
    on!(on_gen_changed, generate, options);
    on!(
        on_gen_use,
        |app: &App, n: &i32| change_row(app, *n, |e, row| {
            e.put(row.key.as_str(), app.get_gen().value.into());
            e.shown.insert(row.key.as_str().into());
            e.generator = None;
        }),
        n
    );
    on!(on_add_tag, |app: &App| {
        let raw = app.get_edit_tag();
        if !raw.is_empty() {
            app.set_edit_tag("".into());
            app.global::<Tags>().set_hints(slint::ModelRc::default());
            change_tags(app, |e| {
                e.add_tag(&raw);
            });
        }
    });
    on!(on_tag_edited, |app: &App| {
        if app.get_edit_tag().contains(',') {
            app.invoke_add_tag();
        }
    });
    on!(
        on_drop_tag,
        |app: &App, n: &i32| change_tags(app, |e| {
            if (*n as usize) < e.tags.len() {
                e.tags.remove(*n as usize);
            }
        }),
        n
    );
    on!(
        on_drop_passkey,
        |app: &App, id: &SharedString| {
            editing(|e| e.dropped.insert(id.as_str().into()));
            show_passkeys(app);
            show_draft(app);
        },
        id
    );
    on!(on_move_item, moves::ask);
    on!(on_move_to, |app: &App, id: &SharedString| moves::to(app, id), id);
    on!(on_drag, window::drag);
    on!(on_minimize, |app: &App| app.window().set_minimized(true));
    on!(on_maximize, |app: &App| app.window().set_maximized(!app.window().is_maximized()));
    on!(on_quit, close);
    let weak = app.as_weak();
    app.window().on_close_requested(move || {
        if let Some(app) = weak.upgrade() {
            close(&app);
        }
        CloseRequestResponse::KeepWindowShown
    });
}
