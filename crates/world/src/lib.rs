//! Minecraft Java worlds on disk: what they are, where each kind of server
//! keeps their parts, and how they enter and leave Cairn. No server is touched
//! here: callers make sure that nothing has the files open.

mod archive;
mod chunks;
mod layout;
mod preview;
mod structure;

pub use archive::{copy_tree, export, import, tree_size, Progress};
pub use chunks::changed_chunks;
pub use layout::{adapt, move_parts, parts, rename, PARTS};
pub use preview::{pixels, thumbnail};
pub use structure::{cut, read_structure, Structure, MAX_BLOCKS};

use anyhow::{bail, ensure, Context, Result};
use fastnbt::Value;
use serde::Serialize;
use std::{
    collections::HashMap,
    fs,
    io::Read,
    path::{Path, PathBuf},
};

/// From 26.1 on every dimension lives under `dimensions/`, and the seed left
/// `level.dat`. The game moves an older world there when it first opens it.
pub const DIMENSION_FOLDERS: i32 = 4772;
/// Far more than any real `level.dat`.
const MAX_NBT: u64 = 64 * 1024 * 1024;
const SECTOR: u64 = 4096;

/// What `level.dat` says. Anything a version does not write is absent.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorldInfo {
    pub level_name: Option<String>,
    pub version: Option<String>,
    pub data_version: Option<i32>,
    pub snapshot: bool,
    /// Text: JavaScript cannot hold every 64-bit seed.
    pub seed: Option<String>,
    pub spawn: Option<[i32; 3]>,
    /// Milliseconds since 1970.
    pub last_played: Option<i64>,
    pub hardcore: bool,
}

type Compound = HashMap<String, Value>;

fn compound(value: Option<&Value>) -> Option<&Compound> {
    match value? {
        Value::Compound(map) => Some(map),
        _ => None,
    }
}

fn text(value: Option<&Value>) -> Option<String> {
    match value? {
        Value::String(text) if !text.is_empty() => Some(text.clone()),
        _ => None,
    }
}

fn long(value: Option<&Value>) -> Option<i64> {
    value?.as_i64()
}

fn int(value: Option<&Value>) -> Option<i32> {
    long(value).and_then(|n| i32::try_from(n).ok())
}

/// Reads a compressed NBT file, refusing one that expands without end.
fn read_nbt(path: &Path) -> Result<Compound> {
    let file = fs::File::open(path).with_context(|| format!("apro {}", path.display()))?;
    let mut bytes = Vec::new();
    flate2::read::GzDecoder::new(file)
        .take(MAX_NBT + 1)
        .read_to_end(&mut bytes)
        .with_context(|| format!("{} è rovinato", path.display()))?;
    ensure!(bytes.len() as u64 <= MAX_NBT, "{} è troppo grande", path.display());
    ensure!(is_shallow(&bytes), "{} è rovinato", path.display());
    match fastnbt::from_bytes(&bytes).with_context(|| format!("{} è rovinato", path.display()))? {
        Value::Compound(map) => Ok(map),
        _ => bail!("{} non contiene un mondo", path.display()),
    }
}

/// Minecraft's own limit. The parser calls itself once per level, so a small
/// file made of nested lists would end the whole program.
const MAX_DEPTH: usize = 512;

