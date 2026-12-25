use super::*;
use std::io::{BufRead, BufReader};
use std::net::TcpListener;

fn manifest(version: &str, file: &str, content: &[u8]) -> String {
    let hash = BASE64_STANDARD.encode(Sha512::digest(content));
    format!("version: {version}\nfiles:\n  - url: other.exe\n    sha512: AAAA\n    size: 1\npath: {file}\nsha512: {hash}\nreleaseDate: '2026-12-23T20:52:51.809Z'\n")
}

fn server(manifest: String, content: Vec<u8>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let feed = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut stream = stream;
            let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
            let first = lines.next().unwrap().unwrap();
            while lines.next().is_some_and(|l| l.is_ok_and(|l| !l.is_empty())) {}
            let body = if first.contains("/latest/download/latest") {
                Some(manifest.as_bytes())
            } else if first.contains("/download/v2.0.0/Setup.exe") {
                Some(content.as_slice())
            } else {
                None
            };
            let status = if body.is_some() { "200 OK" } else { "404 Not Found" };
            let body = body.unwrap_or_default();
            let _ = write!(stream, "HTTP/1.1 {status}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n", body.len());
            let _ = stream.write_all(body);
        }
    });
    feed
}

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("passtuck-updates-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    dir
}

#[test]
fn versions_only_go_up() {
    let feed = server(manifest("2.0.0", "Setup.exe", b"new"), Vec::new());
    assert!(newest(&feed, "1.9.9").unwrap().is_some());
    assert!(newest(&feed, "2.0.0").unwrap().is_none());
    assert!(newest(&feed, "2.0.1").unwrap().is_none());
    assert!(newest(&feed, "10.0.0").unwrap().is_none());
}

#[test]
fn bad_descriptions_are_refused() {
    for file in ["../Setup.exe", "a/b.exe", "a\\b.exe", "https://x.io/a.exe", ".hidden", "C:a.exe", "a b.exe", ""] {
        assert_eq!(parse(&manifest("2.0.0", file, b"")), None, "{file}");
    }
    for version in ["2.0", "2.0.0-beta", "v2.0.0", "2.0.0/..", "02.0.0", "+2.0.0", ""] {
        assert_eq!(parse(&manifest(version, "Setup.exe", b"")), None, "{version}");
    }
    assert_eq!(parse("version: 2.0.0\npath: Setup.exe\nsha512: AAAA\n"), None);
    assert_eq!(parse("version: 2.0.0\npath: Setup.exe\n"), None);
}

#[test]
fn a_good_file_is_kept_and_reused() {
    let content = vec![7; 900_000];
    let feed = server(manifest("2.0.0", "Setup.exe", &content), content.clone());
    let release = newest(&feed, "1.0.0").unwrap().unwrap();
    let dir = folder("good");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("1.0.0-Setup.exe"), "old").unwrap();
    let mut seen = Vec::new();
    let file = release.download(&feed, &dir, |p| seen.push(p)).unwrap();
    assert_eq!(fs::read(&file).unwrap(), content);
    assert_eq!(seen.last(), Some(&100));
    assert!(seen.windows(2).all(|w| w[0] < w[1]));
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    assert_eq!(release.download("http://127.0.0.1:1", &dir, |_| {}).unwrap(), file);
    fs::write(&file, "changed later").unwrap();
    assert!(release.verified(&file).is_none());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_replaced_file_is_thrown_away() {
    let feed = server(manifest("2.0.0", "Setup.exe", b"real"), b"fake".to_vec());
    let release = newest(&feed, "1.0.0").unwrap().unwrap();
    let dir = folder("fake");
    assert!(release.download(&feed, &dir, |_| {}).is_err());
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
    fs::remove_dir_all(dir).unwrap();
}

#[cfg(windows)]
#[test]
fn a_checked_file_cannot_be_changed_while_held() {
    let feed = server(manifest("2.0.0", "Setup.exe", b"real"), b"real".to_vec());
    let release = newest(&feed, "1.0.0").unwrap().unwrap();
    let dir = folder("held");
    let file = release.download(&feed, &dir, |_| {}).unwrap();
    let held = release.verified(&file).unwrap();
    assert!(fs::write(&file, "fake").is_err());
    assert!(fs::remove_file(&file).is_err());
    drop(held);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn plain_http_is_refused() {
    assert!(request("http://example.com/latest.yml", CHECK_TIME).unwrap_err().contains("https"));
}
