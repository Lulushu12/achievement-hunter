//! Plain Wine: contributes prefixes only (so emulator files and rules can be found in them).
use super::{home, Runner};
use crate::models::DiscoveredGame;
use crate::settings::Settings;
use std::path::PathBuf;

pub struct Wine;

impl Runner for Wine {
    fn id(&self) -> &'static str {
        "wine"
    }

    fn scan(&self, _s: &Settings) -> Vec<DiscoveredGame> {
        vec![]
    }

    fn prefixes(&self, _s: &Settings) -> Vec<PathBuf> {
        let mut out = vec![home().join(".wine")];
        if let Ok(p) = std::env::var("WINEPREFIX") {
            out.push(PathBuf::from(p));
        }
        out
    }
}