/// Whether the tags are well formed and not nested beyond reason. Uses no
/// recursion itself.
pub(crate) fn is_shallow(bytes: &[u8]) -> bool {
    /// What is still open: a compound, or a list with this many items to go.
    enum Open {
        Compound,
        List(u8, usize),
    }
    fn walk(mut rest: &[u8]) -> Option<()> {
        fn take<'a>(rest: &mut &'a [u8], count: usize) -> Option<&'a [u8]> {
            let (taken, left) = rest.split_at_checked(count)?;
            *rest = left;
            Some(taken)
        }
        let number =
            |rest: &mut &[u8]| Some(i32::from_be_bytes(take(rest, 4)?.try_into().ok()?).max(0) as usize);
        let string = |rest: &mut &[u8]| {
            let length = u16::from_be_bytes(take(rest, 2)?.try_into().ok()?);
            take(rest, usize::from(length)).map(drop)
        };
        if take(&mut rest, 1)? != [10] {
            return None;
        }
        string(&mut rest)?;
        let mut open = vec![Open::Compound];
        while let Some(top) = open.last_mut() {
            let kind = match top {
                Open::Compound => match take(&mut rest, 1)?[0] {
                    0 => {
                        open.pop();
                        continue;
                    }
                    kind => {
                        string(&mut rest)?;
                        kind
                    }
                },
                Open::List(_, 0) => {
                    open.pop();
                    continue;
                }
                Open::List(kind, left) => {
                    *left -= 1;
                    *kind
                }
            };
            match kind {
                1 => drop(take(&mut rest, 1)?),
                2 => drop(take(&mut rest, 2)?),
                3 | 5 => drop(take(&mut rest, 4)?),
                4 | 6 => drop(take(&mut rest, 8)?),
                7 | 11 | 12 => {
                    let each = [1, 4, 8][usize::from(kind.saturating_sub(10))];
                    let count = number(&mut rest)?;
                    take(&mut rest, count.checked_mul(each)?)?;
                }
                8 => string(&mut rest)?,
                9 => {
                    let kind = take(&mut rest, 1)?[0];
                    let count = number(&mut rest)?;
                    // An item takes at least a byte, except where there is nothing.
                    if count > rest.len() {
                        return None;
                    }
                    if kind != 0 {
                        open.push(Open::List(kind, count));
                    }
                }
                10 => open.push(Open::Compound),
                _ => return None,
            }
            if open.len() > MAX_DEPTH {
                return None;
            }
        }
        Some(())
    }
    walk(bytes).is_some()
}

/// Bedrock writes a small header and plain little-endian NBT.
fn is_bedrock(folder: &Path) -> bool {
    let mut start = [0u8; 8];
    let read = fs::File::open(folder.join("level.dat")).and_then(|mut f| f.read_exact(&mut start));
    read.is_ok() && start[..2] != [0x1f, 0x8b] && folder.join("db").is_dir()
}

/// Reads a Java world. Fails for anything a Java server could not open.
pub fn inspect(folder: &Path) -> Result<WorldInfo> {
    let level = folder.join("level.dat");
    ensure!(level.is_file(), "qui non c'è un mondo: manca level.dat");
    ensure!(
        !is_bedrock(folder),
        "è un mondo Bedrock: un server Java non lo può aprire, va convertito prima con un altro programma"
    );
    let root = match read_nbt(&level) {
        Ok(root) => root,
        // Minecraft itself falls back on the copy it keeps.
        Err(error) => read_nbt(&folder.join("level.dat_old")).map_err(|_| error)?,
    };
    let data = compound(root.get("Data")).context("level.dat non contiene un mondo")?;
    let version = compound(data.get("Version"));
    let legacy_spawn =
        || Some([int(data.get("SpawnX"))?, int(data.get("SpawnY"))?, int(data.get("SpawnZ"))?]);
    let spawn = compound(data.get("spawn")).and_then(|s| match s.get("pos")? {
        Value::IntArray(pos) => <[i32; 3]>::try_from(&pos[..]).ok(),
        _ => None,
    });
    let seed = compound(data.get("WorldGenSettings"))
        .and_then(|s| long(s.get("seed")))
        .or_else(|| long(data.get("RandomSeed")))
        .or_else(|| seed_file(folder));
    Ok(WorldInfo {
        level_name: text(data.get("LevelName")),
        version: version.and_then(|v| text(v.get("Name"))),
        data_version: int(data.get("DataVersion")).or_else(|| int(root.get("DataVersion"))),
        snapshot: version.and_then(|v| long(v.get("Snapshot"))) == Some(1),
        seed: seed.map(|s| s.to_string()),
        spawn: spawn.or_else(legacy_spawn),
        last_played: long(data.get("LastPlayed")).filter(|t| *t > 0),
        hardcore: long(data.get("hardcore")) == Some(1),
    })
}

/// Where 26.1 and later keep the seed: Vanilla's place, then Paper's.
fn seed_file(folder: &Path) -> Option<i64> {
    layout::generation_files(folder).iter().find_map(|path| {
        let root = read_nbt(path).ok()?;
        long(compound(root.get("data"))?.get("seed"))
    })
}

/// Region files whose index points outside the file. An empty one is normal.
pub fn damaged_regions(folder: &Path) -> Result<Vec<String>> {
    let mut damaged = Vec::new();
    for (relative, path) in archive::files_below(folder)? {
        if relative.ends_with(".mca") && !region_is_whole(&path)? {
            damaged.push(relative);
        }
    }
    Ok(damaged)
}

