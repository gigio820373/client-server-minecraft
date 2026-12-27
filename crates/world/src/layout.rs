//! Where the parts of a world are. Before 26.1 Paper and its relatives keep the
//! Nether and the End in folders of their own beside the world, while Vanilla
//! and the mod loaders keep them inside it. Paper rearranges a Vanilla world by
//! itself; the way back has to be done by hand.

use anyhow::{ensure, Context, Result};
use std::{
    fs, io,
    path::{Path, PathBuf},
    time::Duration,
};

/// Renames a file or folder. On Windows a folder does not move while a virus
/// scanner or the indexer still has one of its new files open: it waits.
pub fn rename(from: &Path, to: &Path) -> io::Result<()> {
    let mut attempt = 0;
    loop {
        match fs::rename(from, to) {
            Err(e) if is_held(&e) && attempt < 100 && from.exists() && !to.exists() => {
                std::thread::sleep(Duration::from_millis(100));
                attempt += 1;
            }
            result => return result,
        }
    }
}

fn is_held(error: &io::Error) -> bool {
    cfg!(windows)
        && (error.kind() == io::ErrorKind::PermissionDenied || matches!(error.raw_os_error(), Some(32 | 33)))
}

/// Suffixes of the folders that make up one world.
pub const PARTS: [&str; 3] = ["", "_nether", "_the_end"];
const GENERATION: &str = "data/minecraft/world_gen_settings.dat";
const OVERWORLD: &str = "dimensions/minecraft/overworld";

pub(crate) fn generation_files(world: &Path) -> [PathBuf; 2] {
    [world.join(GENERATION), world.join(OVERWORLD).join(GENERATION)]
}

/// The folders of the world `level` that exist in `folder`, main one first.
pub fn parts(folder: &Path, level: &str) -> Vec<(&'static str, PathBuf)> {
    PARTS
        .iter()
        .map(|suffix| (*suffix, folder.join(format!("{level}{suffix}"))))
        .filter(|(_, path)| path.is_dir())
        .collect()
}

/// Renames a whole world, all of its folders or none.
pub fn move_parts(from: &Path, level: &str, to: &Path, new_level: &str) -> Result<()> {
    let moves: Vec<(PathBuf, PathBuf)> = parts(from, level)
        .into_iter()
        .map(|(suffix, path)| (path, to.join(format!("{new_level}{suffix}"))))
        .collect();
    ensure!(!moves.is_empty(), "il mondo non c'è più");
    for (_, target) in &moves {
        ensure!(!target.exists(), "{} esiste già", target.display());
    }
    fs::create_dir_all(to)?;
    for (done, (source, target)) in moves.iter().enumerate() {
        if let Err(error) = rename(source, target) {
            for (source, target) in moves[..done].iter().rev() {
                rename(target, source).with_context(|| format!("rimetto a posto {}", source.display()))?;
            }
            return Err(error).with_context(|| format!("sposto {}", source.display()));
        }
    }
    Ok(())
}

/// Makes a world readable by the server that gets it. Nothing is removed: files
/// that only Paper uses stay where they are.
pub fn adapt(folder: &Path, level: &str, paper: bool) -> Result<()> {
    let world = folder.join(level);
    if paper {
        // Paper moves the dimensions out by itself, but not when their folders
        // are there already, left from its last turn: it would start new ones.
        for (suffix, dimension) in [("_nether", "DIM-1"), ("_the_end", "DIM1")] {
            let (inside, beside) = (world.join(dimension), folder.join(format!("{level}{suffix}")));
            if inside.is_dir() && beside.is_dir() && !beside.join(dimension).exists() {
                rename(&inside, &beside.join(dimension))
                    .with_context(|| format!("sposto {}", inside.display()))?;
            }
        }
        return Ok(());
    }
    let [vanilla, papers] = generation_files(&world);
    let mut moves = Vec::new();
    if papers.is_file() && !vanilla.exists() {
        moves.push((papers, vanilla));
    }
    for (suffix, dimension) in [("_nether", "DIM-1"), ("_the_end", "DIM1")] {
        let source = folder.join(format!("{level}{suffix}")).join(dimension);
        let target = world.join(dimension);
        if !source.is_dir() {
            continue;
        }
        ensure!(
            !target.exists(),
            "questo mondo ha due copie di {dimension}, una dentro e una accanto: Cairn non sceglie al posto tuo"
        );
        moves.push((source, target));
    }
    for (source, target) in moves {
        fs::create_dir_all(target.parent().context("cartella del mondo")?)?;
        rename(&source, &target).with_context(|| format!("sposto {}", source.display()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Dir;

    fn put(path: PathBuf) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "x").unwrap();
    }

    #[test]
    fn moves_every_part_or_none() {
        let dir = Dir::new("parts");
        let (home, library) = (dir.0.join("home"), dir.0.join("library"));
        put(home.join("città/level.dat"));
        put(home.join("città_nether/DIM-1/region/r.0.0.mca"));
        put(home.join("città_vecchia/level.dat"));

        // Something in the way of the second part: the first must not move either.
        fs::create_dir_all(library.join("world_nether")).unwrap();
        assert!(move_parts(&home, "città", &library, "world").is_err());
        assert!(home.join("città/level.dat").exists() && !library.join("world").exists());

        fs::remove_dir(library.join("world_nether")).unwrap();
        move_parts(&home, "città", &library, "world").unwrap();
        assert!(library.join("world_nether/DIM-1/region/r.0.0.mca").exists());
        assert!(home.join("città_vecchia/level.dat").exists() && !home.join("città").exists());
        assert!(move_parts(&home, "città", &library, "other").is_err());
    }

    #[test]
    fn a_paper_world_opens_on_vanilla() {
        let dir = Dir::new("adapt");
        put(dir.0.join("world/level.dat"));
        put(dir.0.join("world_nether/DIM-1/region/r.0.0.mca"));
        put(dir.0.join("world_nether/uid.dat"));
        put(dir.0.join("world").join(OVERWORLD).join(GENERATION));
        adapt(&dir.0, "world", true).unwrap();
        assert!(!dir.0.join("world/DIM-1").exists());
        for _ in 0..2 {
            adapt(&dir.0, "world", false).unwrap();
            assert!(dir.0.join("world/DIM-1/region/r.0.0.mca").exists());
            assert!(dir.0.join("world").join(GENERATION).exists());
            assert!(dir.0.join("world_nether/uid.dat").exists());
        }
        // Back to Paper: the same Nether, not a new one.
        adapt(&dir.0, "world", true).unwrap();
        assert!(dir.0.join("world_nether/DIM-1/region/r.0.0.mca").exists());
        adapt(&dir.0, "world", false).unwrap();
        put(dir.0.join("world_nether/DIM-1/region/r.0.0.mca"));
        assert!(adapt(&dir.0, "world", false).is_err());
    }
}
