//! Shared HTTP client: browser UA, compression, per-host politeness delay, retry with backoff.
use anyhow::{anyhow, Result};
use reqwest::{Client, StatusCode};
use serde::de::DeserializeOwned;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

pub const USER_AGENT: &str =
    "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36";

const MAX_RETRIES: u32 = 3;
/// Image CDNs are built for bulk traffic, so they get a shorter gap than the HTML/API hosts.
const CDN_DELAY_MS: u64 = 150;

static CLIENT: OnceLock<Client> = OnceLock::new();
static NEXT_SLOT: OnceLock<Mutex<HashMap<String, Instant>>> = OnceLock::new();

pub fn client() -> &'static Client {
    CLIENT.get_or_init(|| {
        Client::builder()
            .user_agent(USER_AGENT)
            .gzip(true)
            .brotli(true)
            .cookie_store(true)
            .timeout(Duration::from_secs(20))
            .connect_timeout(Duration::from_secs(10))
            .build()
            .expect("http client")
    })
}

/// Human name for a host, used in error messages.
pub fn site_name(host: &str) -> String {
    let h = host.trim_start_matches("www.");
    match h {
        "steamcommunity.com" => "Steam Community".into(),
        "api.steampowered.com" | "store.steampowered.com" => "Steam".into(),
        _ if h.ends_with("steamstatic.com") => "Steam CDN".into(),
        "exophase.com" | "api.exophase.com" => "Exophase".into(),
        "m.exophase.com" => "Exophase images".into(),
        _ if h.ends_with("retroachievements.org") => "RetroAchievements".into(),
        _ => h.to_string(),
    }
}

fn is_cdn(host: &str) -> bool {
    host.ends_with("steamstatic.com") || host == "m.exophase.com" || host == "media.retroachievements.org"
}

fn host_of(url: &str) -> String {
    reqwest::Url::parse(url).ok().and_then(|u| u.host_str().map(str::to_string)).unwrap_or_default()
}

/// Reserve the next request slot for `host` and sleep until it arrives. Slots are reserved
/// under the lock so concurrent callers queue up instead of all firing at once.
async fn wait_turn(host: &str, delay: Duration) {
    let delay = if is_cdn(host) { delay.min(Duration::from_millis(CDN_DELAY_MS)) } else { delay };
    let wait = {
        let mut map = NEXT_SLOT.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        let slot = map.get(host).copied().filter(|t| *t > now).unwrap_or(now);
        map.insert(host.to_string(), slot + delay);
        slot.saturating_duration_since(now)
    };
    if !wait.is_zero() {
        tokio::time::sleep(wait).await;
    }
}

pub fn status_error(site: &str, status: StatusCode) -> anyhow::Error {
    let code = status.as_u16();
    match code {
        401 => anyhow!("{site} returned 401 — the API key or username is missing or wrong"),
        403 => anyhow!("{site} returned 403 — the site may be blocking automated requests"),
        404 => anyhow!("{site} returned 404 — nothing found at that address"),
        429 => anyhow!("{site} returned 429 — too many requests, try again later (or raise the request delay)"),
        _ if status.is_server_error() => anyhow!("{site} returned {code} — the site is having problems, try again later"),
        _ => anyhow!("{site} returned HTTP {code}"),
    }
}

pub struct Response {
    pub bytes: Vec<u8>,
    pub content_type: Option<String>,
    pub final_url: String,
}

