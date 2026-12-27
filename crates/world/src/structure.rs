//! Blocks to put in a running server: from a Sponge `.schem`, a structure
//! block `.nbt`, or a piece of another world.

use crate::{chunks, compound, int, long, read_nbt, text, Compound, DIMENSION_FOLDERS};
use anyhow::{bail, ensure, Context, Result};
use fastnbt::Value;
use std::{collections::HashMap, fs, path::Path};

/// As many as the plugin changes in one go.
pub const MAX_BLOCKS: usize = 500_000;

#[derive(Debug, Default, PartialEq)]
pub struct Structure {
    pub size: [i32; 3],
    /// Full names, such as `minecraft:oak_log[axis=y]`.
    pub palette: Vec<String>,
    /// x, y, z from the lowest corner, and the place in the palette.
    pub blocks: Vec<[i32; 4]>,
}

impl Structure {
    fn index(&mut self, known: &mut HashMap<String, i32>, name: String) -> i32 {
        *known.entry(name).or_insert_with_key(|name| {
            self.palette.push(name.clone());
            self.palette.len() as i32 - 1
        })
    }

    /// Without air, a structure keeps what is around it.
    pub fn without_air(mut self) -> Self {
        let air: Vec<bool> = self.palette.iter().map(|name| is_air(name)).collect();
        self.blocks.retain(|b| !air[b[3] as usize]);
        self
    }
}

fn is_air(name: &str) -> bool {
    matches!(name, "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air" | "minecraft:structure_void")
}

/// `Name` and `Properties`, as chunks and structure blocks write a block.
fn block_name(state: &Compound) -> Result<String> {
    let name = text(state.get("Name")).context("un blocco è senza nome")?;
    let Some(properties) = compound(state.get("Properties")).filter(|p| !p.is_empty()) else {
        return Ok(name);
    };
    let mut pairs: Vec<String> =
        properties.iter().filter_map(|(key, value)| Some(format!("{key}={}", text(Some(value))?))).collect();
    pairs.sort();
    Ok(format!("{name}[{}]", pairs.join(",")))
}

fn volume(size: [i32; 3]) -> Result<usize> {
    let cells = size.iter().try_fold(1usize, |all, side| {
        usize::try_from(*side).ok().filter(|s| *s > 0).and_then(|side| all.checked_mul(side))
    });
    let cells = cells.context("dimensioni della struttura non valide")?;
    ensure!(cells <= 50_000_000, "la struttura è troppo grande");
    Ok(cells)
}

pub fn read_structure(path: &Path) -> Result<Structure> {
    let root = read_nbt(path)?;
    // Version 3 wraps everything in one more compound.
    let root = compound(root.get("Schematic")).cloned().unwrap_or(root);
    let found = if root.contains_key("Width") {
        sponge(&root)?
    } else if root.contains_key("blocks") && root.contains_key("size") {
        structure_block(&root)?
    } else {
        bail!("formato non riconosciuto: servono file .schem (Sponge) o .nbt (blocco struttura)")
    };
    ensure!(!found.blocks.is_empty(), "la struttura è vuota");
    Ok(found)
}

