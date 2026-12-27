//! Worlds in and out of Cairn, as folders or .zip archives. Whatever comes in
//! is untrusted: names, links, sizes and counts are checked before writing.

use crate::layout::{parts, PARTS};
use anyhow::{bail, ensure, Context, Result};
use cairn_modpack::paths::safe_relative;
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

const MAX_ENTRIES: usize = 1_000_000;
/// World data is already compressed: only a trap expands this much.
const MAX_RATIO: u64 = 200;
const RATIO_MATTERS_FROM: u64 = 1024 * 1024 * 1024;
/// Held by whoever has the world open, and written again on every start.
const LOCK: &str = "session.lock";

/// Bytes done and their total. An error stops the work and is passed on.
pub type Progress<'a> = &'a dyn Fn(u64, u64) -> Result<()>;
/// Fails when the disk cannot take that many more bytes.
type Room<'a> = &'a dyn Fn(u64) -> Result<()>;

/// Regular files by `/`-separated relative path. A link is refused: it could
/// lead anywhere, and skipping it would silently lose part of a world.
pub(crate) fn files_below(root: &Path) -> Result<BTreeMap<String, PathBuf>> {
    let mut found = BTreeMap::new();
    let mut pending = vec![(root.to_owned(), String::new())];
    while let Some((folder, prefix)) = pending.pop() {
        for entry in fs::read_dir(&folder).with_context(|| format!("leggo {}", folder.display()))? {
            let entry = entry?;
            let name = entry.file_name().into_string().ok().context("un nome di file non è valido")?;
            let (relative, kind) = (format!("{prefix}{name}"), entry.file_type()?);
            ensure!(!kind.is_symlink(), "il mondo contiene un collegamento, {relative}: non lo seguo");
            if kind.is_dir() {
                pending.push((entry.path(), format!("{relative}/")));
            } else if name != LOCK {
                ensure!(found.len() < MAX_ENTRIES, "troppi file");
                found.insert(relative, entry.path());
            }
        }
    }
    Ok(found)
}

pub fn tree_size(root: &Path) -> Result<u64> {
    files_below(root)?.values().map(|p| Ok(fs::metadata(p)?.len())).sum()
}

fn copy_counting(
    source: &mut dyn Read,
    target: &mut dyn Write,
    done: &mut u64,
    total: u64,
    progress: Progress<'_>,
) -> Result<u64> {
    let mut buffer = vec![0; 256 * 1024];
    let mut written = 0;
    loop {
        let read = source.read(&mut buffer)?;
        if read == 0 {
            return Ok(written);
        }
        target.write_all(&buffer[..read])?;
        written += read as u64;
        *done += read as u64;
        progress(*done, total)?;
    }
}

/// Copies a folder that must not exist yet.
pub fn copy_tree(from: &Path, to: &Path, room: Room<'_>, progress: Progress<'_>) -> Result<()> {
    ensure!(!to.exists(), "{} esiste già", to.display());
    let files = files_below(from)?;
    let total = tree_size(from)?;
    room(total)?;
    fs::create_dir_all(to)?;
    let mut done = 0;
    for (relative, source) in files {
        let target = to.join(&relative);
        fs::create_dir_all(target.parent().context("cartella")?)?;
        copy_counting(
            &mut fs::File::open(&source)?,
            &mut fs::File::create(&target)?,
            &mut done,
            total,
            progress,
        )
        .with_context(|| format!("copio {relative}"))?;
    }
    Ok(())
}

