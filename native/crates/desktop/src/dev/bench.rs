use crate::App;
use slint::platform::WindowEvent;
use slint::{ComponentHandle, LogicalSize, Model, Timer, TimerMode};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::io::Write;
use std::time::{Duration, Instant};

fn say(text: &str) {
    println!("{text}");
    let _ = std::io::stdout().flush();
}

fn shot(app: &App, name: &str) {
    let Ok(dir) = std::env::var("PASSTUCK_BENCH_OUT") else { return };
    let Ok(pixels) = app.window().take_snapshot() else { return say("snapshot failed") };
    let file = std::fs::File::create(format!("{dir}/{name}.png")).unwrap();
    let mut encoder = png::Encoder::new(file, pixels.width(), pixels.height());
    encoder.set_color(png::ColorType::Rgba);
    encoder.write_header().unwrap().write_image_data(pixels.as_bytes()).unwrap();
}

struct Script {
    steps: VecDeque<String>,
    since: Instant,
}

thread_local! {
    static TIMER: Timer = Timer::default();
    static SCRIPT: RefCell<Option<Script>> = const { RefCell::new(None) };
}

fn press(app: &App, key: &str) {
    let text = slint::SharedString::from(key);
    app.window().dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    app.window().dispatch_event(WindowEvent::KeyReleased { text });
}

fn tree_row(app: &App, name: &str) -> Option<crate::TreeRow> {
    app.get_tree().iter().find(|r| r.name == name)
}