fn sponge(root: &Compound) -> Result<Structure> {
    // Sides are unsigned, which NBT does not have.
    let side = |key: &str| long(root.get(key)).map(|n| i32::from(n as u16));
    let size = [
        side("Width").context("manca la larghezza")?,
        side("Height").context("manca l'altezza")?,
        side("Length").context("manca la profondità")?,
    ];
    let cells = volume(size)?;
    // Version 3 has them in `Blocks`, version 2 at the top.
    let inner = compound(root.get("Blocks"));
    let palette = compound(inner.unwrap_or(root).get("Palette")).context("manca la tavolozza")?;
    let data = inner.map_or_else(|| root.get("BlockData"), |b| b.get("Data"));
    let Some(Value::ByteArray(data)) = data else { bail!("mancano i blocchi") };

    let mut names = HashMap::new();
    for (name, index) in palette {
        names.insert(int(Some(index)).context("tavolozza non valida")?, name.clone());
    }
    let (mut found, mut known) = (Structure { size, ..Default::default() }, HashMap::new());
    let mut bytes = data.iter().map(|b| *b as u8);
    for cell in 0..cells {
        // Variable length: seven bits at a time.
        let (mut value, mut shift) = (0u32, 0);
        loop {
            let byte = bytes.next().context("i blocchi finiscono prima del previsto")?;
            ensure!(shift < 35, "blocchi non validi");
            value |= u32::from(byte & 127).wrapping_shl(shift);
            shift += 7;
            if byte < 128 {
                break;
            }
        }
        let name = names.get(&(value as i32)).context("un blocco non è nella tavolozza")?;
        if name == "minecraft:structure_void" {
            continue;
        }
        ensure!(found.blocks.len() < MAX_BLOCKS, "la struttura supera {MAX_BLOCKS} blocchi");
        let index = found.index(&mut known, name.clone());
        let (width, length) = (size[0] as usize, size[2] as usize);
        let layer = width * length;
        found.blocks.push([
            (cell % width) as i32,
            (cell / layer) as i32,
            (cell % layer / width) as i32,
            index,
        ]);
    }
    Ok(found)
}

fn list(value: Option<&Value>) -> Option<&Vec<Value>> {
    match value? {
        Value::List(all) => Some(all),
        _ => None,
    }
}

fn triple(value: Option<&Value>) -> Option<[i32; 3]> {
    let all: Vec<i32> = list(value)?.iter().map(|v| int(Some(v))).collect::<Option<_>>()?;
    all.try_into().ok()
}

fn structure_block(root: &Compound) -> Result<Structure> {
    let size = triple(root.get("size")).context("dimensioni della struttura non valide")?;
    volume(size)?;
    // Ruined houses and the like carry several palettes: the first will do.
    let palette = list(root.get("palette"))
        .or_else(|| list(list(root.get("palettes"))?.first()))
        .context("manca la tavolozza")?;
    let palette: Vec<String> = palette
        .iter()
        .map(|state| block_name(compound(Some(state)).context("tavolozza non valida")?))
        .collect::<Result<_>>()?;
    let blocks = list(root.get("blocks")).context("mancano i blocchi")?;
    ensure!(blocks.len() <= MAX_BLOCKS, "la struttura supera {MAX_BLOCKS} blocchi");
    let mut found = Structure { size, palette, blocks: Vec::with_capacity(blocks.len()) };
    for block in blocks {
        let block = compound(Some(block)).context("blocco non valido")?;
        let [x, y, z] = triple(block.get("pos")).context("blocco senza posizione")?;
        let state = int(block.get("state")).context("blocco senza stato")?;
        ensure!((0..found.palette.len() as i32).contains(&state), "un blocco non è nella tavolozza");
        if found.palette[state as usize] != "minecraft:structure_void" {
            found.blocks.push([x, y, z, state]);
        }
    }
    Ok(found)
}

