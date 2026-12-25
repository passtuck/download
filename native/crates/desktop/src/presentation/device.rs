use crate::i18n::t;

pub fn describe(agent: &str, kind: &str) -> (String, &'static str) {
    let low = agent.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| low.contains(w));
    let os = match () {
        _ if has(&["windows"]) => "Windows",
        _ if has(&["iphone", "ipad"]) => "iOS",
        _ if has(&["mac os x", "macintosh"]) => "macOS",
        _ if has(&["android"]) => "Android",
        _ if has(&["linux"]) => "Linux",
        _ => "",
    };
    let join = |parts: &[&str]| parts.iter().filter(|p| !p.is_empty()).copied().collect::<Vec<_>>().join(" · ");
    if has(&["electron", "passtuck"]) {
        return (join(&[&t("ses.desktopApp"), os]), "monitor");
    }
    let browsers = [("Edg/", "Edge"), ("OPR/", "Opera"), ("Firefox/", "Firefox"), ("Chrome/", "Chrome"), ("Safari/", "Safari")];
    let browser = browsers.iter().find(|(mark, _)| agent.contains(mark)).map_or_else(|| t("ses.unknown"), |(_, name)| (*name).into());
    let extension = kind == "extension";
    let icon = match () {
        _ if extension => "link",
        _ if has(&["android", "iphone", "ipad", "mobile"]) => "phone",
        _ => "globe",
    };
    (join(&[&t(if extension { "ses.extension" } else { "ses.web" }), &browser, os]), icon)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_devices_like_the_web_app() {
        let chrome = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0 Safari/537.36";
        assert_eq!(describe(chrome, "password"), ("Web app · Chrome · Windows".into(), "globe"));
        assert_eq!(describe(&format!("{chrome} Edg/140.0"), "extension"), ("Browser extension · Edge · Windows".into(), "link"));
        assert_eq!(describe("PasstuckNative/0.1.0 (Windows)", "password"), ("Passtuck app · Windows".into(), "monitor"));
        assert_eq!(describe("", "password"), ("Web app · Unknown browser".into(), "globe"));
    }
}