fn run(app: &App, step: &str, waited: Duration) -> bool {
    let (word, rest) = step.split_once(' ').unwrap_or((step, ""));
    match word {
        "wait" => return waited > Duration::from_millis(rest.parse().unwrap()),
        "login" => {
            app.set_email("a@b.c".into());
            app.set_master(rest.into());
            app.invoke_sign_in();
        }
        "account" => {
            let parts: Vec<_> = rest.split('|').collect();
            app.set_known("".into());
            app.set_email(parts[0].into());
            app.set_master(parts[1].into());
            app.set_secret_key(parts[2].into());
            app.invoke_sign_in();
        }
        "settle" => {
            if !app.get_busy().is_empty() {
                return false;
            }
            say(&format!("{rest}: signed={} step={:?} error={:?}", app.get_signed_in(), app.get_step(), app.get_login_error()));
        }
        "signed" => {
            if !app.get_signed_in() {
                return false;
            }
            say(&format!("login {}", waited.as_millis()));
        }
        "items" => {
            if app.get_items().row_count() != rest.parse::<usize>().unwrap() {
                return false;
            }
            say(&format!("open {}", waited.as_millis()));
        }
        "toggle" => app.invoke_toggle(tree_row(app, rest).expect(step).id),
        "open" => app.invoke_open_row(tree_row(app, rest).expect(step)),
        "item" => {
            app.set_reading(true);
            app.invoke_open_item(app.get_items().iter().find(|i| i.name.contains(rest)).expect(step).id);
        }
        "show" => app.invoke_toggle_field(rest.into()),
        "notes" => app.invoke_show_notes(),
        "delete" => app.invoke_remove_item(),
        "answer" => app.invoke_answered(),
        "favorite" => app.invoke_favorite(),
        "copy" => app.invoke_copy_field(rest.into()),
        "team" => app.invoke_pick_team(app.get_teams().iter().find(|t| t.name == rest).expect(step).id),
        "locale" => app.invoke_set_locale(rest.into()),
        "act" => {
            let (what, name) = rest.split_once(' ').unwrap();
            let row = tree_row(app, name).unwrap_or_default();
            app.invoke_act(what.into(), row);
        }
        "form" => {
            app.set_form_name(rest.into());
            app.invoke_submit_form();
        }
        "group" => app.set_form_group(rest.parse().unwrap()),
        "restore" => app.invoke_restore(),
        "purge" => app.invoke_purge(),
        "hover" => {
            let (x, y) = rest.split_once(' ').unwrap();
            app.window().dispatch_event(WindowEvent::PointerMoved {
                position: slint::LogicalPosition::new(x.parse().unwrap(), y.parse().unwrap()),
            });
        }
        "idle" => crate::features::auth::watch_idle(app, std::time::Duration::from_millis(rest.parse().unwrap())),
        "begin" => app.global::<crate::Settings>().invoke_begin(rest.into()),
        "submit" => {
            let page = app.global::<crate::Settings>();
            let (password, code) = rest.split_once('|').unwrap();
            page.set_current(password.into());
            page.set_code(code.into());
            page.invoke_submit();
        }
        "totp" => {
            let page = app.global::<crate::Settings>();
            let mut parts = rest.split('|');
            let (password, ahead) = (parts.next().unwrap(), parts.next().unwrap().parse::<u64>().unwrap());
            thread_local!(static KEY: std::cell::RefCell<String> = std::cell::RefCell::default());
            if !page.get_manual().is_empty() {
                KEY.set(page.get_manual().into());
            }
            let seconds = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() + ahead;
            let totp = passtuck_core::security::totp::Totp::parse(&KEY.with_borrow(Clone::clone)).unwrap();
            page.set_current(password.into());
            page.set_code(totp.code_at(seconds).into());
            page.invoke_submit();
        }
        "protection" => {
            let page = app.global::<crate::Settings>();
            say(&format!(
                "totp={} policy={} left={:?} recovery={:?} mode={:?} error={:?} message={:?}",
                page.get_totp(),
                page.get_policy(),
                page.get_codes_left(),
                page.get_recovery(),
                page.get_mode(),
                page.get_error(),
                page.get_message()
            ));
        }
        "secrets" => {
            let page = app.global::<crate::Settings>();
            let list: Vec<_> = page.get_secrets().iter().map(String::from).collect();
            say(&format!("secrets mode={} manual={} {}", page.get_mode(), page.get_manual(), list.join(" ")));
        }
        "tour" => app.invoke_set_locale(rest.into()),
        "poke" => {
            run(app, rest, waited);
            let size = app.window().size().to_logical(app.window().scale_factor());
            for n in 0..96 {
                let position =
                    slint::LogicalPosition::new(size.width * (n % 12) as f32 / 12. + 9., size.height * (n / 12) as f32 / 8. + 9.);
                app.window().dispatch_event(WindowEvent::PointerMoved { position });
            }
        }
        "key-next" => app.global::<crate::Settings>().invoke_key_next(),
        "saved" => app.global::<crate::Settings>().set_saved(true),
        "key-tail" => {
            let page = app.global::<crate::Settings>();
            let last = page.get_secrets().iter().last().unwrap();
            page.set_code(if rest.is_empty() { last.trim_start_matches('-').into() } else { rest.into() });
        }
        "current" => app.global::<crate::Settings>().set_current(rest.into()),
        "cancel-box" => app.global::<crate::Settings>().invoke_cancel(),
        "format" => app.global::<crate::Settings>().invoke_pick_format(rest.parse().unwrap()),
        "file" => crate::features::settings::read_file(app, rest.into()),
        "file-over" => crate::features::settings::hover_file(app, rest == "1"),
        "unlock" => {
            app.global::<crate::Settings>().set_current(rest.into());
            app.global::<crate::Settings>().invoke_unlock_file();
        }
        "file-step" => {
            let page = app.global::<crate::Settings>();
            if page.get_busy() {
                return false;
            }
            say(&format!("file {:?} {:?} error={:?}", page.get_file_step(), page.get_file_info(), page.get_error()));
        }
        "cancel-file" => app.global::<crate::Settings>().invoke_cancel_file(),
        "place" => app.global::<crate::Settings>().invoke_pick_place(rest.parse().unwrap()),
        "new-folder" => app.global::<crate::Settings>().set_new_folder(rest.into()),
        "import" => app.global::<crate::Settings>().invoke_import(),
        "imported" => {
            if app.get_section() == "settings" && app.global::<crate::Settings>().get_error().is_empty() {
                return false;
            }
            say(&format!("imported {} ms {:?} {:?}", waited.as_millis(), app.get_toast(), app.get_folder().name));
        }
        "switch" => app.global::<crate::Settings>().invoke_switch(rest.into()),
        "close" => app.invoke_quit(),
        "method" => app.global::<crate::Settings>().invoke_pick_method(rest.parse().unwrap()),
        "confirm" => {
            let page = app.global::<crate::Settings>();
            let parts: Vec<_> = rest.split('|').collect();
            page.set_pin(parts[0].into());
            page.set_pin_repeat(parts[1].into());
            page.invoke_pin_edited();
            page.set_current(parts[2].into());
            page.invoke_confirm_method();
        }
        "page" => {
            let page = app.global::<crate::Settings>();
            if page.get_busy() {
                return false;
            }
            say(&format!(
                "{rest}: method={} asking={} error={:?} message={:?}",
                page.get_method(),
                page.get_asking(),
                page.get_error(),
                page.get_message()
            ));
        }
        "digits" => {
            app.set_code(rest.into());
            app.invoke_quick_edited();
            app.invoke_quick_unlock();
        }
        "other" => app.global::<crate::Accounts>().invoke_choose(false),
        "lock-state" => say(&format!(
            "{rest}: signed={} quick={:?} known={:?} error={:?}",
            app.get_signed_in(),
            app.get_quick(),
            app.get_known(),
            app.get_login_error()
        )),
        "logo" => {
            app.global::<crate::Settings>().set_logo(true);
            crate::features::settings::read_photo(app, rest.into());
        }
        "photo" => crate::features::settings::read_photo(app, rest.into()),
        "photo-step" => {
            let page = app.global::<crate::Settings>();
            if !page.get_cropping() && page.get_error().is_empty() {
                return false;
            }
            say(&format!("{rest}: cropping={} error={:?}", page.get_cropping(), page.get_error()));
        }
        "zoom" => app.global::<crate::Settings>().invoke_zoom_photo(rest.parse().unwrap()),
        "drag" => {
            let (x, y) = rest.split_once(' ').unwrap();
            let page = app.global::<crate::Settings>();
            page.invoke_grab_photo();
            page.invoke_drag_photo(x.parse().unwrap(), y.parse().unwrap());
        }
        "save-photo" => app.global::<crate::Settings>().invoke_save_photo(),
        "remove-photo" => app.global::<crate::Settings>().invoke_remove_photo(),
        "telegram" => match rest {
            "on" => app.global::<crate::Settings>().invoke_connect_telegram(),
            _ => app.global::<crate::Settings>().invoke_unlink_telegram(),
        },
        "profile" => {
            let page = app.global::<crate::Settings>();
            if page.get_busy() {
                return false;
            }
            say(&format!(
                "{rest}: photo={:?} linked={} code={:?} text={:?} error={:?} message={:?}",
                app.get_photo(),
                page.get_tg_linked(),
                page.get_tg_code(),
                page.get_tg_text(),
                page.get_error(),
                page.get_message()
            ));
        }
        "reveal" => crate::platform::window::show(app),
        "export" => app.global::<crate::Settings>().invoke_export(),
        "retry" => app.invoke_sign_in(),
        "done" => app.global::<crate::Settings>().invoke_done(),
        "pick-wait" => app.global::<crate::Settings>().invoke_pick_wait(rest.parse().unwrap()),
        "pick-policy" => app.global::<crate::Settings>().invoke_pick_policy(rest.parse().unwrap()),
        "section" => app.global::<crate::Settings>().invoke_open(rest.into()),
        "issue" => app.global::<crate::Report>().invoke_pick(rest.parse().unwrap()),
        "rerun" => app.global::<crate::Report>().invoke_rerun(),
        "scanned" => {
            let page = app.global::<crate::Report>();
            if !page.get_ready() || page.get_scanning() {
                return false;
            }
            let rows: Vec<_> = app.get_items().iter().map(|r| r.name.to_string()).collect();
            say(&format!("report {:?} counts={:?} {rows:?}", app.get_folder().group, page.get_counts().iter().collect::<Vec<_>>()));
        }
        "rotate-ok" => app.invoke_checked(),
        "team-tab" => app.global::<crate::Team>().invoke_open_tab(rest.into()),
        "team-put" => {
            let page = app.global::<crate::Team>();
            let (key, value) = rest.split_once('=').unwrap();
            match key {
                "name" => page.set_name(value.into()),
                "description" => page.set_description(value.into()),
                "website" => page.set_website(value.into()),
                "contact" => page.set_contact(value.into()),
                "role" => page.set_new_role(value.into()),
                _ => page.set_add_email(value.into()),
            }
            page.invoke_edited(key.into());
        }
        "team-commit" => app.global::<crate::Team>().invoke_commit(rest.into()),
        "team-switch" => app.global::<crate::Team>().invoke_switch(rest.into()),
        "team-add" => app.global::<crate::Team>().invoke_add(),
        "team-new-role" => app.global::<crate::Team>().invoke_create_role(),
        "team-role" | "team-remove" | "team-report" => {
            let page = app.global::<crate::Team>();
            let (email, n) = rest.split_once(' ').unwrap_or((rest, "0"));
            let id = page.get_members().iter().find(|m| m.email == email).map(|m| m.id);
            let id = id.or_else(|| page.get_former().iter().find(|m| m.name == email).map(|m| m.id)).expect(step);
            match word {
                "team-role" => page.invoke_set_role(id, n.parse().unwrap()),
                "team-remove" => page.invoke_remove(id),
                _ => page.invoke_report(id),
            }
        }
        "perm" | "folder-perm" | "role-name" | "role-delete" => {
            let page = app.global::<crate::Team>();
            let (n, value) = rest.split_once(' ').unwrap_or((rest, ""));
            let id = page.get_roles().row_data(n.parse().unwrap()).expect(step).id;
            match word {
                "perm" => page.invoke_perm(id, value.into()),
                "folder-perm" => page.invoke_folder_perm(id, value.into()),
                "role-delete" => page.invoke_delete_role(id),
                _ => {
                    page.invoke_typing(id, value.into());
                    page.invoke_rename();
                }
            }
        }
        "team-mark" => app.global::<crate::Team>().invoke_mark("".into()),
        "team-close" => app.global::<crate::Team>().invoke_close_leaver(),
        "gate-say" => say(&format!(
            "section={} gate={} text={:?} nav={}",
            app.get_section(),
            app.get_gate(),
            app.get_gate_text(),
            app.get_nav().row_count()
        )),
        "team-idle" => {
            let page = app.global::<crate::Team>();
            if !page.get_loaded() || page.get_busy() {
                return false;
            }
        }
        "team-say" => {
            let page = app.global::<crate::Team>();
            let members: Vec<_> = page.get_members().iter().map(|m| format!("{}={}", m.email, m.role)).collect();
            let on = |r: crate::RoleRow| {
                let all = [r.people, r.folders, r.other, r.all];
                let on: Vec<String> = all.iter().flat_map(|l| l.iter()).filter(|p| p.on).map(|p| p.id.into()).collect();
                format!("{}{on:?}", r.name)
            };
            say(&format!(
                "team {:?} tab={} name={} site={} error={:?} message={:?} problem={:?} leaving={} left={} {members:?} {:?} ask={:?} toast={:?}",
                app.get_team().name,
                page.get_tab(),
                page.get_name(),
                page.get_website(),
                page.get_error(),
                page.get_message(),
                page.get_problem(),
                page.get_leaving(),
                page.get_leaver_left(),
                page.get_roles().iter().map(on).collect::<Vec<_>>(),
                app.get_ask().text,
                app.get_toast(),
            ));
        }
        "log-pick" => {
            let (what, n) = rest.split_once(' ').unwrap();
            app.global::<crate::Log>().invoke_pick(what.into(), n.parse().unwrap());
        }
        "log-day" => {
            let (side, n) = rest.split_once(' ').unwrap();
            app.global::<crate::Log>().invoke_calendar(side.into());
            app.global::<crate::Log>().invoke_pick_day(n.parse().unwrap());
        }
        "log-more" => app.global::<crate::Log>().invoke_show_more(),
        "log-idle" => {
            let page = app.global::<crate::Log>();
            if !page.get_loaded() || page.get_busy() {
                return false;
            }
        }
        "log-say" => {
            let page = app.global::<crate::Log>();
            say(&format!("log rows={} more={} error={:?}", page.get_rows().row_count(), page.get_more(), page.get_error()));
            for r in page.get_rows().iter().skip(1).take(rest.parse().unwrap()) {
                say(&format!("  {}|{}{}|{}", r.who, r.text, r.approved, r.info));
            }
        }
        "access" => app.global::<crate::Sharing>().invoke_open(),
        "access-restrict" => app.global::<crate::Sharing>().invoke_restrict(rest == "1"),
        "access-perm" => {
            let (n, perm) = rest.split_once(' ').unwrap();
            app.global::<crate::Sharing>().invoke_perm(n.parse().unwrap(), perm.into());
        }
        "access-revoke" => app.global::<crate::Sharing>().invoke_revoke(rest.parse().unwrap()),
        "access-pick" => {
            let page = app.global::<crate::Sharing>();
            let (name, n) = rest.rsplit_once(' ').unwrap_or((rest, "0"));
            let at = page.get_options().iter().position(|o| o.name == name).expect(step);
            page.invoke_pick(at as i32);
            page.set_duration(n.parse().unwrap());
        }
        "access-add" => app.global::<crate::Sharing>().invoke_add(),
        "access-close" => app.global::<crate::Sharing>().invoke_close(),
        "access-idle" => {
            let page = app.global::<crate::Sharing>();
            if !page.get_loaded() || page.get_busy() {
                return false;
            }
        }
        "access-say" => {
            let page = app.global::<crate::Sharing>();
            let row = |r: crate::GrantRow| {
                let on: Vec<String> = r.perms.iter().filter(|p| p.on).map(|p| p.id.into()).collect();
                format!("{} [{}|{}] {on:?}", r.name, r.info, r.side)
            };
            say(&format!(
                "access shown={} {:?} closed={} hint={:?} error={:?} {:?} options={:?} badges={:?}+{} restricted={}",
                page.get_shown(),
                page.get_title(),
                page.get_closed(),
                page.get_hint(),
                page.get_error(),
                page.get_rows().iter().map(row).collect::<Vec<_>>(),
                page.get_options().iter().map(|o| format!("{}{}", o.group, o.name)).collect::<Vec<_>>(),
                page.get_badges().iter().map(|b| format!("{}: {}", b.name, b.perms)).collect::<Vec<_>>(),
                page.get_hidden(),
                app.get_folder().restricted,
            ));
        }
        "promo" => {
            let page = app.global::<crate::Promo>();
            match rest {
                "open" => page.set_shown(true),
                "copy" => page.invoke_copy(),
                "use" => page.invoke_use(),
                "decline" => page.invoke_decline(),
                _ => say(&format!(
                    "promo code={} shown={} copied={} error={:?}",
                    page.get_code(),
                    page.get_shown(),
                    page.get_copied(),
                    page.get_error()
                )),
            }
        }
        "chg-pick" => app.global::<crate::Approvals>().invoke_pick(rest.parse().unwrap()),
        "chg-do" => {
            let page = app.global::<crate::Approvals>();
            match rest {
                "approve" => page.invoke_approve(),
                "rejecting" => page.set_rejecting(true),
                "reject" => page.invoke_reject(),
                "cancel" => page.invoke_cancel(),
                "open" => page.invoke_open(),
                "withdraw" => app.invoke_cancel_pending(),
                "reveal" => page.invoke_reveal(),
                text => {
                    page.set_comment(text.into());
                    page.invoke_typed();
                }
            }
        }
        "chg-ready" => {
            let page = app.global::<crate::Approvals>();
            if !page.get_ready() || page.get_busy() || app.get_loading() {
                return false;
            }
        }
        "chg-say" => {
            let page = app.global::<crate::Approvals>();
            let lines = |r: &crate::DiffRow| r.before.iter().collect::<Vec<_>>().join("|");
            say(&format!(
                "approvals section={} rows={:?} counts={:?} view={:?}/{:?} error={:?}/{:?} toast={:?} nav={:?} pending={:?} shown={} old={} comment={} diff={:?}",
                app.get_section(),
                app.get_items().iter().map(|i| format!("{} [{}] {}", i.name, i.tone, i.days)).collect::<Vec<_>>(),
                page.get_counts().iter().collect::<Vec<_>>(),
                page.get_view().name,
                page.get_view().tone,
                app.get_error(),
                page.get_error(),
                app.get_toast(),
                app.get_nav().iter().map(|n| n.count).collect::<Vec<_>>(),
                app.get_detail().pending,
                page.get_revealed(),
                crate::app::state::state(|s| s.approvals.is_some()),
                page.get_comment().chars().count(),
                page.get_rows().iter().map(|r| format!("{}: {} -> {}", r.label, lines(&r), r.after)).collect::<Vec<_>>(),
            ));
        }
        "requests" => app.global::<crate::Requests>().invoke_open(),
        "req-type" => app.global::<crate::Requests>().invoke_pick_type(rest.into()),
        "req-create" => {
            let page = app.global::<crate::Requests>();
            page.set_message(rest.into());
            page.invoke_create();
        }
        "req-idle" => {
            if app.global::<crate::Requests>().get_busy() {
                return false;
            }
        }
        "req-view" | "req-cancel" => {
            let page = app.global::<crate::Requests>();
            let id = page.get_rows().row_data(rest.parse().unwrap()).expect(step).id;
            if word == "req-view" {
                page.invoke_view(id);
            } else {
                page.invoke_cancel(id);
            }
        }
        "req-import" => app.global::<crate::Requests>().invoke_import(),
        "req-copy" => app.global::<crate::Requests>().invoke_copy(),
        "req-close" => app.global::<crate::Requests>().invoke_close(),
        "req-say" => {
            let page = app.global::<crate::Requests>();
            say(&format!(
                "requests shown={} preview={} link={} error={:?} {:?} {:?} comment={:?} {:?} toast={:?} count={}",
                page.get_shown(),
                page.get_preview(),
                page.get_link(),
                page.get_error(),
                page.get_rows().iter().map(|r| format!("{} [{}] {} {}", r.name, r.info, r.submitted, r.waiting)).collect::<Vec<_>>(),
                page.get_received(),
                page.get_comment(),
                page.get_entries().iter().map(|r| format!("{} [{}]", r.name, r.info)).collect::<Vec<_>>(),
                app.get_toast(),
                app.get_folder().submitted,
            ));
        }
        "tab" => app.global::<crate::Settings>().invoke_open_tab(rest.into()),
        "pick-theme" => app.global::<crate::Settings>().invoke_pick_theme(rest.into()),
        "revoke" => app.global::<crate::Settings>().invoke_revoke(rest.into()),
        "revoke-others" => app.global::<crate::Settings>().invoke_revoke_others(),
        "password" => {
            let page = app.global::<crate::Settings>();
            let parts: Vec<_> = rest.split('|').collect();
            page.set_current(parts[0].into());
            page.set_next(parts[1].into());
            page.set_repeat(parts[2].into());
            page.invoke_password_edited();
        }
        "change" => app.global::<crate::Settings>().invoke_change_password(),
        "settings" => {
            let page = app.global::<crate::Settings>();
            say(&format!(
                "settings section={} busy={} error={:?} message={:?} sessions={} signed={}",
                app.get_section(),
                page.get_busy(),
                page.get_error(),
                page.get_message(),
                page.get_sessions().row_count(),
                app.get_signed_in()
            ));
        }
        "closeform" => app.set_form(crate::Form::default()),
        "cancel" => app.set_ask(crate::Ask::default()),
        "menu" => app.set_menu(rest.into()),
        "go" => app.invoke_go(rest.into()),
        "update" => {
            let page = app.global::<crate::Updates>();
            match rest {
                "check" => page.invoke_check(),
                "tray" => crate::features::updates::from_tray(app),
                "auto" => page.invoke_switch_auto(),
                "install" => page.invoke_install(),
                "close" => page.set_prompt("".into()),
                "ready" | "latest" | "error" | "downloading" => return page.get_status() == rest,
                _ => say(&format!(
                    "{rest}: status={} text={:?} prompt={} supported={} auto={} percent={} detail={:?}",
                    page.get_status(),
                    page.get_text(),
                    page.get_prompt(),
                    page.get_supported(),
                    page.get_auto(),
                    page.get_percent(),
                    page.get_prompt_detail(),
                )),
            }
        }
        "offline" => {
            let page = app.global::<crate::Offline>();
            match rest {
                "on" => return page.get_on(),
                "off" => return !page.get_on(),
                "back" => return page.get_back(),
                "saved" => return page.get_saved(),
                "unsaved" => return !page.get_saved(),
                "leave" => page.invoke_leave(),
                "sign-in" => page.invoke_sign_in(),
                _ => say(&format!(
                    "{rest}: signed={} on={} back={} saved={} section={} items={} nav={} item={:?} fields={} quick={:?} toast={:?} error={:?}{:?}",
                    app.get_signed_in(),
                    page.get_on(),
                    page.get_back(),
                    page.get_saved(),
                    app.get_section(),
                    app.get_items().row_count(),
                    app.get_nav().row_count(),
                    app.get_item(),
                    app.get_fields().iter().map(|f| f.value.to_string()).collect::<Vec<_>>().join("|"),
                    app.get_quick(),
                    app.get_toast(),
                    app.get_error(),
                    app.get_login_error(),
                )),
            }
        }
        "add" => app.invoke_add_item(),
        "edit" => app.invoke_edit_item(),
        "type" => app.invoke_pick_type(rest.into()),
        "set" => {
            let (key, value) = rest.split_once('=').unwrap();
            let rows = app.get_edit_rows();
            let n = rows.iter().position(|r| r.key == key).expect(step);
            let mut row = rows.row_data(n).unwrap();
            row.value = value.into();
            rows.set_row_data(n, row);
            app.invoke_edited(n as i32);
            say(&format!("{key} is {:?}", rows.row_data(n).unwrap().value));
        }
        "generate" => {
            let n = app.get_edit_rows().iter().position(|r| r.kind == "password").unwrap() as i32;
            if rest == "use" {
                app.invoke_gen_use(n)
            } else {
                app.invoke_generate(n)
            }
        }
        "name" => {
            app.set_edit_name(rest.into());
            app.invoke_name_edited();
        }
        "tag" => {
            app.set_edit_tag(rest.into());
            app.invoke_add_tag();
        }
        "type-text" => rest.chars().for_each(|c| press(app, &c.to_string())),
        "key" => press(
            app,
            &slint::SharedString::from(match rest {
                "enter" => slint::platform::Key::Return,
                "tab" => slint::platform::Key::Tab,
                "left" => slint::platform::Key::LeftArrow,
                "right" => slint::platform::Key::RightArrow,
                "down" => slint::platform::Key::DownArrow,
                "back" => slint::platform::Key::Backspace,
                _ => slint::platform::Key::Escape,
            }),
        ),
        "press" | "release" => {
            let (x, y) = rest.split_once(' ').unwrap();
            let position = slint::LogicalPosition::new(x.parse().unwrap(), y.parse().unwrap());
            let button = slint::platform::PointerEventButton::Left;
            app.window().dispatch_event(WindowEvent::PointerMoved { position });
            app.window().dispatch_event(if word == "press" {
                WindowEvent::PointerPressed { position, button }
            } else {
                WindowEvent::PointerReleased { position, button }
            });
        }
        "hold" | "let" => {
            let text = slint::SharedString::from(if rest == "shift" { slint::platform::Key::Shift } else { slint::platform::Key::Control });
            app.window().dispatch_event(if word == "hold" { WindowEvent::KeyPressed { text } } else { WindowEvent::KeyReleased { text } });
        }
        "acc" => {
            let page = app.global::<crate::Accounts>();
            let (what, email) = rest.split_once(' ').unwrap_or((rest, ""));
            match what {
                "switch" => page.invoke_switch(email.into()),
                "forget" => page.invoke_forget(email.into()),
                "add" => page.invoke_add(),
                "pick" => page.invoke_choose(true),
                _ => {}
            }
            let marks: Vec<_> = page.get_others().iter().map(|o| format!("{}:{}", o.name, o.mark)).collect();
            let (open, session, folders) = crate::app::state::state(|s| (s.others.len(), s.session.is_some(), s.vault.folders.len()));
            say(&format!("acc signed={} account={} known={} picks={} others={marks:?} open={open} session={session} folders={folders} quick={} error={:?}", app.get_signed_in(), app.get_account(), app.get_known(), page.get_picks().row_count(), app.get_quick(), app.get_login_error()));
        }
        "guide" => {
            let page = app.global::<crate::Tour>();
            match rest {
                "start" => page.invoke_start(),
                "next" => page.invoke_next(),
                "back" => page.invoke_back(),
                "finish" => page.invoke_finish(),
                "protect" => page.invoke_protect(),
                "replay" => page.invoke_replay(),
                "hurry" => page.invoke_hurry(),
                "ready" => {
                    if !page.get_shown() || !page.get_played() || !page.get_typed() {
                        return false;
                    }
                }
                _ => say(&format!(
                    "guide {rest} shown={} title={:?} count={:?} section={:?} tab={:?} find={:?} mode={:?}",
                    page.get_shown(),
                    page.get_title(),
                    page.get_count(),
                    app.get_section(),
                    app.global::<crate::Settings>().get_tab(),
                    app.get_find(),
                    app.global::<crate::Settings>().get_mode()
                )),
            }
        }
        "rec" => {
            let page = app.global::<crate::Recover>();
            let (what, value) = rest.split_once(' ').unwrap_or((rest, ""));
            match what {
                "start" => page.invoke_start(),
                "email" => page.set_email(value.into()),
                "code" => page.set_code(value.into()),
                "next" => {
                    page.set_next(value.into());
                    page.invoke_edited();
                }
                "repeat" => page.set_repeat(value.into()),
                "check" => page.invoke_check(),
                "save" => page.invoke_save(),
                "cancel" => page.invoke_cancel(),
                "copy" => page.invoke_copy(),
                "download" => page.invoke_download(),
                "done" => page.invoke_done(),
                "ready" if page.get_busy() => return false,
                _ => {}
            }
            let new: String = page.get_lines().iter().map(String::from).collect();
            say(&format!(
                "rec {what} step={:?} busy={} email={} code={} next={} without={} error={:?} notice={:?} saved={} new={new} known={}",
                page.get_step(),
                page.get_busy(),
                page.get_email(),
                page.get_code().len(),
                page.get_next().len(),
                page.get_without(),
                page.get_error(),
                page.get_notice(),
                page.get_saved(),
                app.get_known()
            ));
        }
        "new-team" => app.invoke_new_team(),
        "hints" => say(&format!(
            "hints {:?} tags {:?} form={}",
            app.global::<crate::Tags>().get_hints().iter().collect::<Vec<_>>(),
            app.get_edit_tags().iter().collect::<Vec<_>>(),
            app.get_form().shown
        )),
        "picks" => {
            let (page, drag) = (app.global::<crate::Pick>(), app.global::<crate::Drag>());
            let marked = app.get_items().iter().filter(|r| r.picked).count();
            say(&format!(
                "picks {} marked {marked} item={} drag={} target={:?} form={} moving={}",
                page.get_count(),
                app.get_item(),
                drag.get_on(),
                drag.get_target(),
                app.get_form().shown,
                app.get_moving()
            ));
        }
        "click" => {
            let (x, y) = rest.split_once(' ').unwrap();
            let position = slint::LogicalPosition::new(x.parse().unwrap(), y.parse().unwrap());
            let button = slint::platform::PointerEventButton::Left;
            for event in [
                WindowEvent::PointerMoved { position },
                WindowEvent::PointerPressed { position, button },
                WindowEvent::PointerReleased { position, button },
            ] {
                app.window().dispatch_event(event);
            }
        }
        "wheel" => app.window().dispatch_event(WindowEvent::PointerScrolled {
            position: slint::LogicalPosition::new(600., 500.),
            delta_x: 0.,
            delta_y: rest.parse().unwrap(),
        }),
        "rows" => app.get_edit_rows().iter().for_each(|r| say(&format!("row {}={:?}", r.key, r.value))),
        "save" => app.invoke_save(),
        "move" => app.invoke_move_item(),
        "moveto" => {
            app.set_moving(false);
            app.invoke_move_to(app.get_targets().iter().find(|t| t.name == rest).expect(step).id);
        }
        "theme" => crate::features::preferences::set_theme(app, Some(rest)),
        "known" => app.global::<crate::Accounts>().invoke_choose(false),
        "find" => {
            app.set_find(rest.into());
            app.invoke_find_edited();
        }
        "filter" => {
            let start = Instant::now();
            app.set_filter(rest.into());
            app.invoke_filter_edited();
            say(&format!("filter-ms {} found {}", start.elapsed().as_millis(), app.get_items().row_count()));
        }
        "size" => {
            let (w, h) = rest.split_once(' ').unwrap();
            app.window().set_size(LogicalSize::new(w.parse().unwrap(), h.parse().unwrap()));
        }
        "shot" => shot(app, rest),
        "note" => {
            let page = app.global::<crate::Settings>();
            match rest.split_once(' ') {
                Some((n, text)) => {
                    let row = page.get_sessions().row_data(n.parse().unwrap()).unwrap();
                    page.invoke_note_start(row.id);
                    page.set_note(text.into());
                }
                None if rest == "save" => page.invoke_note_save(),
                None => page.invoke_note_cancel(),
            }
        }
        "plan-plan" => app.global::<crate::Billing>().invoke_pick_plan(rest.parse().unwrap()),
        "plan-period" => app.global::<crate::Billing>().invoke_pick_period(rest.parse().unwrap()),
        "plan-seats" => {
            app.global::<crate::Billing>().set_seats_text(rest.into());
            app.global::<crate::Billing>().invoke_seats_edited();
        }
        "plan-do" => {
            let page = app.global::<crate::Billing>();
            match rest {
                "apply" => page.invoke_apply(),
                "cancel" => page.invoke_cancel(),
                "resume" => page.invoke_resume(),
                "portal" => page.invoke_portal(),
                _ => page.invoke_pricing(),
            }
        }
        "plan-say" => {
            let page = app.global::<crate::Billing>();
            say(&format!(
                "plan {:?} ready={} busy={} live={} current={:?} note={:?} seats={} total={:?} extra={:?} same={} error={:?} toast={:?} ask={:?} lines={:?}",
                page.get_plan_label(),
                page.get_ready(),
                page.get_busy(),
                page.get_live(),
                page.get_current(),
                page.get_current_note(),
                page.get_seats_text(),
                page.get_total(),
                page.get_note(),
                page.get_same(),
                app.global::<crate::Team>().get_error(),
                app.get_toast(),
                app.get_ask().text,
                page.get_lines().iter().map(|l| format!("{}={}", l.name, l.sum)).collect::<Vec<_>>()
            ));
        }
        "mini" => crate::features::mini::open(app, true),
        "shrink" => {
            crate::features::mini::shrink(app);
            crate::platform::window::show_small(app);
        }
        "expand" => crate::features::mini::expand(app),
        "mini-away" => crate::features::mini::close(app),
        "mini-menu" => app.global::<crate::Mini>().set_menu(rest.into()),
        "mini-query" => {
            app.global::<crate::Mini>().set_query(rest.into());
            app.global::<crate::Mini>().invoke_searched();
        }
        "mini-folder" => app.global::<crate::Mini>().invoke_pick_folder(rest.parse().unwrap()),
        "mini-kind" => app.global::<crate::Mini>().invoke_pick_kind(rest.parse().unwrap()),
        "mini-sort" => app.global::<crate::Mini>().invoke_pick_sort(rest.parse().unwrap()),
        "mini-place" => app.global::<crate::Mini>().invoke_pick_place(rest.parse().unwrap()),
        "mini-create" => app.global::<crate::Mini>().invoke_create(rest.into()),
        "mini-say" => say(&format!(
            "mini compact={} visible={} size={:?} section={} folder={:?} item={:?} rows={} shown={} draft={} first={:?}",
            app.get_compact(),
            crate::platform::window::visible(app),
            app.window().size(),
            app.get_section(),
            app.get_folder().name,
            app.get_detail().name,
            app.get_items().row_count(),
            app.get_fields().iter().filter(|f| f.shown).count(),
            app.get_draft().active,
            app.get_items().row_data(0).map(|r| r.name)
        )),
        "repaint" => {
            let start = Instant::now();
            for _ in 0..10 {
                let _ = app.window().take_snapshot();
            }
            say(&format!("repaint-ms {}", start.elapsed().as_millis() / 10));
        }
        "lock" => {
            app.invoke_lock();
            say(&format!(
                "locked items {} fields {} tree {}",
                app.get_items().row_count(),
                app.get_fields().row_count(),
                app.get_tree().row_count()
            ));
        }
        "say" => say(rest),
        "state" => say(&format!(
            "state toast={:?} error={:?} draft={:?} login={:?} items={} tree={}",
            app.get_toast(),
            app.get_error(),
            app.get_draft().error,
            app.get_login_error(),
            app.get_items().row_count(),
            app.get_tree().row_count()
        )),
        "quit" => {
            let _ = slint::quit_event_loop();
        }
        _ => say(&format!("unknown {step}")),
    }
    true
}

pub fn start(app: &App) {
    app.window().set_position(slint::PhysicalPosition::new(-6000, 200));
    let steps = std::env::var("PASSTUCK_BENCH_SCRIPT").unwrap_or_default();
    SCRIPT.set(Some(Script { steps: steps.split(';').map(|s| s.trim().to_string()).collect(), since: Instant::now() }));
    let weak = app.as_weak();
    TIMER.with(|t| {
        t.start(TimerMode::Repeated, Duration::from_millis(5), move || {
            let Some(app) = weak.upgrade() else { return };
            let current = SCRIPT.with(|s| s.borrow().as_ref().and_then(|s| Some((s.steps.front()?.clone(), s.since.elapsed()))));
            let Some((step, waited)) = current else { return };
            if run(&app, &step, waited) {
                SCRIPT.with(|s| {
                    if let Some(s) = s.borrow_mut().as_mut() {
                        s.steps.pop_front();
                        s.since = Instant::now();
                    }
                });
            }
        });
    });
}
