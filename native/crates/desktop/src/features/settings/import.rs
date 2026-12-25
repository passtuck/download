use super::clear;
use crate::app::feedback::{failed, toast};
use crate::app::state::{state, ImportFile, State};
use crate::app::tasks::background;
use crate::features::folders::reload;
use crate::i18n::{plural, t, tf};
use crate::presentation::models::model;
use crate::presentation::{dates, errors};
use crate::{App, Choice, Settings};
use passtuck_api::{folder_names, Failure, Place, Uploaded};
use passtuck_core::vault::{import_file, ImportError, Imported, Vault};
use slint::{ComponentHandle, Model};
use std::fs::File;
use std::io::Read;
use std::path::PathBuf;
use std::sync::Arc;
use zeroize::Zeroizing;

const MAX_FILE: u64 = 256 * 1024 * 1024;
const KINDS: [&str; 4] = ["csv", "json", "1pux", "zip"];
const SOURCES: [(&str, &str); 10] = [
    ("bitwarden", "Bitwarden"),
    ("1password", "1Password"),
    ("lastpass", "LastPass"),
    ("chrome", "Chrome / Edge / Brave"),
    ("firefox", "Firefox"),
    ("proton", "Proton Pass"),
    ("keepass", "KeePass / KeePassXC"),
    ("dashlane", "Dashlane"),
    ("passtuck", "Passtuck"),
    ("csv", "CSV"),
];

fn source_name(id: &str) -> &str {
    SOURCES.iter().find(|(key, _)| *key == id).map_or(id, |(_, name)| name)
}

fn writable(s: &State) -> Vec<Choice> {
    let folders = s.vault.folders.iter().filter(|f| f.key.is_some() && f.can("create"));
    folders.map(|f| Choice { id: f.id.as_str().into(), name: s.vault.path(f).into(), ..Choice::default() }).collect()
}

pub(super) fn can_import() -> bool {
    state(|s| s.vault.can_create_folders() || !writable(s).is_empty())
}

pub(super) fn show_import(app: &App) {
    let page = app.global::<Settings>();
    let (create, folders) = state(|s| (s.vault.can_create_folders(), writable(s)));
    page.set_can_create(create);
    page.set_place(if create { 0 } else { 2 });
    page.set_import_folder(0);
    page.set_import_folders(model(folders));
    let names: Vec<_> = SOURCES.iter().map(|(_, name)| *name).collect();
    page.set_supported(format!("{} {}.", t("imp.supported"), names.join(", ")).into());
}

fn waiting_for_file(app: &App) -> bool {
    let page = app.global::<Settings>();
    app.get_signed_in()
        && app.get_section() == "settings"
        && page.get_section() == "data"
        && page.get_tab() == "import"
        && page.get_file_step() == ""
        && !page.get_busy()
}

pub fn hover_file(app: &App, over: bool) {
    app.global::<Settings>().set_dropping(over && waiting_for_file(app));
}

pub fn drop_file(app: &App, path: PathBuf) {
    hover_file(app, false);
    if waiting_for_file(app) {
        read_file(app, path);
    }
}

pub fn choose_file(app: &App) {
    if app.global::<Settings>().get_busy() {
        return;
    }
    let (weak, job) = (app.as_weak(), state(|s| s.import_job));
    let ask = rfd::AsyncFileDialog::new().add_filter(KINDS.map(|k| format!(".{k}")).join(", "), &KINDS).pick_file();
    let _ = slint::spawn_local(async move {
        let (Some(file), Some(app)) = (ask.await, weak.upgrade()) else { return };
        if state(|s| s.import_job) == job {
            read_file(&app, file.path().into());
        }
    });
}

pub fn read_file(app: &App, path: PathBuf) {
    let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    parse(app, name, None, move || {
        let mut bytes = Zeroizing::new(Vec::new());
        let read = File::open(path).and_then(|f| f.take(MAX_FILE + 1).read_to_end(&mut bytes));
        if read.is_err() || bytes.len() as u64 > MAX_FILE {
            return Err(ImportError::BadFile);
        }
        Ok(Arc::new(bytes))
    });
}

