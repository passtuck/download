pub fn safe(url: &str) -> bool {
    url.strip_prefix("https://").is_some_and(|rest| !rest.is_empty() && !rest.starts_with('/')) && !url.contains(char::is_whitespace)
}

pub fn open(url: &str) -> bool {
    if !safe(url) {
        return false;
    }
    #[cfg(feature = "bench")]
    if std::env::var_os("PASSTUCK_BENCH_SCRIPT").is_some() {
        println!("browser {url}");
        return true;
    }
    webbrowser::open(url).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_only_secure_pages() {
        assert!(safe("https://example.com/pay?x=1"));
        for bad in
            ["", "https://", "http://example.com", "file:///c:/x.exe", "javascript:alert(1)", "calc.exe", "https:///x", "https://a b"]
        {
            assert!(!safe(bad), "{bad}");
        }
    }
}
