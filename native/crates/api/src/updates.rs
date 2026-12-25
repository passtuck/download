use base64::prelude::{Engine, BASE64_STANDARD};
use sha2::{Digest, Sha512};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const RELEASES: &str = "https://github.com/passtuck/download/releases";

const MANIFEST: &str = if cfg!(windows) {
    "latest.yml"
} else if cfg!(target_os = "macos") {
    "latest-mac.yml"
} else {
    "latest-linux.yml"
};

const MAX_MANIFEST: u64 = 64 * 1024;
const MAX_FILE: u64 = 400 * 1024 * 1024;
const CHECK_TIME: Duration = Duration::from_secs(30);
const DOWNLOAD_TIME: Duration = Duration::from_secs(30 * 60);

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    file: String,
    hash: Vec<u8>,
}

fn number(version: &str) -> Option<[u32; 3]> {
    let parts: Vec<u32> = version.split('.').map(|p| p.parse().ok().filter(|n: &u32| n.to_string() == p)).collect::<Option<_>>()?;
    parts.try_into().ok()
}

fn plain(name: &str) -> bool {
    !name.starts_with('.') && !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

fn parse(manifest: &str) -> Option<Release> {
    let field = |name: &str| {
        let line = manifest.lines().find_map(|l| l.strip_prefix(name)?.strip_prefix(':'))?;
        Some(line.trim().trim_matches(['\'', '"']).to_string())
    };
    let (version, file) = (field("version")?, field("path")?);
    let hash = BASE64_STANDARD.decode(field("sha512")?).ok()?;
    (number(&version).is_some() && plain(&file) && hash.len() == 64).then_some(Release { version, file, hash })
}

fn request(url: &str, time: Duration) -> Result<ureq::Body, String> {
    let secure = !url.starts_with("http://127.0.0.1:");
    let call = crate::client::agent().get(url).config().https_only(secure).max_redirects(5).timeout_global(Some(time)).build().call();
    let reply = call.map_err(|e| e.to_string())?;
    let status = reply.status().as_u16();
    (status == 200).then(|| reply.into_body()).ok_or(format!("HTTP {status}"))
}

pub fn newest(feed: &str, current: &str) -> Result<Option<Release>, String> {
    let mut body = request(&format!("{feed}/latest/download/{MANIFEST}"), CHECK_TIME)?;
    let text = body.with_config().limit(MAX_MANIFEST).read_to_string().map_err(|e| e.to_string())?;
    let release = parse(&text).ok_or("The update description is damaged")?;
    Ok(Some(release).filter(|r| number(&r.version) > number(current)))
}

fn open(path: &Path) -> std::io::Result<File> {
    let mut options = File::options();
    options.read(true);
    #[cfg(windows)]
    std::os::windows::fs::OpenOptionsExt::share_mode(&mut options, 1);
    options.open(path)
}

fn pour(mut from: impl Read, mut each: impl FnMut(&[u8]) -> std::io::Result<()>) -> std::io::Result<Vec<u8>> {
    let mut hash = Sha512::new();
    let mut part = vec![0; 256 * 1024];
    loop {
        let size = from.read(&mut part)?;
        if size == 0 {
            return Ok(hash.finalize().to_vec());
        }
        hash.update(&part[..size]);
        each(&part[..size])?;
    }
}

impl Release {
    pub fn verified(&self, path: &Path) -> Option<File> {
        let file = open(path).ok()?;
        let hash = pour(&file, |_| Ok(())).ok()?;
        (hash == self.hash).then_some(file)
    }

    pub fn download(&self, feed: &str, dir: &Path, mut progress: impl FnMut(u8)) -> Result<PathBuf, String> {
        let ready = dir.join(format!("{}-{}", self.version, self.file));
        if self.verified(&ready).is_some() {
            return Ok(ready);
        }
        let part = dir.join("download.part");
        let save = |e: std::io::Error| e.to_string();
        fs::create_dir_all(dir).map_err(save)?;
        for old in fs::read_dir(dir).map_err(save)?.flatten() {
            let _ = fs::remove_file(old.path());
        }
        let body = request(&format!("{feed}/download/v{}/{}", self.version, self.file), DOWNLOAD_TIME)?;
        let total = body.content_length().unwrap_or(0);
        if total > MAX_FILE {
            return Err("The update is too large".into());
        }
        let mut file = File::create(&part).map_err(save)?;
        let (mut done, mut shown) = (0, 0);
        let hash = pour(body.into_with_config().limit(MAX_FILE).reader(), |bytes| {
            done += bytes.len() as u64;
            let percent = (done * 100).checked_div(total).unwrap_or(0).min(100) as u8;
            if percent > shown {
                shown = percent;
                progress(percent);
            }
            file.write_all(bytes)
        });
        let saved = hash.and_then(|hash| file.sync_all().map(|()| hash)).map_err(save);
        drop(file);
        let checked = saved.and_then(|hash| if hash == self.hash { Ok(()) } else { Err("The downloaded file is damaged".into()) });
        let moved = checked.and_then(|()| fs::rename(&part, &ready).map_err(save));
        if moved.is_err() {
            let _ = fs::remove_file(&part);
        }
        moved.map(|()| ready)
    }
}

#[cfg(test)]
#[path = "updates_tests.rs"]
mod tests;
