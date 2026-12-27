//! The map shown while choosing an area: pictures, search and heights. Going
//! through the engine lets Cairn say who it is, keep what it already has and
//! respect the limits of services that others pay for.
//!
//! - https://operations.osmfoundation.org/policies/tiles/
//! - https://operations.osmfoundation.org/policies/nominatim/
//! - https://registry.opendata.aws/terrain-tiles/

use crate::{instances::Manager, worlds::base64};
use anyhow::{bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};

const AGENT: &str = concat!("Cairn/", env!("CARGO_PKG_VERSION"), " (local Minecraft server manager)");
/// The least the tile policy asks to keep a picture.
const FRESH: Duration = Duration::from_secs(7 * 24 * 3600);
const CACHE_LIMIT: u64 = 200 * 1024 * 1024;
const BETWEEN_SEARCHES: Duration = Duration::from_secs(1);
const MAX_PICTURE: usize = 600 * 1024;
const HEIGHTS: &str = "https://s3.amazonaws.com/elevation-tiles-prod/terrarium";
/// Points on each side of the relief.
const GRID: usize = 64;

/// `map-services.json` in the data folder can point elsewhere, so that a
/// service that says no does not need a new version of Cairn.
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Services {
    tiles: String,
    credit: String,
    search: String,
}

impl Default for Services {
    fn default() -> Self {
        Self {
            tiles: "https://tile.openstreetmap.org/{z}/{x}/{y}.png".into(),
            credit: "© OpenStreetMap contributors".into(),
            search: "https://nominatim.openstreetmap.org/search".into(),
        }
    }
}

pub(crate) struct MapServices {
    http: reqwest::Client,
    /// Few at a time: the policy forbids heavy use.
    turns: tokio::sync::Semaphore,
    searches: tokio::sync::Mutex<Searches>,
}

#[derive(Default)]
struct Searches {
    last: Option<Instant>,
    known: HashMap<String, Value>,
}

impl MapServices {
    pub(crate) fn new() -> Result<Self> {
        Ok(Self {
            http: reqwest::Client::builder().user_agent(AGENT).timeout(Duration::from_secs(20)).build()?,
            turns: tokio::sync::Semaphore::new(4),
            searches: Default::default(),
        })
    }
}

#[derive(Deserialize)]
pub struct TileParams {
    z: u32,
    x: u32,
    y: u32,
}

/// Web Mercator, as fractions of a tile at this zoom.
fn tile_at(lat: f64, lon: f64, zoom: u32) -> (f64, f64) {
    let size = f64::from(1u32 << zoom);
    let lat = lat.to_radians();
    (
        (lon + 180.0) / 360.0 * size,
        (1.0 - (lat.tan() + 1.0 / lat.cos()).ln() / std::f64::consts::PI) / 2.0 * size,
    )
}

/// The height at a place inside a tile, given as fractions of its sides,
/// blended between the four nearest measures: a small area has only a few.
fn height_at((width, height, pixels): &(u32, u32, Vec<[u8; 3]>), x: f64, y: f64) -> f64 {
    let metres = |px: u32, py: u32| {
        let [r, g, b] = pixels[(py.min(height - 1) * width + px.min(width - 1)) as usize];
        f64::from(r) * 256.0 + f64::from(g) + f64::from(b) / 256.0 - 32768.0
    };
    // Measures belong to the middle of their pixel.
    let (x, y) = ((x * f64::from(*width) - 0.5).max(0.0), (y * f64::from(*height) - 0.5).max(0.0));
    let (px, py, fx, fy) = (x as u32, y as u32, x.fract(), y.fract());
    let row = |py: u32| metres(px, py) * (1.0 - fx) + metres(px + 1, py) * fx;
    row(py) * (1.0 - fy) + row(py + 1) * fy
}

/// Deletes the oldest pictures once there are too many.
fn prune(folder: &Path, limit: u64) {
    let (mut pending, mut files) = (vec![folder.to_owned()], Vec::new());
    while let Some(folder) = pending.pop() {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            match entry.metadata() {
                Ok(meta) if meta.is_dir() => pending.push(entry.path()),
                Ok(meta) => {
                    files.push((meta.modified().unwrap_or(SystemTime::UNIX_EPOCH), meta.len(), entry.path()))
                }
                Err(_) => {}
            }
        }
    }
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    files.sort();
    for (_, size, path) in files {
        if total <= limit {
            break;
        }
        if std::fs::remove_file(path).is_ok() {
            total -= size;
        }
    }
}