/// GET with politeness delay and retries on 429/5xx/transport errors.
/// Error messages never include the URL (it may carry an API key).
pub async fn get(url: &str, delay: Duration, headers: &[(&str, &str)]) -> Result<Response> {
    let host = host_of(url);
    let site = site_name(&host);
    let mut attempt = 0;
    loop {
        wait_turn(&host, delay).await;
        let mut req = client().get(url);
        for (k, v) in headers {
            req = req.header(*k, *v);
        }
        let backoff = Duration::from_millis(1000 * 2u64.pow(attempt));
        match req.send().await {
            Ok(resp) => {
                let status = resp.status();
                if status.is_success() {
                    let content_type = resp
                        .headers()
                        .get(reqwest::header::CONTENT_TYPE)
                        .and_then(|v| v.to_str().ok())
                        .map(str::to_string);
                    let final_url = resp.url().to_string();
                    let bytes = resp
                        .bytes()
                        .await
                        .map_err(|e| anyhow!("{site}: download interrupted ({})", e.without_url()))?
                        .to_vec();
                    return Ok(Response { bytes, content_type, final_url });
                }
                let retryable = status == StatusCode::TOO_MANY_REQUESTS || status.is_server_error();
                if !retryable || attempt >= MAX_RETRIES {
                    return Err(status_error(&site, status));
                }
                let retry_after = resp
                    .headers()
                    .get(reqwest::header::RETRY_AFTER)
                    .and_then(|v| v.to_str().ok())
                    .and_then(|v| v.trim().parse::<u64>().ok())
                    .map(|s| Duration::from_secs(s.min(30)));
                tokio::time::sleep(retry_after.unwrap_or(backoff)).await;
            }
            Err(e) => {
                if attempt >= MAX_RETRIES || !(e.is_timeout() || e.is_connect() || e.is_request()) {
                    let e = e.without_url();
                    return Err(if e.is_timeout() {
                        anyhow!("{site} did not respond in time")
                    } else if e.is_connect() {
                        anyhow!("Couldn't connect to {site} — check your internet connection")
                    } else {
                        anyhow!("{site} request failed: {e}")
                    });
                }
                tokio::time::sleep(backoff).await;
            }
        }
        attempt += 1;
    }
}

pub async fn get_text(url: &str, delay: Duration, headers: &[(&str, &str)]) -> Result<(String, String)> {
    let r = get(url, delay, headers).await?;
    Ok((String::from_utf8_lossy(&r.bytes).into_owned(), r.final_url))
}

pub async fn get_json<T: DeserializeOwned>(url: &str, delay: Duration, headers: &[(&str, &str)]) -> Result<T> {
    let r = get(url, delay, headers).await?;
    let site = site_name(&host_of(url));
    serde_json::from_slice(&r.bytes).map_err(|e| anyhow!("{site} sent a response we couldn't read ({e})"))
}

/// True when the URL answers 2xx to a HEAD request (redirects followed).
pub async fn exists(url: &str, delay: Duration) -> bool {
    wait_turn(&host_of(url), delay).await;
    matches!(client().head(url).send().await, Ok(r) if r.status().is_success())
}

// ------------------------------------------------------------------ small TTL cache

pub struct TtlCache<V: Clone> {
    ttl: Duration,
    map: Mutex<HashMap<String, (Instant, V)>>,
}

impl<V: Clone> TtlCache<V> {
    pub fn new(ttl: Duration) -> Self {
        Self { ttl, map: Mutex::new(HashMap::new()) }
    }

    pub fn get(&self, key: &str) -> Option<V> {
        let map = self.map.lock().unwrap_or_else(|e| e.into_inner());
        map.get(key).filter(|(t, _)| t.elapsed() < self.ttl).map(|(_, v)| v.clone())
    }

    /// Remove and return a fresh entry.
    pub fn take(&self, key: &str) -> Option<V> {
        let mut map = self.map.lock().unwrap_or_else(|e| e.into_inner());
        map.remove(key).filter(|(t, _)| t.elapsed() < self.ttl).map(|(_, v)| v)
    }

    pub fn put(&self, key: &str, v: V) {
        let mut map = self.map.lock().unwrap_or_else(|e| e.into_inner());
        let ttl = self.ttl;
        map.retain(|_, (t, _)| t.elapsed() < ttl);
        if map.len() > 200 {
            map.clear();
        }
        map.insert(key.to_string(), (Instant::now(), v));
    }
}
