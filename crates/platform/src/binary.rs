//! Architecture of a native executable, read from its PE or Mach-O header.

use crate::Arch;
use std::{
    fs::File,
    io::{self, Read, Seek, SeekFrom},
    path::Path,
};

const MACHO_64_LE: [u8; 4] = [0xcf, 0xfa, 0xed, 0xfe];
const MACHO_FAT: [u8; 4] = [0xca, 0xfe, 0xba, 0xbe];
const CPU_X86_64: u32 = 0x0100_0007;
const CPU_ARM64: u32 = 0x0100_000c;

/// Returns one entry per slice (more than one for universal binaries).
pub fn binary_arch(path: &Path) -> io::Result<Vec<Arch>> {
    parse(&mut File::open(path)?)
}

fn parse<R: Read + Seek>(r: &mut R) -> io::Result<Vec<Arch>> {
    let mut magic = [0; 4];
    r.read_exact(&mut magic)?;

    if magic[..2] == *b"MZ" {
        r.seek(SeekFrom::Start(0x3c))?;
        let offset = u32::from_le_bytes(read4(r)?);
        r.seek(SeekFrom::Start(u64::from(offset)))?;
        if read4(r)? != *b"PE\0\0" {
            return Err(invalid("bad PE signature"));
        }
        let mut machine = [0; 2];
        r.read_exact(&mut machine)?;
        return Ok(vec![match u16::from_le_bytes(machine) {
            0x8664 => Arch::X86_64,
            0xaa64 => Arch::Aarch64,
            _ => Arch::Other,
        }]);
    }

    let cpu = |id| match id {
        CPU_X86_64 => Arch::X86_64,
        CPU_ARM64 => Arch::Aarch64,
        _ => Arch::Other,
    };
    if magic == MACHO_64_LE {
        return Ok(vec![cpu(u32::from_le_bytes(read4(r)?))]);
    }
    if magic == MACHO_FAT {
        let count = u32::from_be_bytes(read4(r)?);
        // Java class files share this magic; their version field is >= 45.
        if count == 0 || count > 16 {
            return Err(invalid("not a universal binary"));
        }
        let mut slices = Vec::new();
        for i in 0..count {
            r.seek(SeekFrom::Start(8 + u64::from(i) * 20))?;
            slices.push(cpu(u32::from_be_bytes(read4(r)?)));
        }
        return Ok(slices);
    }
    Err(invalid("not a PE or Mach-O executable"))
}

fn read4<R: Read>(r: &mut R) -> io::Result<[u8; 4]> {
    let mut buf = [0; 4];
    r.read_exact(&mut buf)?;
    Ok(buf)
}

fn invalid(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn pe_arm64() {
        let mut pe = vec![0u8; 0x86];
        pe[..2].copy_from_slice(b"MZ");
        pe[0x3c] = 0x80;
        pe[0x80..0x86].copy_from_slice(&[b'P', b'E', 0, 0, 0x64, 0xaa]);
        assert_eq!(parse(&mut Cursor::new(pe)).unwrap(), [Arch::Aarch64]);
    }

    #[test]
    fn universal_macho() {
        let mut fat = MACHO_FAT.to_vec();
        fat.extend(2u32.to_be_bytes());
        for id in [CPU_X86_64, CPU_ARM64] {
            fat.extend(id.to_be_bytes());
            fat.extend([0; 16]);
        }
        assert_eq!(parse(&mut Cursor::new(fat)).unwrap(), [Arch::X86_64, Arch::Aarch64]);
    }

    #[test]
    fn java_class_is_rejected() {
        let class = [0xca, 0xfe, 0xba, 0xbe, 0, 0, 0, 65];
        assert!(parse(&mut Cursor::new(class)).is_err());
    }
}