impl Manager {
    fn map_cache(&self) -> PathBuf {
        self.dirs.data.join("map-cache")
    }

    pub(crate) fn prune_map_cache(&self) {
        let folder = self.map_cache();
        std::thread::spawn(move || prune(&folder, CACHE_LIMIT));
    }

    pub(crate) fn map_services(&self) -> Services {
        let own = std::fs::read(self.dirs.data.join("map-services.json")).ok();
        own.and_then(|b| serde_json::from_slice::<Services>(&b).ok())
            .filter(|s| s.tiles.starts_with("https://") && s.search.starts_with("https://"))
            .unwrap_or_default()
    }

    /// A picture from the disk while it is fresh, or from the service. An old
    /// one is better than none when the service does not answer.
    async fn picture(&self, url: &str, name: &str) -> Result<Vec<u8>> {
        let path = self.map_cache().join(name);
        let kept = std::fs::read(&path).ok();
        let age = std::fs::metadata(&path).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
        if let (Some(kept), Some(true)) = (&kept, age.map(|a| a < FRESH)) {
            return Ok(kept.clone());
        }
        let fetched = async {
            let _turn = self.map.turns.acquire().await?;
            let answer = self.map.http.get(url).send().await?.error_for_status()?;
            let bytes = answer.bytes().await?;
            ensure!(
                bytes.len() <= MAX_PICTURE && bytes.starts_with(b"\x89PNG"),
                "risposta inattesa dalla mappa"
            );
            anyhow::Ok(bytes.to_vec())
        };
        match (fetched.await, kept) {
            (Ok(bytes), _) => {
                std::fs::create_dir_all(path.parent().context("cache")?)?;
                // Only a cache: without it the picture is asked for again.
                let _ = std::fs::write(&path, &bytes);
                Ok(bytes)
            }
            (Err(_), Some(kept)) => Ok(kept),
            (Err(e), None) => Err(e.context("la mappa non risponde: controlla la connessione")),
        }
    }

    pub async fn map_tile(&self, at: TileParams) -> Result<Value> {
        ensure!(at.z <= 19 && at.x < 1 << at.z && at.y < 1 << at.z, "fuori dalla mappa");
        let services = self.map_services();
        let [z, x, y] = [at.z, at.x, at.y].map(|n| n.to_string());
        let url = services.tiles.replace("{z}", &z).replace("{x}", &x).replace("{y}", &y);
        // Another service has a folder of its own.
        let service: String = services.tiles.chars().filter(char::is_ascii_alphanumeric).take(60).collect();
        let image = self.picture(&url, &format!("{service}/{z}/{x}/{y}.png")).await?;
        Ok(json!(format!("data:image/png;base64,{}", base64(&image))))
    }

    /// Places with this name. Asked once: the same words are not sent again.
    pub async fn map_search(&self, words: &str) -> Result<Value> {
        let words = words.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
        ensure!((2..=200).contains(&words.chars().count()), "scrivi il nome di un posto");
        let mut searches = self.map.searches.lock().await;
        if let Some(known) = searches.known.get(&words) {
            return Ok(known.clone());
        }
        if let Some(wait) = searches.last.and_then(|t| BETWEEN_SEARCHES.checked_sub(t.elapsed())) {
            tokio::time::sleep(wait).await;
        }
        searches.last = Some(Instant::now());
        let query = [("format", "json"), ("limit", "5"), ("accept-language", "it"), ("q", words.as_str())];
        let answer = self.map.http.get(self.map_services().search).query(&query).send().await;
        let answer = answer.and_then(reqwest::Response::error_for_status);
        let found: Value = answer.context("la ricerca non risponde: riprova fra poco")?.json().await?;
        let number = |v: &Value| v.as_str().and_then(|s| s.parse::<f64>().ok());
        let mut names = std::collections::HashSet::new();
        let places: Vec<Value> = found
            .as_array()
            .context("risposta inattesa dalla ricerca")?
            .iter()
            // A square and the building named after it look the same in a list.
            .filter(|p| names.insert(p["display_name"].as_str().unwrap_or_default()))
            .filter_map(|p| {
                let b: Vec<f64> = p["boundingbox"].as_array()?.iter().filter_map(number).collect();
                let [south, north, west, east] = b[..] else { return None };
                Some(json!({ "name": p["display_name"], "bounds": [south, west, north, east] }))
            })
            .collect();
        if searches.known.len() >= 200 {
            searches.known.clear();
        }
        searches.known.insert(words, json!(places));
        Ok(json!(places))
    }