/// Writes the world `level` of `folder` as a .zip with a manifest. The archive
/// appears under its name only once it is complete.
pub fn export(
    folder: &Path,
    level: &str,
    manifest: &serde_json::Value,
    target: &Path,
    room: Room<'_>,
    progress: Progress<'_>,
) -> Result<()> {
    ensure!(!target.exists(), "{} esiste già", target.display());
    let found = parts(folder, level);
    ensure!(!found.is_empty(), "il mondo non c'è più");
    let mut files = Vec::new();
    for (suffix, path) in found {
        for (relative, source) in files_below(&path)? {
            files.push((format!("world{suffix}/{relative}"), source));
        }
    }
    let total = files.iter().map(|(_, p)| fs::metadata(p).map_or(0, |m| m.len())).sum();
    room(total)?;
    let mut partial = target.as_os_str().to_owned();
    partial.push(".partial");
    let partial = PathBuf::from(partial);
    let write = || -> Result<()> {
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .large_file(true);
        let mut zip = zip::ZipWriter::new(fs::File::create(&partial)?);
        zip.start_file("cairn-world.json", options)?;
        zip.write_all(&serde_json::to_vec_pretty(manifest)?)?;
        let mut done = 0;
        for (name, source) in &files {
            zip.start_file(name.as_str(), options)?;
            copy_counting(&mut fs::File::open(source)?, &mut zip, &mut done, total, progress)
                .with_context(|| format!("salvo {name}"))?;
        }
        zip.finish()?.sync_all()?;
        fs::rename(&partial, target)?;
        Ok(())
    };
    write().inspect_err(|_| drop(fs::remove_file(&partial)))
}

/// Finds the one world among the folders that hold a `level.dat`. The Nether
/// and End folders that Paper keeps beside a world belong to it.
fn main_world(folders: &[String]) -> Result<String> {
    let depth = |f: &String| if f.is_empty() { 0 } else { f.split('/').count() };
    let top = folders.iter().map(depth).min().context("qui non c'è un mondo Minecraft: manca level.dat")?;
    let worlds: Vec<&String> = folders
        .iter()
        .filter(|f| depth(f) == top)
        .filter(|f| {
            !PARTS[1..]
                .iter()
                .any(|s| f.strip_suffix(s).is_some_and(|main| folders.iter().any(|o| o == main)))
        })
        .collect();
    match worlds[..] {
        [one] => Ok(one.clone()),
        _ => bail!(
            "ci sono più mondi ({}): scegli la cartella di uno solo",
            worlds.iter().map(|w| w.as_str()).collect::<Vec<_>>().join(", ")
        ),
    }
}

/// Where a file of the source goes, or nothing if it is not part of the world.
fn placed(relative: &str, world: &str, level: &str) -> Option<String> {
    if world.is_empty() {
        return Some(format!("{level}/{relative}"));
    }
    PARTS.iter().find_map(|suffix| {
        let rest = relative.strip_prefix(world)?.strip_prefix(suffix)?.strip_prefix('/')?;
        Some(format!("{level}{suffix}/{rest}"))
    })
}

fn folders_with_level<'a>(names: impl Iterator<Item = &'a String>) -> Vec<String> {
    names
        .filter_map(|n| n.strip_suffix("level.dat"))
        .filter(|p| p.is_empty() || p.ends_with('/'))
        .map(|p| p.trim_end_matches('/').to_owned())
        .collect()
}

/// Copies a world from a folder or a .zip into `to/level`. The source is only
/// read. `to` must be a folder made for this: on failure the caller removes it.
pub fn import(source: &Path, to: &Path, level: &str, room: Room<'_>, progress: Progress<'_>) -> Result<()> {
    if source.is_dir() {
        import_folder(source, to, level, room, progress)
    } else {
        import_zip(source, to, level, room, progress)
    }
}

