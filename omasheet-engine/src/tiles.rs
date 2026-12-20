// Copyright (c) 2026 Stephen Roe

//! OpenStreetMap's map tiles, for behind a contour plot. A tile is fetched
//! by `curl` once and kept in the cache directory of the user; a plot asks
//! for few of them, as the tile servers' usage policy wants.

use std::path::PathBuf;
use std::process::Command;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// When a fetch last failed, so that a plot drawn again and again with no
/// network does not wait on it each time.
static FAILED: Mutex<Option<Instant>> = Mutex::new(None);

fn folder() -> Option<PathBuf> {
    Some(crate::rates::cache_path()?.parent()?.join("tiles"))
}

/// The PNG of each tile (zoom, x, y), or none where it could not be had.
pub fn fetch(tiles: &[(u32, u32, u32)]) -> Vec<Option<Vec<u8>>> {
    let Some(folder) = folder() else {
        return vec![None; tiles.len()];
    };
    let path = |&(z, x, y): &(u32, u32, u32)| folder.join(format!("{z}-{x}-{y}.png"));
    let read = |t| {
        std::fs::read(path(t))
            .ok()
            .filter(|b| b.starts_with(b"\x89PNG"))
    };
    let missing: Vec<_> = tiles.iter().filter(|t| read(t).is_none()).collect();
    let mut failed = FAILED.lock().unwrap_or_else(|e| e.into_inner());
    let waiting = failed.is_some_and(|at| at.elapsed() < Duration::from_secs(30));
    if !missing.is_empty() && !waiting && std::fs::create_dir_all(&folder).is_ok() {
        let mut curl = Command::new("curl");
        curl.args(["--parallel", "--parallel-max", "2", "--fail", "--silent"])
            .args(["--connect-timeout", "5", "--max-time", "10"])
            .args([
                "--user-agent",
                concat!("omasheet/", env!("CARGO_PKG_VERSION")),
            ]);
        for t in &missing {
            let (z, x, y) = **t;
            curl.arg("--output")
                .arg(path(t))
                .arg(format!("https://tile.openstreetmap.org/{z}/{x}/{y}.png"));
        }
        let fetched = curl.status().is_ok_and(|s| s.success());
        *failed = (!fetched).then(Instant::now);
    }
    tiles.iter().map(read).collect()
}