fn region_is_whole(path: &Path) -> Result<bool> {
    let mut file = fs::File::open(path)?;
    let length = file.metadata()?.len();
    if length == 0 {
        return Ok(true);
    }
    let mut index = [0u8; SECTOR as usize];
    if length < 2 * SECTOR || file.read_exact(&mut index).is_err() {
        return Ok(false);
    }
    Ok(index.as_chunks::<4>().0.iter().all(|entry| {
        let start = u64::from(u32::from_be_bytes([0, entry[0], entry[1], entry[2]]));
        // The last chunk may be written without its padding.
        start == 0 || (start >= 2 && start * SECTOR < length)
    }))
}

/// Whether a game or server has the world open right now.
pub fn is_open(folder: &Path) -> bool {
    let Ok(lock) = fs::File::options().write(true).open(folder.join("session.lock")) else {
        return false;
    };
    matches!(lock.try_lock(), Err(fs::TryLockError::WouldBlock))
}

/// `1.21.4` -> `[1, 21, 4]`; nothing for snapshots.
fn release(version: &str) -> Option<Vec<u32>> {
    let parts: Vec<u32> = version.split('.').map(|p| p.parse().ok()).collect::<Option<_>>()?;
    (parts.len() >= 2).then_some(parts)
}

/// Whether opening the world with this server would be a downgrade, which
/// Minecraft does not support and which can destroy chunks. `None` when the
/// versions cannot be compared.
pub fn is_newer_than(info: &WorldInfo, server: &str) -> Option<bool> {
    let world = release(info.version.as_deref()?)?;
    Some(world > release(server)?)
}

