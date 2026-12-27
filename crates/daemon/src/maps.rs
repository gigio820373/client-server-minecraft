//! What the user keeps of the map generator: areas drawn, with their settings,
//! and profiles of settings to use again. Plain JSON files, one per item.

use crate::{
    arnis::MapRequest,
    arnis_options::{arguments, profiles},
    instances::{random_hex, Manager},
    snapshots::now,
    worlds::clean_name,
};
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::{fs, path::PathBuf};

const MAX_ITEMS: usize = 200;

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Drawing {
    #[serde(default)]
    id: String,
    name: String,
    #[serde(default)]
    updated_at: u64,
    request: MapRequest,
}

#[derive(Serialize, Deserialize)]
pub struct Profile {
    name: String,
    settings: Map<String, Value>,
}

fn read_all<T: serde::de::DeserializeOwned>(folder: &PathBuf) -> Vec<(String, T)> {
    let Ok(entries) = fs::read_dir(folder) else { return Vec::new() };
    entries
        .flatten()
        .filter_map(|e| {
            let id = e.file_name().to_str()?.strip_suffix(".json")?.to_owned();
            Some((id, serde_json::from_slice(&fs::read(e.path()).ok()?).ok()?))
        })
        .collect()
}

impl Manager {
    fn drawings(&self) -> PathBuf {
        self.dirs.data.join("maps")
    }

    fn profiles(&self) -> PathBuf {
        self.dirs.data.join("map-profiles")
    }

    fn save_item(&self, folder: &PathBuf, id: &str, item: &impl Serialize) -> Result<()> {
        ensure!(!id.is_empty() && id.bytes().all(|b| b.is_ascii_hexdigit()), "nome interno non valido");
        fs::create_dir_all(folder)?;
        let path = folder.join(format!("{id}.json"));
        ensure!(
            path.exists() || fs::read_dir(folder)?.count() < MAX_ITEMS,
            "ne hai già {MAX_ITEMS}: eliminane qualcuno"
        );
        let temporary = folder.join(format!("{id}.tmp"));
        fs::write(&temporary, serde_json::to_vec_pretty(item)?)?;
        Ok(fs::rename(temporary, path)?)
    }

    fn delete_item(folder: PathBuf, id: &str) -> Result<()> {
        ensure!(!id.is_empty() && id.bytes().all(|b| b.is_ascii_hexdigit()), "nome interno non valido");
        fs::remove_file(folder.join(format!("{id}.json"))).context("non c'è più")
    }

    /// Newest first.
    pub fn map_drawings(&self) -> Value {
        let mut all: Vec<(String, Drawing)> = read_all(&self.drawings());
        all.sort_by_key(|(_, d)| std::cmp::Reverse(d.updated_at));
        json!(all.into_iter().map(|(id, drawing)| Drawing { id, ..drawing }).collect::<Vec<_>>())
    }

    /// Saves an unfinished drawing too: only the settings must make sense.
    pub fn map_save(&self, drawing: Drawing) -> Result<Value> {
        let id = if drawing.id.is_empty() { random_hex(8)? } else { drawing.id };
        let saved =
            Drawing { id: id.clone(), name: clean_name(&drawing.name)?, updated_at: now(), ..drawing };
        self.save_item(&self.drawings(), &id, &saved)?;
        Ok(json!({ "id": id }))
    }

    pub fn map_delete(&self, id: &str) -> Result<()> {
        Self::delete_item(self.drawings(), id)
    }

    pub fn map_profiles(&self) -> Vec<Value> {
        let mut own: Vec<(String, Profile)> = read_all(&self.profiles());
        own.sort_by_key(|(_, p)| p.name.to_lowercase());
        let own = own.into_iter().map(|(id, p)| json!({ "id": id, "name": p.name, "settings": p.settings }));
        profiles().into_iter().chain(own).collect()
    }

    /// Also how a profile from somebody else comes in: it is checked first.
    pub fn map_save_profile(&self, profile: Profile) -> Result<Value> {
        arguments(&profile.settings, None)?;
        let name = clean_name(&profile.name)?;
        let known: Vec<(String, Profile)> = read_all(&self.profiles());
        let id = match known.into_iter().find(|(_, p)| p.name == name) {
            Some((id, _)) => id,
            None => random_hex(8)?,
        };
        self.save_item(&self.profiles(), &id, &Profile { name, ..profile })?;
        Ok(json!({ "id": id }))
    }

    pub fn map_delete_profile(&self, id: &str) -> Result<()> {
        Self::delete_item(self.profiles(), id)
    }
}
