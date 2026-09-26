//! Image cache: remote icons/covers are stored as `<sha256(url)>.<ext>`, local files as
//! `<sha256(content)>.<ext>`, all under `paths.images`.
use super::http;
use anyhow::{anyhow, Context, Result};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

const EXTS: [&str; 7] = ["png", "jpg", "gif", "webp", "bmp", "ico", "svg"];

pub fn is_remote(s: &str) -> bool {
    let l = s.trim_start().to_ascii_lowercase();
    l.starts_with("http://") || l.starts_with("https://")
}

pub fn sha256_hex(data: &[u8]) -> String {
    hex::encode(Sha256::digest(data))
}

/// Image type from magic bytes.
pub fn sniff(bytes: &[u8]) -> Option<&'static str> {
    let b = bytes;
    if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else if b.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("jpg")
    } else if b.starts_with(b"GIF87a") || b.starts_with(b"GIF89a") {
        Some("gif")
    } else if b.len() >= 12 && &b[0..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        Some("webp")
    } else if b.starts_with(b"BM") {
        Some("bmp")
    } else if b.starts_with(&[0, 0, 1, 0]) {
        Some("ico")
    } else {
        let head = String::from_utf8_lossy(&b[..b.len().min(512)]).to_ascii_lowercase();
        (head.contains("<svg")).then_some("svg")
    }
}

fn ext_from_name(name: &str) -> Option<&'static str> {
    let path = name.split(['?', '#']).next().unwrap_or(name);
    let ext = Path::new(path).extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "jpeg" | "jpg" => Some("jpg"),
        e => EXTS.iter().copied().find(|x| *x == e),
    }
}

fn existing(dir: &Path, stem: &str) -> Option<PathBuf> {
    EXTS.iter().map(|e| dir.join(format!("{stem}.{e}"))).find(|p| p.is_file())
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let tmp = path.with_extension(format!("tmp{}", std::process::id()));
    std::fs::write(&tmp, bytes).with_context(|| format!("writing {}", tmp.display()))?;
    std::fs::rename(&tmp, path).with_context(|| format!("saving {}", path.display()))?;
    Ok(())
}

/// Download `url` into `dir` unless it is already cached. Returns the local path.
pub async fn download(dir: &Path, url: &str, delay: Duration) -> Result<PathBuf> {
    let stem = sha256_hex(url.as_bytes());
    if let Some(p) = existing(dir, &stem) {
        return Ok(p);
    }
    let r = http::get(url, delay, &[("Accept", "image/avif,image/webp,image/png,image/*;q=0.8,*/*;q=0.5")]).await?;
    let ext = sniff(&r.bytes).ok_or_else(|| {
        anyhow!("{} is not an image ({})", url, r.content_type.as_deref().unwrap_or("unknown type"))
    })?;
    std::fs::create_dir_all(dir)?;
    let path = dir.join(format!("{stem}.{ext}"));
    write_atomic(&path, &r.bytes)?;
    Ok(path)
}

/// Copy a local image into `dir` (deduplicated by content).
pub fn copy_local(dir: &Path, src: &Path) -> Result<PathBuf> {
    if let (Ok(a), Ok(b)) = (src.canonicalize(), dir.canonicalize()) {
        if a.starts_with(&b) {
            return Ok(a);
        }
    }
    let bytes = std::fs::read(src).with_context(|| format!("can't read {}", src.display()))?;
    let ext = sniff(&bytes)
        .or_else(|| src.to_str().and_then(ext_from_name))
        .ok_or_else(|| anyhow!("{} is not a supported image", src.display()))?;
    std::fs::create_dir_all(dir)?;
    let path = dir.join(format!("{}.{ext}", sha256_hex(&bytes)));
    if !path.is_file() {
        write_atomic(&path, &bytes)?;
    }
    Ok(path)
}

/// Cache a URL or local path (also `file://` URLs).
pub async fn cache(dir: &Path, path_or_url: &str, delay: Duration) -> Result<PathBuf> {
    let s = path_or_url.trim();
    if s.is_empty() {
        return Err(anyhow!("no image given"));
    }
    if is_remote(s) {
        return download(dir, s, delay).await;
    }
    let local = match s.strip_prefix("file://") {
        Some(p) => PathBuf::from(urlencoding::decode(p).map(|c| c.into_owned()).unwrap_or_else(|_| p.to_string())),
        None => PathBuf::from(s),
    };
    let local = match local.strip_prefix("~") {
        Ok(rest) => dirs::home_dir().map(|h| h.join(rest)).unwrap_or(local),
        Err(_) => local,
    };
    copy_local(dir, &local)
}

/// Download many URLs with at most `concurrency` in flight. Every URL gets an entry.
pub async fn download_all(
    dir: &Path,
    urls: Vec<String>,
    delay: Duration,
    concurrency: usize,
) -> HashMap<String, Result<PathBuf, String>> {
    let sem = Arc::new(tokio::sync::Semaphore::new(concurrency.max(1)));
    let mut set = tokio::task::JoinSet::new();
    for url in urls {
        let (sem, dir) = (sem.clone(), dir.to_path_buf());
        set.spawn(async move {
            let _permit = sem.acquire_owned().await;
            let r = download(&dir, &url, delay).await.map_err(|e| e.to_string());
            (url, r)
        });
    }
    let mut out = HashMap::new();
    while let Some(res) = set.join_next().await {
        if let Ok((url, r)) = res {
            out.insert(url, r);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sniffs_and_names() {
        assert_eq!(sniff(b"\x89PNG\r\n\x1a\nrest"), Some("png"));
        assert_eq!(sniff(&[0xFF, 0xD8, 0xFF, 0xE0]), Some("jpg"));
        assert_eq!(sniff(b"<!DOCTYPE html><html>"), None);
        assert_eq!(ext_from_name("https://x/a/b.JPEG?v=1"), Some("jpg"));
        assert_eq!(ext_from_name("/tmp/cover.webp"), Some("webp"));
        assert_eq!(sha256_hex(b"abc").len(), 64);
    }

    #[test]
    fn copies_local_file_by_content() {
        let base = std::env::temp_dir().join(format!("ah-img-test-{}", std::process::id()));
        let cache = base.join("cache");
        std::fs::create_dir_all(&base).unwrap();
        let src = base.join("cover.png");
        std::fs::write(&src, b"\x89PNG\r\n\x1a\nfake").unwrap();
        let p1 = copy_local(&cache, &src).unwrap();
        let p2 = copy_local(&cache, &src).unwrap();
        assert_eq!(p1, p2);
        assert_eq!(p1.extension().unwrap(), "png");
        // Already-cached files are returned as-is.
        assert_eq!(copy_local(&cache, &p1).unwrap(), p1.canonicalize().unwrap());
        std::fs::remove_dir_all(&base).unwrap();
    }
}
