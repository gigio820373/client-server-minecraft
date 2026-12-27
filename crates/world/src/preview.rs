//! Small versions of the maps Arnis draws, which can be larger than any screen.

use anyhow::{bail, ensure, Context, Result};
use std::{fs, io::BufReader, path::Path};

/// Shrinks a PNG so that no side is over `limit`, reading one row at a time.
pub fn thumbnail(path: &Path, limit: u32) -> Result<Vec<u8>> {
    let file = BufReader::new(fs::File::open(path)?);
    let mut decoder = png::Decoder::new(file);
    decoder.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
    let mut reader = decoder.read_info().context("l'anteprima è rovinata")?;
    let (width, height) = (reader.info().width, reader.info().height);
    ensure!(width > 0 && height > 0 && width <= 200_000, "l'anteprima è rovinata");
    ensure!(!reader.info().interlaced, "formato di anteprima non gestito");
    let channels = match reader.output_color_type().0 {
        png::ColorType::Rgba => 4,
        png::ColorType::GrayscaleAlpha => 2,
        _ => bail!("formato di anteprima non gestito"),
    };
    let factor = width.max(height).div_ceil(limit.max(1)).max(1);
    let (w, h) = (width.div_ceil(factor) as usize, height.div_ceil(factor) as usize);
    let mut out = vec![0u8; w * h * 4];
    // Sums of colour weighted by opacity, so that empty land does not darken edges.
    let mut sums = vec![[0u64; 5]; w];
    let mut y = 0u32;
    while let Some(row) = reader.next_row().context("l'anteprima è rovinata")? {
        for (x, pixel) in row.data().chunks(channels).enumerate() {
            let (r, g, b, a) = match *pixel {
                [r, g, b, a] => (r, g, b, a),
                [v, a] => (v, v, v, a),
                _ => continue,
            };
            let Some(sum) = sums.get_mut(x / factor as usize) else { continue };
            for (total, value) in sum.iter_mut().zip([r, g, b]) {
                *total += u64::from(value) * u64::from(a);
            }
            sum[3] += u64::from(a);
            sum[4] += 1;
        }
        y += 1;
        if y.is_multiple_of(factor) || y == height {
            let line = ((y - 1) / factor) as usize * w * 4;
            for (x, sum) in sums.iter_mut().enumerate() {
                let [r, g, b, a, n] = *sum;
                let colour = |v: u64| v.checked_div(a).unwrap_or(0) as u8;
                let pixel = [colour(r), colour(g), colour(b), a.checked_div(n).unwrap_or(0) as u8];
                out[line + x * 4..line + x * 4 + 4].copy_from_slice(&pixel);
                *sum = [0; 5];
            }
        }
    }
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, w as u32, h as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header()?.write_image_data(&out)?;
    Ok(bytes)
}

/// Width, height and colours of a small picture, without its transparency.
pub fn pixels(png: &[u8]) -> Result<(u32, u32, Vec<[u8; 3]>)> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(png));
    decoder.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
    let mut reader = decoder.read_info().context("l'immagine è rovinata")?;
    let (width, height) = (reader.info().width, reader.info().height);
    ensure!(width > 0 && height > 0 && width <= 4096 && height <= 4096, "l'immagine è troppo grande");
    ensure!(reader.output_color_type().0 == png::ColorType::Rgba, "formato di immagine non gestito");
    let mut bytes = vec![0; width as usize * height as usize * 4];
    reader.next_frame(&mut bytes).context("l'immagine è rovinata")?;
    Ok((width, height, bytes.as_chunks::<4>().0.iter().map(|[r, g, b, _]| [*r, *g, *b]).collect()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Dir;

    #[test]
    fn a_large_map_becomes_small_and_keeps_its_colours() {
        let dir = Dir::new("preview");
        let path = dir.0.join("a.png");
        let (w, h) = (300u32, 100u32);
        let data: Vec<u8> =
            (0..w * h).flat_map(|i| if i % w < 150 { [255, 0, 0] } else { [0, 0, 255] }).collect();
        let mut encoder = png::Encoder::new(fs::File::create(&path).unwrap(), w, h);
        encoder.set_color(png::ColorType::Rgb);
        encoder.write_header().unwrap().write_image_data(&data).unwrap();
        let small = thumbnail(&path, 64).unwrap();
        fs::write(&path, &small).unwrap();
        let (w, h, colours) = pixels(&small).unwrap();
        assert_eq!((w, h, colours[0], colours[59]), (60, 20, [255, 0, 0], [0, 0, 255]));
        assert!(pixels(&small[..60]).is_err());
        let mut reader =
            png::Decoder::new(BufReader::new(fs::File::open(&path).unwrap())).read_info().unwrap();
        assert_eq!((reader.info().width, reader.info().height), (60, 20));
        let row = reader.next_row().unwrap().unwrap();
        assert_eq!((&row.data()[..4], &row.data()[59 * 4..]), (&[255, 0, 0, 255][..], &[0, 0, 255, 255][..]));
        fs::write(&path, "no").unwrap();
        assert!(thumbnail(&path, 64).is_err());
    }
}
