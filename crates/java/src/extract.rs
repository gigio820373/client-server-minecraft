//! Archive extraction that cannot write outside the destination.

use anyhow::{bail, ensure, Context, Result};
use std::{fs, io, path::Path};

const MAX_ENTRIES: usize = 50_000;
const MAX_BYTES: u64 = 2 * 1024 * 1024 * 1024;

pub(crate) fn extract(archive: &Path, file_name: &str, target: &Path) -> Result<()> {
    fs::create_dir_all(target)?;
    if file_name.ends_with(".zip") {
        unzip(archive, target)
    } else if file_name.ends_with(".tar.gz") {
        untar(archive, target)
    } else {
        bail!("unsupported archive type: {file_name}")
    }
}

fn unzip(archive: &Path, target: &Path) -> Result<()> {
    let mut zip = zip::ZipArchive::new(fs::File::open(archive)?)?;
    ensure!(zip.len() <= MAX_ENTRIES, "too many files in the archive");
    let mut total = 0;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i)?;
        let relative = entry.enclosed_name().with_context(|| format!("unsafe path: {:?}", entry.name()))?;
        let path = target.join(relative);
        if entry.is_dir() {
            fs::create_dir_all(&path)?;
            continue;
        }
        fs::create_dir_all(path.parent().context("entry without parent")?)?;
        // Count real bytes: declared sizes can lie.
        let mut limited = io::Read::take(&mut entry, MAX_BYTES - total + 1);
        total += io::copy(&mut limited, &mut fs::File::create(&path)?)?;
        ensure!(total <= MAX_BYTES, "archive expands beyond the size limit");
    }
    Ok(())
}

fn untar(archive: &Path, target: &Path) -> Result<()> {
    let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(fs::File::open(archive)?));
    let (mut count, mut total) = (0, 0u64);
    for entry in tar.entries()? {
        let mut entry = entry?;
        count += 1;
        total = total.saturating_add(entry.size());
        ensure!(count <= MAX_ENTRIES && total <= MAX_BYTES, "archive exceeds the limits");
        // `unpack_in` refuses `..` and paths that leave through a symlink.
        ensure!(entry.unpack_in(target)?, "unsafe path in the archive");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn zip_slip_is_rejected() {
        let root = std::env::temp_dir().join(format!("cairn-slip-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let archive = root.join("evil.zip");
        let mut writer = zip::ZipWriter::new(fs::File::create(&archive).unwrap());
        writer.start_file("../escaped.txt", zip::write::SimpleFileOptions::default()).unwrap();
        writer.write_all(b"x").unwrap();
        writer.finish().unwrap();

        assert!(extract(&archive, "evil.zip", &root.join("out")).is_err());
        assert!(!root.join("escaped.txt").exists());
        let _ = fs::remove_dir_all(&root);
    }
}
