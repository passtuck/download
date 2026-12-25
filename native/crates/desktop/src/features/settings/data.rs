use super::{run, save_text};
use crate::app::state::state;
use crate::i18n::{plural, t, tf};
use crate::presentation::dates;
use crate::{App, Settings};
use passtuck_api::{ExportFolder, ExportRequest, Format};
use passtuck_core::vault::file_slug;
use slint::{ComponentHandle, SharedString};
use zeroize::Zeroizing;

const MIN_FILE_PASSWORD: usize = 8;

pub fn show_export(app: &App) {
    let page = app.global::<Settings>();
    page.set_format(0);
    page.set_export_intro(tf("exp.intro", &[("team", &state(|s| s.vault.org.name.clone()))]).into());
}

pub fn pick_format(app: &App, n: i32) {
    let page = app.global::<Settings>();
    if !page.get_busy() {
        page.set_format(n);
    }
}

pub fn export(app: &App) {
    let page = app.global::<Settings>();
    let master = Zeroizing::new(String::from(page.get_current()));
    if page.get_busy() || master.is_empty() {
        return;
    }
    let sealing = page.get_format() == 0;
    let file_password = Zeroizing::new(String::from(page.get_next()));
    let problem = match () {
        _ if sealing && file_password.encode_utf16().count() < MIN_FILE_PASSWORD => {
            Some(tf("exp.pwShort", &[("min", &MIN_FILE_PASSWORD.to_string())]))
        }
        _ if sealing && page.get_repeat() != file_password.as_str() => Some(t("set.pwMismatch")),
        _ => None,
    };
    page.set_message("".into());
    if let Some(text) = problem {
        return page.set_error(text.into());
    }
    let (format, ending, kind) = match page.get_format() {
        0 => (Format::Sealed(file_password), ".encrypted.json", "json"),
        1 => (Format::Json, ".json", "json"),
        _ => (Format::Csv, ".csv", "csv"),
    };
    let now = dates::stamp();
    let request = state(|s| {
        let folders = s.vault.folders.iter();
        ExportRequest {
            team_id: s.vault.org.id.clone(),
            team: s.vault.org.name.clone(),
            folders: folders.filter_map(|f| Some((f.id.clone(), ExportFolder { path: s.vault.path(f), key: f.key.clone()? }))).collect(),
            favorites: s.vault.favorites.clone(),
            format,
            now: now.clone(),
        }
    });
    let name = format!("passtuck-{}-{}{ending}", file_slug(&request.team), &now[..10]);
    run(
        app,
        move |session| session.export(&master, request),
        move |app, (count, text)| {
            save_text(app, name, kind, text, move |app| {
                let page = app.global::<Settings>();
                for clear in [Settings::set_current, Settings::set_next, Settings::set_repeat] {
                    clear(&page, SharedString::default());
                }
                page.set_strength(0);
                page.set_message(plural("exp.done", count as i32).into());
            });
        },
    );
}
