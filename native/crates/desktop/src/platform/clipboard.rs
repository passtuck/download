pub fn put(text: &str) -> bool {
    let Ok(mut clipboard) = arboard::Clipboard::new() else { return false };
    let set = clipboard.set();
    #[cfg(windows)]
    let set = {
        use arboard::SetExtWindows;
        set.exclude_from_cloud().exclude_from_history()
    };
    set.text(text).is_ok()
}

pub fn clear_if(expected: &str) {
    let current = arboard::Clipboard::new().and_then(|mut c| c.get_text()).map(zeroize::Zeroizing::new);
    if current.is_ok_and(|c| *c == expected) {
        let _ = arboard::Clipboard::new().and_then(|mut c| c.clear());
    }
}
