//! A light look at Forge and NeoForge entry classes: a client type in a field,
//! method signature or supertype of the `@Mod` class crashes a server, while the
//! same reference inside a method body is normally guarded and fine.
//!
//! Fabric mods before 26.1 use intermediary names, which this cannot read.

use crate::metadata::entry;
use std::io::{Read, Seek};

const MAX_CLASS: u64 = 1024 * 1024;
const MAX_CLASSES: usize = 4000;

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (head, tail) = (self.0.get(..n)?, self.0.get(n..)?);
        self.0 = tail;
        Some(head)
    }
    fn u8(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }
    fn u16(&mut self) -> Option<u16> {
        Some(u16::from_be_bytes(self.take(2)?.try_into().ok()?))
    }
    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_be_bytes(self.take(4)?.try_into().ok()?))
    }
}

fn is_client(name: &str) -> bool {
    name.contains("net/minecraft/client/")
}

/// Returns the client type the class links against, if it is an entry class.
fn inspect(class: &[u8]) -> Option<String> {
    let mut r = Reader(class);
    if r.u32()? != 0xCAFE_BABE {
        return None;
    }
    r.u32()?; // version
    let count = r.u16()?;
    let mut utf8 = vec![None::<&[u8]>; count as usize];
    let mut classes = vec![0u16; count as usize];
    let mut i = 1;
    while i < count as usize {
        let tag = r.u8()?;
        match tag {
            1 => {
                let length = r.u16()? as usize;
                utf8[i] = Some(r.take(length)?);
            }
            7 => classes[i] = r.u16()?,
            8 | 16 | 19 | 20 => drop(r.take(2)?),
            15 => drop(r.take(3)?),
            3 | 4 | 9 | 10 | 11 | 12 | 17 | 18 => drop(r.take(4)?),
            5 | 6 => {
                r.take(8)?;
                i += 1; // longs and doubles use two slots
            }
            _ => return None,
        }
        i += 1;
    }
    let string = |index: u16| utf8.get(index as usize).copied().flatten().map(String::from_utf8_lossy);
    let entry_point = utf8
        .iter()
        .flatten()
        .any(|s| *s == b"Lnet/minecraftforge/fml/common/Mod;" || *s == b"Lnet/neoforged/fml/common/Mod;");
    if !entry_point {
        return None;
    }
    r.take(4)?; // access flags, this class
    let class_name = |index: u16| classes.get(index as usize).and_then(|&n| string(n));
    let mut linked = vec![class_name(r.u16()?)];
    for _ in 0..r.u16()? {
        linked.push(class_name(r.u16()?));
    }
    // Fields, then methods: same layout.
    for _ in 0..2 {
        for _ in 0..r.u16()? {
            r.take(4)?; // access flags, name
            linked.push(string(r.u16()?));
            for _ in 0..r.u16()? {
                r.u16()?;
                let length = r.u32()? as usize;
                r.take(length)?;
            }
        }
    }
    linked.into_iter().flatten().find(|n| is_client(n)).map(|n| n.into_owned())
}

pub fn client_entrypoint<R: Read + Seek>(jar: R) -> Option<String> {
    let mut zip = zip::ZipArchive::new(jar).ok()?;
    let names: Vec<String> = zip
        .file_names()
        .flatten()
        .filter(|n| n.ends_with(".class"))
        .take(MAX_CLASSES)
        .map(|n| n.into_owned())
        .collect();
    names.iter().find_map(|name| inspect(&entry(&mut zip, name, MAX_CLASS)?))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A minimal `@Mod` class with one method of the given descriptor.
    pub(crate) fn mod_class(descriptor: &str) -> Vec<u8> {
        let mut out = vec![0xCA, 0xFE, 0xBA, 0xBE, 0, 0, 0, 65, 0, 6];
        for s in ["Lnet/neoforged/fml/common/Mod;", descriptor, "m", "A"] {
            out.push(1);
            out.extend((s.len() as u16).to_be_bytes());
            out.extend(s.bytes());
        }
        out.extend([7, 0, 4]); // #5 = Class #4
        out.extend([0, 0, 0, 5, 0, 5, 0, 0]); // flags, this, super, no interfaces
        out.extend([0, 0, 0, 1, 0, 0, 0, 3, 0, 2, 0, 0]); // no fields, one method
        out
    }

    #[test]
    fn client_types_in_signatures_are_found() {
        let bad = mod_class("(Lnet/minecraft/client/Minecraft;)V");
        assert_eq!(inspect(&bad).unwrap(), "(Lnet/minecraft/client/Minecraft;)V");
        assert!(inspect(&mod_class("()V")).is_none());
        assert!(inspect(b"junk").is_none());
    }
}