/// The folder of the picture the game shows for this world, if it has one.
pub fn icon(folder: &Path) -> Option<PathBuf> {
    let icon = folder.join("icon.png");
    fs::metadata(&icon).is_ok_and(|m| m.is_file() && m.len() <= 256 * 1024).then_some(icon)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::Write;

    pub struct Dir(pub PathBuf);

    impl Dir {
        pub fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("cairn mondo è {name} {}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    pub fn write_nbt(path: &Path, value: &Value) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut out =
            flate2::write::GzEncoder::new(fs::File::create(path).unwrap(), flate2::Compression::fast());
        out.write_all(&fastnbt::to_bytes(value).unwrap()).unwrap();
        out.finish().unwrap();
    }

    fn map(entries: Vec<(&str, Value)>) -> Value {
        Value::Compound(entries.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
    }

    /// A small world as 1.21.4 writes it.
    pub fn old_world(folder: &Path) {
        let version = map(vec![("Name", Value::String("1.21.4".into())), ("Snapshot", Value::Byte(0))]);
        let data = map(vec![
            ("LevelName", Value::String("Città è".into())),
            ("DataVersion", Value::Int(4189)),
            ("Version", version),
            ("WorldGenSettings", map(vec![("seed", Value::Long(i64::MIN))])),
            ("SpawnX", Value::Int(1)),
            ("SpawnY", Value::Int(64)),
            ("SpawnZ", Value::Int(-3)),
        ]);
        write_nbt(&folder.join("level.dat"), &map(vec![("Data", data)]));
        fs::create_dir_all(folder.join("region")).unwrap();
        fs::write(folder.join("region/r.0.0.mca"), vec![0; 8192]).unwrap();
    }

    fn new_world(folder: &Path) {
        let spawn = map(vec![("pos", Value::IntArray(fastnbt::IntArray::new(vec![5, 70, 6])))]);
        let version = map(vec![("Name", Value::String("26.3".into()))]);
        let data = map(vec![("DataVersion", Value::Int(5023)), ("Version", version), ("spawn", spawn)]);
        write_nbt(&folder.join("level.dat"), &map(vec![("Data", data)]));
    }

    #[test]
    fn reads_worlds_of_both_generations() {
        let dir = Dir::new("inspect");
        old_world(&dir.0.join("old"));
        let info = inspect(&dir.0.join("old")).unwrap();
        assert_eq!(info.seed.as_deref(), Some("-9223372036854775808"));
        assert_eq!((info.spawn, info.version.as_deref()), (Some([1, 64, -3]), Some("1.21.4")));

        let new = dir.0.join("new");
        new_world(&new);
        assert_eq!(inspect(&new).unwrap().seed, None);
        // Paper keeps the generation settings with the overworld.
        let file = "dimensions/minecraft/overworld/data/minecraft/world_gen_settings.dat";
        write_nbt(&new.join(file), &map(vec![("data", map(vec![("seed", Value::Long(42))]))]));
        let info = inspect(&new).unwrap();
        assert_eq!((info.seed.as_deref(), info.spawn), (Some("42"), Some([5, 70, 6])));
    }

    #[test]
    fn a_damaged_level_falls_back_on_the_games_own_copy() {
        let dir = Dir::new("fallback");
        old_world(&dir.0);
        fs::copy(dir.0.join("level.dat"), dir.0.join("level.dat_old")).unwrap();
        fs::write(dir.0.join("level.dat"), b"\x1f\x8bbroken").unwrap();
        assert!(inspect(&dir.0).is_ok());
        fs::remove_file(dir.0.join("level.dat_old")).unwrap();
        assert!(inspect(&dir.0).is_err());
    }

    #[test]
    fn nested_without_end_is_refused_before_it_is_read() {
        // Lists in lists in lists: two hundred thousand of them in one megabyte.
        let mut bomb = vec![10, 0, 0, 9, 0, 1, b'x'];
        for _ in 0..200_000 {
            bomb.extend([9, 0, 0, 0, 1]);
        }
        assert!(!is_shallow(&bomb));
        let dir = Dir::new("depth");
        let mut out = flate2::write::GzEncoder::new(
            fs::File::create(dir.0.join("level.dat")).unwrap(),
            flate2::Compression::fast(),
        );
        out.write_all(&bomb).unwrap();
        out.finish().unwrap();
        assert!(inspect(&dir.0).is_err());

        // What is allowed must also be readable on a small stack.
        let mut deep = Value::Int(1);
        for _ in 0..500 {
            deep = Value::List(vec![deep]);
        }
        let mixed = map(vec![
            ("deep", deep),
            ("long", Value::LongArray(fastnbt::LongArray::new(vec![1, 2]))),
            ("bytes", Value::ByteArray(fastnbt::ByteArray::new(vec![1, 2, 3]))),
            ("ints", Value::IntArray(fastnbt::IntArray::new(vec![4]))),
            ("text", Value::String("è".into())),
            ("empty", Value::List(vec![])),
            ("doubles", Value::List(vec![Value::Double(1.0), Value::Double(2.0)])),
        ]);
        let bytes = fastnbt::to_bytes(&mixed).unwrap();
        assert!(is_shallow(&bytes));
        assert!(!is_shallow(&bytes[..bytes.len() - 3]));
        let read = move || fastnbt::from_bytes::<Value>(&bytes).is_ok();
        assert!(std::thread::Builder::new().stack_size(2 << 20).spawn(read).unwrap().join().unwrap());
    }

    #[test]
    fn bedrock_worlds_are_named_as_such() {
        let dir = Dir::new("bedrock");
        fs::create_dir_all(dir.0.join("db")).unwrap();
        fs::write(dir.0.join("level.dat"), [10, 0, 0, 0, 4, 0, 0, 0, 1, 2, 3, 4]).unwrap();
        assert!(inspect(&dir.0).unwrap_err().to_string().contains("Bedrock"));
    }

    #[test]
    fn notices_regions_cut_short() {
        let dir = Dir::new("regions");
        old_world(&dir.0);
        assert!(damaged_regions(&dir.0).unwrap().is_empty());
        let mut region = vec![0u8; 8192];
        region[2] = 9;
        region[3] = 1;
        fs::write(dir.0.join("region/r.1.0.mca"), &region).unwrap();
        fs::write(dir.0.join("region/r.2.0.mca"), "").unwrap();
        assert_eq!(damaged_regions(&dir.0).unwrap(), ["region/r.1.0.mca"]);
    }

    #[test]
    fn compares_versions_only_when_it_can() {
        let world = |v: &str| WorldInfo { version: Some(v.into()), ..Default::default() };
        assert_eq!(is_newer_than(&world("1.21.11"), "1.21.4"), Some(true));
        assert_eq!(is_newer_than(&world("1.21.4"), "26.1"), Some(false));
        assert_eq!(is_newer_than(&world("1.21"), "1.21"), Some(false));
        assert_eq!(is_newer_than(&world("25w14a"), "1.21.4"), None);
    }

    #[test]
    fn knows_when_a_world_is_open() {
        let dir = Dir::new("open");
        assert!(!is_open(&dir.0));
        let lock = fs::File::create(dir.0.join("session.lock")).unwrap();
        assert!(!is_open(&dir.0));
        lock.lock().unwrap();
        assert!(is_open(&dir.0));
    }
}