fn import_folder(
    source: &Path,
    to: &Path,
    level: &str,
    room: Room<'_>,
    progress: Progress<'_>,
) -> Result<()> {
    let files = files_below(source)?;
    let world = main_world(&folders_with_level(files.keys()))?;
    ensure!(
        !crate::is_open(&source.join(&world)),
        "il mondo è aperto in Minecraft o in un server: chiudilo, poi riprova"
    );
    let mut chosen: Vec<(String, PathBuf)> = files
        .into_iter()
        .filter_map(|(relative, path)| Some((placed(&relative, &world, level)?, path)))
        .collect();
    // Somebody who picks the main folder of a Paper world means the whole world.
    if world.is_empty() {
        if let (Some(parent), Some(name)) = (source.parent(), source.file_name().and_then(|n| n.to_str())) {
            for (suffix, path) in parts(parent, name).into_iter().filter(|(suffix, _)| !suffix.is_empty()) {
                for (relative, file) in files_below(&path)? {
                    chosen.push((format!("{level}{suffix}/{relative}"), file));
                }
            }
        }
    }
    let total = chosen.iter().map(|(_, p)| fs::metadata(p).map_or(0, |m| m.len())).sum();
    room(total)?;
    let mut done = 0;
    for (name, path) in chosen {
        let target = to.join(&name);
        fs::create_dir_all(target.parent().context("cartella")?)?;
        copy_counting(
            &mut fs::File::open(&path)?,
            &mut fs::File::create(&target)?,
            &mut done,
            total,
            progress,
        )
        .with_context(|| format!("copio {name}"))?;
    }
    Ok(())
}