/// The blocks of `world` between two corners, both included. Land that was
/// never made is left out. Only for worlds of 1.18 and later.
pub fn cut(world: &Path, from: [i32; 3], to: [i32; 3]) -> Result<Structure> {
    let low = [0, 1, 2].map(|i: usize| from[i].min(to[i]));
    let high = [0, 1, 2].map(|i: usize| from[i].max(to[i]));
    let size = [0, 1, 2].map(|i: usize| high[i].saturating_sub(low[i]).saturating_add(1));
    let cells = volume(size)?;
    ensure!(cells <= MAX_BLOCKS, "la zona supera {MAX_BLOCKS} blocchi: scegline una più piccola");
    let new = crate::inspect(world)?.data_version.is_some_and(|v| v >= DIMENSION_FOLDERS);
    let folder = if new { world.join("dimensions/minecraft/overworld/region") } else { world.join("region") };

    let (mut found, mut known) = (Structure { size, ..Default::default() }, HashMap::new());
    for chunk_x in low[0] >> 4..=high[0] >> 4 {
        for chunk_z in low[2] >> 4..=high[2] >> 4 {
            let file = folder.join(format!("r.{}.{}.mca", chunk_x >> 5, chunk_z >> 5));
            let Ok(mut file) = fs::File::open(file) else { continue };
            let slot = (chunk_x & 31) + (chunk_z & 31) * 32;
            let Some(Value::Compound(chunk)) = chunks::read_chunk(&mut file, slot as usize)? else {
                continue;
            };
            let sections = list(chunk.get("sections")).context(
                "questo mondo è di una versione prima della 1.18: aprilo prima con un server recente",
            )?;
            for section in sections.iter().filter_map(|s| compound(Some(s))) {
                let base = int(section.get("Y")).context("sezione non valida")? * 16;
                if base > high[1] || base + 15 < low[1] {
                    continue;
                }
                let Some(states) = compound(section.get("block_states")) else { continue };
                let palette: Vec<String> = list(states.get("palette"))
                    .context("sezione senza tavolozza")?
                    .iter()
                    .map(|s| block_name(compound(Some(s)).context("tavolozza non valida")?))
                    .collect::<Result<_>>()?;
                let data: &[i64] = match states.get("data") {
                    Some(Value::LongArray(data)) => data,
                    _ => &[],
                };
                // At least four bits each, and never across two numbers.
                let bits = (usize::BITS - (palette.len().max(1) - 1).leading_zeros()).max(4) as usize;
                for y in low[1].max(base)..=high[1].min(base + 15) {
                    for z in low[2].max(chunk_z << 4)..=high[2].min((chunk_z << 4) + 15) {
                        for x in low[0].max(chunk_x << 4)..=high[0].min((chunk_x << 4) + 15) {
                            let at = (((y - base) << 8) | ((z & 15) << 4) | (x & 15)) as usize;
                            let index = if data.is_empty() {
                                0
                            } else {
                                let long = *data.get(at / (64 / bits)).context("sezione tagliata")? as u64;
                                (long >> (at % (64 / bits) * bits)) as usize & ((1 << bits) - 1)
                            };
                            let name = palette.get(index).context("un blocco non è nella tavolozza")?;
                            let index = found.index(&mut known, name.clone());
                            found.blocks.push([x - low[0], y - low[1], z - low[2], index]);
                        }
                    }
                }
            }
        }
    }
    ensure!(!found.blocks.is_empty(), "in quella zona il mondo è vuoto");
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{old_world, write_nbt, Dir};
    use std::io::Write;

    fn map(entries: Vec<(&str, Value)>) -> Value {
        Value::Compound(entries.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
    }

    fn ints(values: &[i32]) -> Value {
        Value::List(values.iter().map(|n| Value::Int(*n)).collect())
    }

    fn name(text: &str) -> Value {
        Value::String(text.into())
    }

    #[test]
    fn reads_both_versions_of_schem() {
        let dir = Dir::new("schem");
        let path = dir.0.join("a.schem");
        let palette = map(vec![
            ("minecraft:air", Value::Int(0)),
            ("minecraft:stone", Value::Int(200)),
            ("minecraft:structure_void", Value::Int(1)),
        ]);
        // 200 takes two bytes.
        let data = || Value::ByteArray(fastnbt::ByteArray::new(vec![0, -56, 1, 1, -56, 1]));
        let sides =
            || vec![("Width", Value::Short(2)), ("Height", Value::Short(2)), ("Length", Value::Short(1))];
        let mut two = sides();
        two.extend([("Palette", palette.clone()), ("BlockData", data())]);
        write_nbt(&path, &map(two));
        let old = read_structure(&path).unwrap();
        assert_eq!(old.palette, ["minecraft:air", "minecraft:stone"]);
        assert_eq!(old.blocks, [[0, 0, 0, 0], [1, 0, 0, 1], [1, 1, 0, 1]]);

        let mut three = sides();
        three.push(("Blocks", map(vec![("Palette", palette), ("Data", data())])));
        write_nbt(&path, &map(vec![("Schematic", map(three))]));
        assert_eq!(read_structure(&path).unwrap(), old);
        assert_eq!(old.without_air().blocks.len(), 2);

        let mut short = sides();
        short.extend([
            ("Palette", map(vec![])),
            ("BlockData", Value::ByteArray(fastnbt::ByteArray::new(vec![]))),
        ]);
        write_nbt(&path, &map(short));
        assert!(read_structure(&path).is_err());
    }

    #[test]
    fn reads_structure_blocks() {
        let dir = Dir::new("structure");
        let path = dir.0.join("a.nbt");
        let log = map(vec![
            ("Name", name("minecraft:oak_log")),
            ("Properties", map(vec![("waterlogged", name("false")), ("axis", name("y"))])),
        ]);
        let block = |state: i32| map(vec![("pos", ints(&[1, 2, 3])), ("state", Value::Int(state))]);
        let file = |state: i32| {
            map(vec![
                ("size", ints(&[4, 4, 4])),
                ("palette", Value::List(vec![log.clone()])),
                ("blocks", Value::List(vec![block(state)])),
            ])
        };
        write_nbt(&path, &file(0));
        let found = read_structure(&path).unwrap();
        assert_eq!(found.palette, ["minecraft:oak_log[axis=y,waterlogged=false]"]);
        assert_eq!(found.blocks, [[1, 2, 3, 0]]);
        write_nbt(&path, &file(1));
        assert!(read_structure(&path).is_err());
    }

    #[test]
    fn cuts_a_piece_out_of_a_world() {
        let dir = Dir::new("cut");
        old_world(&dir.0);
        // One section with five kinds of block, so four bits each.
        let kinds = ["air", "stone", "dirt", "sand", "clay"];
        let palette = kinds.iter().map(|k| map(vec![("Name", name(&format!("minecraft:{k}")))])).collect();
        let mut data = vec![0i64; 256];
        // Block 17, 1, 2 of the world is 1, 1, 2 of chunk 1, 0.
        let at = 1 << 8 | 2 << 4 | 1;
        data[at / 16] |= 4 << (at % 16 * 4);
        let states = map(vec![
            ("palette", Value::List(palette)),
            ("data", Value::LongArray(fastnbt::LongArray::new(data))),
        ]);
        let section = map(vec![("Y", Value::Byte(0)), ("block_states", states)]);
        let chunk = map(vec![("sections", Value::List(vec![section]))]);
        let mut packed = flate2::write::ZlibEncoder::new(vec![2u8], flate2::Compression::fast());
        packed.write_all(&fastnbt::to_bytes(&chunk).unwrap()).unwrap();
        let packed = packed.finish().unwrap();
        let mut region = vec![0u8; 8192];
        region[4..8].copy_from_slice(&[0, 0, 2, 1]);
        region.extend((packed.len() as u32).to_be_bytes());
        region.extend(packed);
        fs::write(dir.0.join("region/r.0.0.mca"), region).unwrap();

        let piece = cut(&dir.0, [18, 1, 2], [16, 1, 2]).unwrap();
        assert_eq!((piece.size, piece.palette.len()), ([3, 1, 1], 2));
        let clay = piece.blocks.iter().find(|b| piece.palette[b[3] as usize] == "minecraft:clay").unwrap();
        assert_eq!(clay[..3], [1, 0, 0]);
        assert!(cut(&dir.0, [100, 0, 0], [101, 0, 0]).is_err());
        assert!(cut(&dir.0, [0, 0, 0], [1000, 100, 1000]).is_err());
    }
}
