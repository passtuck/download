use crate::app::state::state;
use crate::app::tasks::background;
use crate::presentation::picture;
use crate::{App, Pictures};
use image::RgbaImage;
use slint::{ComponentHandle, Image, Timer};
use std::cell::RefCell;
use std::collections::HashMap;
use std::time::{Duration, Instant};

const AT_ONCE: usize = 4;

const RETRY: Duration = Duration::from_secs(30);

const ICON: &str = "icon/";

enum Source {
    Loading,
    Missing(Option<Instant>),
    Ready(RgbaImage),
}

#[derive(Default)]
struct Store {
    sources: HashMap<String, Source>,
    drawn: HashMap<(String, u32, u32), Image>,
    queue: Vec<String>,
    active: usize,
    visit: u32,
}

thread_local! {
    static STORE: RefCell<Store> = RefCell::new(Store::default());
}

fn store<T>(f: impl FnOnce(&mut Store) -> T) -> T {
    STORE.with(|s| f(&mut s.borrow_mut()))
}

pub fn icon_key(domain: Option<String>) -> String {
    domain.map_or_else(String::new, |d| format!("{ICON}{d}"))
}

pub fn person_key(id: &str, version: Option<i64>) -> String {
    version.map_or_else(String::new, |v| format!("avatars/{id}?v={v}"))
}

pub fn team_key(id: &str, version: Option<i64>) -> String {
    version.map_or_else(String::new, |v| format!("orgs/{id}/avatar?v={v}"))
}

pub fn wire(app: &App) {
    let weak = app.as_weak();
    let pictures = app.global::<Pictures>();
    pictures.set_icons(state(|s| s.config.site_icons));
    pictures.on_get(move |key, side, round, _| get(&weak, &key, side.max(1) as u32, round.max(0) as u32));
}

fn get(app: &slint::Weak<App>, key: &str, side: u32, round: u32) -> Image {
    let (image, asked) = store(|s| {
        let known = (key.to_string(), side, round);
        if let Some(image) = s.drawn.get(&known) {
            return (image.clone(), false);
        }
        match s.sources.get(key) {
            Some(Source::Ready(source)) => {
                let image = if key.starts_with(ICON) { picture::fit(source, side) } else { picture::cover(source, side, round) };
                s.drawn.insert(known, image.clone());
                return (image, false);
            }
            Some(Source::Loading) => return (Image::default(), false),
            Some(Source::Missing(at)) if at.is_none_or(|t| t.elapsed() < RETRY) => return (Image::default(), false),
            _ => {}
        }
        s.sources.insert(key.into(), Source::Loading);
        s.queue.push(key.into());
        (Image::default(), true)
    });
    if asked {
        let app = app.clone();
        Timer::single_shot(Duration::ZERO, move || {
            if let Some(app) = app.upgrade() {
                pump(&app);
            }
        });
    }
    image
}

fn pump(app: &App) {
    let Some(session) = state(|s| s.session.clone()) else { return forget() };
    while let Some((key, visit)) = store(|s| {
        let key = if s.active < AT_ONCE { s.queue.pop() } else { None }?;
        s.active += 1;
        Some((key, s.visit))
    }) {
        let (session, path) = (session.clone(), key.clone());
        let side = if key.starts_with(ICON) { 128 } else { 512 };
        background(
            app,
            move || session.picture(&path).map(|bytes| bytes.and_then(|b| picture::read(&b, side))),
            move |app, result| {
                let current = store(|s| {
                    if s.visit != visit {
                        return false;
                    }
                    s.active -= 1;
                    let found = match result {
                        Ok(Some(image)) => Source::Ready(image),
                        Ok(None) => Source::Missing(None),
                        Err(_) => Source::Missing(Some(Instant::now())),
                    };
                    s.sources.insert(key, found);
                    true
                });
                if current {
                    refresh(app);
                    pump(app);
                }
            },
        );
    }
}

fn refresh(app: &App) {
    let pictures = app.global::<Pictures>();
    pictures.set_version(pictures.get_version().wrapping_add(1));
}

pub fn use_icons(app: &App, on: bool) {
    app.global::<Pictures>().set_icons(on);
}

pub fn forget() {
    store(|s| *s = Store { visit: s.visit.wrapping_add(1), ..Store::default() });
}