    /// Heights in metres over an area, north to south and west to east. Coarser
    /// than what Arnis uses: it shows the shape of the land, not the result.
    pub async fn map_relief(&self, [south, west, north, east]: [f64; 4]) -> Result<Value> {
        let sane =
            south < north && west < east && south >= -85.0 && north <= 85.0 && west >= -180.0 && east < 180.0;
        ensure!(sane, "zona non valida");
        // The closest look that takes at most three tiles a side.
        let span = |zoom: u32| {
            let ((left, top), (right, bottom)) = (tile_at(north, west, zoom), tile_at(south, east, zoom));
            (right.floor() - left.floor()).max(bottom.floor() - top.floor()) as u32 + 1
        };
        let zoom = (0..=13).rev().find(|z| span(*z) <= 3).unwrap_or(0);
        let mut tiles = HashMap::new();
        let mut rows = Vec::with_capacity(GRID);
        for row in 0..GRID {
            let lat = north - (north - south) * row as f64 / (GRID - 1) as f64;
            let mut line = Vec::with_capacity(GRID);
            for column in 0..GRID {
                let lon = west + (east - west) * column as f64 / (GRID - 1) as f64;
                let (x, y) = tile_at(lat, lon, zoom);
                let key = (x as u32, y as u32);
                if let std::collections::hash_map::Entry::Vacant(slot) = tiles.entry(key) {
                    let name = format!("{zoom}/{}/{}.png", key.0, key.1);
                    let bytes =
                        self.picture(&format!("{HEIGHTS}/{name}"), &format!("heights/{name}")).await?;
                    slot.insert(cairn_world::pixels(&bytes)?);
                }
                let metres = height_at(&tiles[&key], x.fract(), y.fract());
                line.push((metres * 10.0).round() / 10.0);
            }
            rows.push(line);
        }
        let all = || rows.iter().flatten().copied();
        let (low, high) = (all().fold(f64::MAX, f64::min), all().fold(f64::MIN, f64::max));
        if !low.is_finite() || !high.is_finite() {
            bail!("altitudini non disponibili");
        }
        Ok(
            json!({ "rows": rows, "low": low, "high": high, "credit": "Altitudini: Terrain Tiles, Mapzen e fonti collegate" }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_fall_in_the_right_tile() {
        // The whole world is one tile at zoom 0. Bologna, checked with asinh(tan(lat)).
        let (x, y) = tile_at(50.0, 10.0, 0);
        assert_eq!((x as u32, y as u32), (0, 0));
        let (x, y) = tile_at(44.4949, 11.3426, 13);
        assert_eq!((x as u32, y as u32), (4354, 2963));
    }

    #[test]
    fn heights_change_smoothly() {
        // 32768 + metres, in the way the tiles write it: 0 m and 100 m.
        let tile = (2, 1, vec![[128, 0, 0], [128, 100, 0]]);
        let at = |x: f64| height_at(&tile, x, 0.5);
        assert_eq!((at(0.0), at(0.25), at(0.5), at(0.75), at(0.99)), (0.0, 0.0, 50.0, 100.0, 100.0));
    }

    #[test]
    fn the_oldest_pictures_go_first() {
        let folder = std::env::temp_dir().join(format!("cairn-tiles-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("a")).unwrap();
        for (i, name) in ["a/1", "a/2", "3"].iter().enumerate() {
            std::fs::write(folder.join(name), [0; 10]).unwrap();
            let time = SystemTime::UNIX_EPOCH + Duration::from_secs(1000 + i as u64);
            std::fs::File::options().write(true).open(folder.join(name)).unwrap().set_modified(time).unwrap();
        }
        prune(&folder, 20);
        assert!(!folder.join("a/1").exists() && folder.join("a/2").exists() && folder.join("3").exists());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
