//! Comparing two versions of a world chunk by chunk, to notice when something
//! already built would change.

use crate::{archive::files_below, SECTOR};
use anyhow::{Context, Result};
use fastnbt::Value;
use std::{
    fs,
    io::{Read, Seek, SeekFrom},
    path::Path,
};

/// The stored bytes of each chunk of a region file, if it has any.
fn chunk(file: &mut fs::File, entry: [u8; 4]) -> Result<Option<Vec<u8>>> {
    let start = u64::from(u32::from_be_bytes([0, entry[0], entry[1], entry[2]]));
    if start == 0 {
        return Ok(None);
    }
    file.seek(SeekFrom::Start(start * SECTOR))?;
    let mut length = [0; 4];
    file.read_exact(&mut length)?;
    // 255 sectors at most, or the file next to it for larger ones.
    let length = u32::from_be_bytes(length).min(256 * SECTOR as u32);
    let mut bytes = vec![0; length as usize];
    file.read_exact(&mut bytes)?;
    Ok(Some(bytes))
}

fn index(file: &mut fs::File) -> Result<Vec<[u8; 4]>> {
    let mut bytes = vec![0; SECTOR as usize];
    if file.metadata()?.len() < 2 * SECTOR {
        return Ok(vec![[0; 4]; 1024]);
    }
    file.read_exact(&mut bytes)?;
    Ok(bytes.as_chunks::<4>().0.to_vec())
}

/// The content of a chunk, whatever order and compression it was written with.
fn meaning(stored: &[u8]) -> Option<Value> {
    let (kind, packed) = stored.split_first()?;
    let mut plain = Vec::new();
    match kind {
        1 => flate2::read::GzDecoder::new(packed).take(crate::MAX_NBT).read_to_end(&mut plain).ok()?,
        2 => flate2::read::ZlibDecoder::new(packed).take(crate::MAX_NBT).read_to_end(&mut plain).ok()?,
        _ => return None,
    };
    if !crate::is_shallow(&plain) {
        return None;
    }
    let mut value: Value = fastnbt::from_bytes(&plain).ok()?;
    if let Value::Compound(root) = &mut value {
        // Only says when the chunk was last written.
        root.remove("LastUpdate");
    }
    Some(value)
}

/// One chunk of a region file, by its place in the index.
pub(crate) fn read_chunk(file: &mut fs::File, slot: usize) -> Result<Option<Value>> {
    file.seek(SeekFrom::Start(0))?;
    let entry = index(file)?[slot];
    let Some(stored) = chunk(file, entry)? else { return Ok(None) };
    meaning(&stored).map(Some).context("un chunk è rovinato o compresso in un modo che Cairn non legge")
}

/// How many chunks of `old` are missing or different in `new`. New chunks do
/// not count.
pub fn changed_chunks(old: &Path, new: &Path) -> Result<u64> {
    let mut changed = 0;
    for (relative, path) in files_below(old)? {
        let is_chunks = relative.ends_with(".mca")
            && relative.rsplit('/').nth(1).is_some_and(|folder| folder == "region" || folder == "entities");
        if !is_chunks {
            continue;
        }
        let mut before = fs::File::open(&path)?;
        let old_index = index(&mut before).with_context(|| format!("leggo {relative}"))?;
        let mut after = fs::File::open(new.join(&relative)).ok();
        let new_index = match &mut after {
            Some(file) => index(file)?,
            None => vec![[0; 4]; 1024],
        };
        for (old_entry, new_entry) in old_index.into_iter().zip(new_index) {
            let Some(was) = chunk(&mut before, old_entry)? else { continue };
            let is = match &mut after {
                Some(file) => chunk(file, new_entry)?,
                None => None,
            };
            let same =
                is.is_some_and(|is| is == was || (meaning(&was).is_some() && meaning(&is) == meaning(&was)));
            changed += u64::from(!same);
        }
    }
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Dir;
    use std::io::Write;

    /// A region file with these chunks, each compressed at `level`.
    fn region(path: &Path, chunks: &[(usize, i32)], level: u32) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let (mut head, mut body) = (vec![0u8; 8192], Vec::new());
        for (slot, content) in chunks {
            let value = Value::Compound(
                [
                    ("Status".to_owned(), Value::Int(*content)),
                    ("LastUpdate".to_owned(), Value::Int(level as i32)),
                ]
                .into(),
            );
            let mut out = flate2::write::ZlibEncoder::new(vec![2u8], flate2::Compression::new(level));
            out.write_all(&fastnbt::to_bytes(&value).unwrap()).unwrap();
            let packed = out.finish().unwrap();
            let start = 2 + (body.len() / 4096) as u32;
            head[slot * 4..slot * 4 + 4].copy_from_slice(&(start << 8 | 1).to_be_bytes());
            body.extend((packed.len() as u32).to_be_bytes());
            body.extend(packed);
            body.resize(body.len().next_multiple_of(4096), 0);
        }
        head.extend(body);
        fs::write(path, head).unwrap();
    }

    #[test]
    fn only_real_changes_to_old_chunks_count() {
        let dir = Dir::new("chunks");
        let (old, new) = (dir.0.join("old"), dir.0.join("new"));
        region(&old.join("region/r.0.0.mca"), &[(0, 1), (5, 2), (9, 3)], 1);
        fs::write(old.join("region/r.9.9.mca"), "").unwrap();
        // Written again elsewhere in the file, plus a new one.
        region(&new.join("region/r.0.0.mca"), &[(7, 9), (9, 3), (0, 1), (5, 2)], 9);
        assert_eq!(changed_chunks(&old, &new).unwrap(), 0);
        region(&new.join("region/r.0.0.mca"), &[(0, 1), (5, 7)], 1);
        assert_eq!(changed_chunks(&old, &new).unwrap(), 2);
        fs::remove_dir_all(&new).unwrap();
        fs::create_dir_all(&new).unwrap();
        assert_eq!(changed_chunks(&old, &new).unwrap(), 3);
    }
}
