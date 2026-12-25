use slint::Image;
use std::cell::RefCell;
use std::collections::HashMap;

thread_local! {
    static READY: RefCell<HashMap<String, Image>> = RefCell::default();
}

pub fn icon(name: &str) -> Image {
    READY.with_borrow_mut(|ready| ready.entry(name.into()).or_insert_with(|| read(name)).clone())
}

fn read(name: &str) -> Image {
    macro_rules! icons {
        ($($n:literal),*) => {
            match name {
                $($n => Image::load_from_svg_data(include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/ui/assets/icons/", $n, ".svg"))).unwrap_or_default(),)*
                _ => Image::default(),
            }
        };
    }
    icons!(
        "globe",
        "user",
        "key",
        "server",
        "terminal",
        "database",
        "card",
        "clock",
        "grid",
        "briefcase",
        "users",
        "check",
        "shield",
        "trash",
        "list",
        "folder",
        "layout",
        "note",
        "monitor",
        "phone",
        "link",
        "alert",
        "copy",
        "eye",
        "plus",
        "edit",
        "upload",
        "restore",
        "close",
        "folderMove",
        "external",
        "group",
        "lock",
        "logout",
        "send",
        "settings",
        "download",
        "offline",
        "fingerprint"
    )
}