fn import_zip(source: &Path, to: &Path, level: &str, room: Room<'_>, progress: Progress<'_>) -> Result<()> {
    let file = fs::File::open(source).with_context(|| format!("apro {}", source.display()))?;
    let packed = file.metadata()?.len();
    let mut zip =
        zip::ZipArchive::new(io::BufReader::new(file)).context("non è un archivio .zip leggibile")?;
    ensure!(zip.len() <= MAX_ENTRIES, "l'archivio contiene troppi file");
    let (mut names, mut seen) = (Vec::new(), HashSet::new());
    for i in 0..zip.len() {
        let entry = zip.by_index_raw(i)?;
        let name = entry.name().context("un nome nell'archivio non è leggibile")?.replace('\\', "/");
        ensure!(!entry.is_symlink(), "l'archivio contiene un collegamento, {name}: non lo apro");
        ensure!(!entry.encrypted(), "l'archivio è protetto da password");
        if entry.is_dir() {
            continue;
        }
        safe_relative(&name)
            .with_context(|| format!("l'archivio contiene un percorso pericoloso: {name}"))?;
        ensure!(seen.insert(name.to_lowercase()), "due file hanno lo stesso nome: {name}");
        names.push((i, name, entry.size()));
    }
    let all: Vec<String> = names.iter().map(|(_, n, _)| n.clone()).collect();
    let is_bedrock = source.extension().is_some_and(|e| e.eq_ignore_ascii_case("mcworld"));
    ensure!(!is_bedrock, "è un mondo Bedrock: un server Java non lo può aprire");
    let world = main_world(&folders_with_level(all.iter()))?;
    let chosen: Vec<(usize, String, u64)> = names
        .into_iter()
        .filter(|(_, name, _)| !name.ends_with(LOCK))
        .filter_map(|(i, name, size)| Some((i, placed(&name, &world, level)?, size)))
        .collect();
    let total = chosen.iter().fold(0u64, |sum, (_, _, size)| sum.saturating_add(*size));
    ensure!(
        total < RATIO_MATTERS_FROM || total / packed.max(1) <= MAX_RATIO,
        "l'archivio si espanderebbe in modo anomalo: non lo apro"
    );
    room(total)?;
    let mut done = 0;
    for (index, name, size) in chosen {
        let target = to.join(safe_relative(&name)?);
        fs::create_dir_all(target.parent().context("cartella")?)?;
        // One byte more than declared is enough to catch a lie.
        let mut entry = zip.by_index(index)?.take(size.saturating_add(1));
        let written = copy_counting(&mut entry, &mut fs::File::create(&target)?, &mut done, total, progress)
            .with_context(|| format!("estraggo {name}"))?;
        ensure!(written == size, "{name} non ha la dimensione dichiarata");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        inspect,
        tests::{old_world, Dir},
    };
    use serde_json::json;

    fn free(_: u64) -> Result<()> {
        Ok(())
    }
    fn quiet(_: u64, _: u64) -> Result<()> {
        Ok(())
    }

    fn zip_with(path: &Path, files: &[(&str, &[u8])]) {
        let mut zip = zip::ZipWriter::new(fs::File::create(path).unwrap());
        for (name, bytes) in files {
            zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap();
    }

    #[test]
    fn a_world_survives_export_and_import() {
        let dir = Dir::new("roundtrip");
        old_world(&dir.0.join("mio"));
        fs::write(dir.0.join("mio/session.lock"), "x").unwrap();
        fs::create_dir_all(dir.0.join("mio_nether/DIM-1")).unwrap();
        fs::write(dir.0.join("mio_nether/DIM-1/a.dat"), "nether").unwrap();
        let archive = dir.0.join("mio.zip");
        export(&dir.0, "mio", &json!({ "name": "Mio" }), &archive, &free, &quiet).unwrap();
        assert!(export(&dir.0, "mio", &json!({}), &archive, &free, &quiet).is_err());

        let to = dir.0.join("in");
        import(&archive, &to, "world", &free, &quiet).unwrap();
        assert_eq!(inspect(&to.join("world")).unwrap(), inspect(&dir.0.join("mio")).unwrap());
        assert_eq!(fs::read_to_string(to.join("world_nether/DIM-1/a.dat")).unwrap(), "nether");
        assert!(!to.join("world/session.lock").exists() && !to.join("cairn-world.json").exists());

        // Picking the main folder brings its companions along.
        let again = dir.0.join("again");
        import(&dir.0.join("mio"), &again, "world", &free, &quiet).unwrap();
        assert!(again.join("world_nether/DIM-1/a.dat").exists());
    }

    #[test]
    fn hostile_archives_write_nothing() {
        let dir = Dir::new("hostile");
        let archive = dir.0.join("a.zip");
        let to = dir.0.join("in");
        for files in [
            &[("level.dat", &b"x"[..]), ("../fuori.txt", b"x")][..],
            &[("w/level.dat", b"x"), ("w/A.dat", b"x"), ("w/a.dat", b"x")],
            &[("uno/level.dat", b"x"), ("due/level.dat", b"x")],
            &[("readme.txt", b"x")],
        ] {
            zip_with(&archive, files);
            assert!(import(&archive, &to, "world", &free, &quiet).is_err(), "{files:?}");
            assert!(!to.exists() && !dir.0.join("fuori.txt").exists());
        }
        fs::write(&archive, "not a zip").unwrap();
        assert!(import(&archive, &to, "world", &free, &quiet).is_err());
    }

    #[test]
    fn a_full_disk_and_a_cancel_stop_the_work() {
        let dir = Dir::new("stop");
        old_world(&dir.0.join("w"));
        let full = |_: u64| -> Result<()> { bail!("disco pieno") };
        let stop = |_: u64, _: u64| -> Result<()> { bail!("annullato") };
        assert!(import(&dir.0.join("w"), &dir.0.join("a"), "world", &full, &quiet).is_err());
        assert!(!dir.0.join("a").exists());
        let target = dir.0.join("w.zip");
        assert!(export(&dir.0, "w", &json!({}), &target, &free, &stop).is_err());
        assert!(!target.exists() && !dir.0.join("w.zip.partial").exists());
    }

    #[test]
    fn nested_worlds_do_not_confuse_the_search() {
        let find = |names: &[&str]| main_world(&names.iter().map(|n| (*n).to_owned()).collect::<Vec<_>>());
        assert_eq!(find(&["", "datapacks/x"]).unwrap(), "");
        assert_eq!(find(&["s/w", "s/w_nether", "s/w_the_end"]).unwrap(), "s/w");
        assert!(find(&["a", "b"]).is_err() && find(&[]).is_err());
    }
}
