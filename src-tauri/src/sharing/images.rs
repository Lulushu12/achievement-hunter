//! Icon/cover references in shared files: only http(s) URLs and image data URIs are accepted.
//! Data URIs are decoded into the image cache; foreign local paths are dropped.
use anyhow::{anyhow, bail, Result};
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

/// Largest decoded image we accept from a data URI.
pub const MAX_DECODED_IMAGE: usize = 2 * 1024 * 1024;
/// Largest local image we embed when exporting a pack.
pub const MAX_EMBED_IMAGE: u64 = 512 * 1024;
const MAX_URL_LEN: usize = 2048;

const TYPES: [(&str, &str); 4] = [("png", "png"), ("jpeg", "jpg"), ("webp", "webp"), ("gif", "gif")];

fn sniff(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("jpeg")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("gif")
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("webp")
    } else {
        None
    }
}

fn ext_for(mime_sub: &str) -> Option<&'static str> {
    TYPES.iter().find(|(m, _)| *m == mime_sub).map(|(_, e)| *e)
}

/// Decode `data:image/(png|jpeg|webp|gif);base64,...`. Returns (file extension, bytes).
pub fn decode_data_uri(uri: &str) -> Result<(&'static str, Vec<u8>)> {
    let rest = uri
        .get(..5)
        .filter(|p| p.eq_ignore_ascii_case("data:"))
        .map(|_| &uri[5..])
        .ok_or_else(|| anyhow!("not a data URI"))?;
    let (meta, payload) = rest.split_once(',').ok_or_else(|| anyhow!("malformed data URI"))?;
    let meta = meta.to_ascii_lowercase();
    let mime = meta.strip_suffix(";base64").ok_or_else(|| anyhow!("data URI must be base64"))?;
    let sub = mime.strip_prefix("image/").ok_or_else(|| anyhow!("data URI is not an image"))?;
    let sub = if sub == "jpg" { "jpeg" } else { sub };
    let ext = ext_for(sub).ok_or_else(|| anyhow!("unsupported image type image/{sub}"))?;
    if payload.len() > MAX_DECODED_IMAGE / 3 * 4 + 8 {
        bail!("embedded image is larger than {} KB", MAX_DECODED_IMAGE / 1024);
    }
    let bytes = B64.decode(payload.trim()).map_err(|_| anyhow!("embedded image is not valid base64"))?;
    if bytes.len() > MAX_DECODED_IMAGE {
        bail!("embedded image is larger than {} KB", MAX_DECODED_IMAGE / 1024);
    }
    if sniff(&bytes) != Some(sub) {
        bail!("embedded image content does not match image/{sub}");
    }
    Ok((ext, bytes))
}

/// Store decoded bytes as `<dir>/<sha256>.<ext>` (content-addressed, written once).
pub fn store(dir: &Path, ext: &str, bytes: &[u8]) -> Result<PathBuf> {
    let name = format!("{}.{ext}", hex::encode(Sha256::digest(bytes)));
    let path = dir.join(name);
    if !path.is_file() {
        std::fs::create_dir_all(dir)?;
        super::write_atomic(&path, bytes)?;
    }
    Ok(path)
}

fn is_web_url(s: &str) -> bool {
    let lower = s.get(..8).unwrap_or(s).to_ascii_lowercase();
    (lower.starts_with("http://") || lower.starts_with("https://"))
        && s.len() <= MAX_URL_LEN
        && !s.chars().any(|c| c.is_whitespace() || c.is_control() || c == '"' || c == '\'' || c == '<' || c == '>')
}

/// Turn an icon/cover value from an untrusted file into something safe to store:
/// URL → kept; data URI → cached file path; path inside our image cache → kept; anything else → dropped.
/// `Err` carries a human-readable reason for dropping it.
pub fn sanitize(images_dir: &Path, value: &str) -> Result<Option<String>> {
    let v = value.trim();
    if v.is_empty() {
        return Ok(None);
    }
    if is_web_url(v) {
        return Ok(Some(v.to_string()));
    }
    if v.get(..5).is_some_and(|p| p.eq_ignore_ascii_case("data:")) {
        let (ext, bytes) = decode_data_uri(v)?;
        return Ok(Some(store(images_dir, ext, &bytes)?.to_string_lossy().into_owned()));
    }
    // Only our own content-addressed cache files may be referenced by path.
    let p = Path::new(v);
    if let (Ok(real), Ok(root)) = (p.canonicalize(), images_dir.canonicalize()) {
        if real.starts_with(&root) && real.is_file() {
            return Ok(Some(real.to_string_lossy().into_owned()));
        }
    }
    bail!("local file references are not allowed (use an http(s) URL or a data: URI)")
}

/// For export: embed a local image as a data URI (≤ 512 KB), keep URLs, drop everything else.
pub fn embed(value: &str) -> Option<String> {
    let v = value.trim();
    if v.is_empty() {
        return None;
    }
    if is_web_url(v) {
        return Some(v.to_string());
    }
    if v.get(..5).is_some_and(|p| p.eq_ignore_ascii_case("data:")) {
        return decode_data_uri(v).ok().map(|_| v.to_string());
    }
    let path = Path::new(v);
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_EMBED_IMAGE {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    let sub = sniff(&bytes)?;
    Some(format!("data:image/{sub};base64,{}", B64.encode(&bytes)))
}