pub fn unlock_file(app: &App) {
    let password = Zeroizing::new(String::from(app.global::<Settings>().get_current()));
    let file = state(|s| s.import.as_ref().map(|f| (f.name.clone(), f.bytes.clone())));
    let Some((name, bytes)) = file.filter(|_| !password.is_empty()) else { return };
    parse(app, name, Some(password), move || Ok(bytes));
}

type Bytes = Arc<Zeroizing<Vec<u8>>>;

fn parse(app: &App, name: String, password: Option<Zeroizing<String>>, load: impl FnOnce() -> Result<Bytes, ImportError> + Send + 'static) {
    let page = app.global::<Settings>();
    if page.get_busy() {
        return;
    }
    page.set_busy(true);
    page.set_error("".into());
    let job = state(|s| s.import_job);
    let now = dates::stamp();
    let title = name.clone();
    background(
        app,
        move || {
            let bytes = load()?;
            Ok((import_file(&title, &bytes, password.as_ref().map(|p| p.as_str()), &now), bytes))
        },
        move |app, result: Result<_, ImportError>| {
            if state(|s| s.import_job) != job {
                return;
            }
            let page = app.global::<Settings>();
            page.set_busy(false);
            let (result, bytes) = match result {
                Ok((result, bytes)) => (result, bytes),
                Err(e) => (Err(e), Bytes::default()),
            };
            page.set_file_name(name.as_str().into());
            match result {
                Ok(found) => {
                    page.set_current("".into());
                    show_found(app, &found);
                    state(|s| s.import = Some(ImportFile { name, bytes: Bytes::default(), found: Some(Arc::new(found)) }));
                }
                Err(e @ (ImportError::PasswordRequired | ImportError::BadPassword)) => {
                    state(|s| s.import = Some(ImportFile { name, bytes, found: None }));
                    page.set_file_step("locked".into());
                    if e == ImportError::BadPassword {
                        page.set_error(t("imp.err.bad_password").into());
                    }
                }
                Err(e) => {
                    if page.get_file_step() != "locked" {
                        page.set_file_step("".into());
                        state(|s| s.import = None);
                    }
                    page.set_error(t(&format!("imp.err.{}", e.code())).into());
                }
            }
        },
    );
}

fn show_found(app: &App, found: &Imported) {
    let page = app.global::<Settings>();
    let source = source_name(found.source);
    let folders = folder_names(&found.items);
    let named = folders.iter().filter(|f| !f.is_empty()).count();
    let mut info = vec![source.to_string(), plural("imp.entries", found.items.len() as i32)];
    if named > 0 {
        info.push(plural("imp.foldersCount", named as i32));
    }
    if found.skipped > 0 {
        info.push(tf("imp.skipped", &[("count", &found.skipped.to_string())]));
    }
    page.set_file_info(info.join(" · ").into());
    let hint = if folders.len() > 1 {
        plural("imp.keepStructureHint", folders.len() as i32).replace("{group}", &tf("imp.groupName", &[("source", source)]))
    } else {
        t("imp.oneFolderHint")
    };
    page.set_structure_hint(hint.into());
    page.set_new_folder(tf("imp.defaultFolder", &[("source", source)]).into());
    page.set_import_text(tf("imp.run", &[("count", &found.items.len().to_string())]).into());
    page.set_file_step("ready".into());
}

pub(super) fn forget_file(app: &App) {
    let page = app.global::<Settings>();
    state(|s| {
        s.import = None;
        s.import_job += 1;
    });
    for clear in [
        Settings::set_file_step,
        Settings::set_file_name,
        Settings::set_file_info,
        Settings::set_structure_hint,
        Settings::set_new_folder,
        Settings::set_import_text,
        Settings::set_progress_text,
    ] {
        clear(&page, Default::default());
    }
    page.set_dropping(false);
    page.set_import_folders(Default::default());
}

pub fn cancel_file(app: &App) {
    let page = app.global::<Settings>();
    state(|s| s.import = None);
    page.set_file_step("".into());
    page.set_current("".into());
    page.set_error("".into());
}

pub fn pick_place(app: &App, n: i32) {
    let page = app.global::<Settings>();
    if !page.get_busy() {
        page.set_place(n);
    }
}

fn show_progress(app: &App, done: usize, total: usize) {
    let page = app.global::<Settings>();
    page.set_progress(done as f32 / total.max(1) as f32);
    page.set_progress_text(tf("imp.progress", &[("done", &done.to_string()), ("total", &total.to_string())]).into());
}

pub fn import(app: &App) {
    let page = app.global::<Settings>();
    if page.get_busy() {
        return;
    }
    let Some((session, found, job)) = state(|s| Some((s.session.clone()?, s.import.as_ref()?.found.clone()?, s.import_job))) else {
        return;
    };
    let source = source_name(found.source);
    let place = match page.get_place() {
        0 => {
            let several = folder_names(&found.items).len() > 1;
            let unnamed = if several { t("imp.noFolder") } else { tf("imp.defaultFolder", &[("source", source)]) };
            Some(Place::Folders { group: tf("imp.groupName", &[("source", source)]), unnamed })
        }
        1 => Some(Place::New(Some(page.get_new_folder().trim()).filter(|n| !n.is_empty()).unwrap_or(source).into())),
        _ => page.get_import_folders().row_data(page.get_import_folder() as usize).and_then(|choice| {
            let key = state(|s| s.vault.folders.iter().find(|f| choice.id == f.id.as_str())?.key.clone());
            Some(Place::Existing(choice.id.into(), key?))
        }),
    };
    let Some(place) = place else { return };
    let vault = state(|s| Vault { org: s.vault.org.clone(), org_key: s.vault.org_key.clone(), ..Vault::default() });
    let (total, team) = (found.items.len(), vault.org.id.clone());
    page.set_busy(true);
    page.set_error("".into());
    show_progress(app, 0, total);
    let (weak, owner) = (app.as_weak(), Arc::downgrade(&session));
    background(
        app,
        move || {
            session.import(&vault, &found, place, &|done| {
                let _ = weak.upgrade_in_event_loop(move |app| {
                    if state(|s| s.import_job) == job {
                        show_progress(&app, done, total);
                    }
                });
            })
        },
        move |app, done| {
            if state(|s| s.session.as_ref().is_some_and(|x| std::ptr::eq(Arc::as_ptr(x), owner.as_ptr())) && s.vault.org.id == team) {
                finished(app, done, job);
            }
        },
    );
}

fn finished(app: &App, done: Uploaded, job: u32) {
    let same = state(|s| s.import_job) == job;
    if same {
        let page = app.global::<Settings>();
        page.set_busy(false);
        page.set_progress_text("".into());
    }
    if let Some(Failure::Code(401, code)) = &done.error {
        if code == "unauthorized" {
            return failed(app, &Failure::Code(401, code.clone()));
        }
    }
    let problem = done.error.as_ref().map(errors::text);
    if done.count == 0 {
        if let Some(text) = problem.filter(|_| same) {
            app.global::<Settings>().set_error(text.into());
        }
        return;
    }
    let count = tf("imp.done", &[("count", &done.count.to_string())]);
    let text = match problem {
        Some(problem) => format!("{count} · {problem}"),
        None if done.pending => t("chg.importSent"),
        None => count,
    };
    if let Some(folder) = &done.folder {
        state(|s| s.items.remove(folder));
    }
    if same {
        clear(app);
        app.set_filter("".into());
    }
    reload(app, done.folder.filter(|_| same));
    toast(app, &text);
}
