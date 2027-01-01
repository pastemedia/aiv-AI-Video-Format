//! Portable 30 fps independent JPEG frames with a little-endian offset table.
use anyhow::{Context, Result, ensure};
use jpeg_decoder::{Decoder, PixelFormat};
use tiny_skia::Pixmap;
const MAGIC: &[u8] = b"AIVMJPG1";
pub const LIMIT: usize = 64 * 1024 * 1024;
pub fn is_video(data: &[u8]) -> bool {
    data.starts_with(MAGIC)
}
fn word(data: &[u8], i: usize) -> Result<usize> {
    Ok(u32::from_le_bytes(
        data.get(i..i + 4)
            .context("short frame table")?
            .try_into()?,
    ) as usize)
}
fn jpeg(data: &[u8], i: usize) -> Result<&[u8]> {
    let start = word(data, 12 + 4 * i)?;
    let end = word(data, 16 + 4 * i)?;
    data.get(start..end).context("invalid JPEG range")
}
fn header(data: &[u8]) -> Result<[u32; 2]> {
    ensure!(data.ends_with(&[255, 217]), "incomplete JPEG");
    let mut d = Decoder::new(data);
    d.read_info()?;
    let info = d.info().context("missing JPEG header")?;
    ensure!(
        info.pixel_format == PixelFormat::RGB24
            && (1..=1280).contains(&info.width)
            && (1..=720).contains(&info.height),
        "unsupported video dimensions or colors"
    );
    Ok([info.width.into(), info.height.into()])
}
pub fn inspect(data: &[u8]) -> Result<([u32; 2], u64)> {
    let count = word(data, 8)?;
    ensure!(
        is_video(data)
            && data.len() <= LIMIT
            && (1..=900).contains(&count)
            && word(data, 12)? == 16 + 4 * count
            && word(data, 12 + 4 * count)? == data.len(),
        "invalid video table"
    );
    let size = header(jpeg(data, 0)?)?;
    for i in 1..count {
        ensure!(
            header(jpeg(data, i)?)? == size,
            "inconsistent video dimensions"
        );
    }
    Ok((size, count as u64 * 1600))
}
pub fn encode(frames: Vec<Vec<u8>>) -> Result<Vec<u8>> {
    let n = frames.len();
    ensure!((1..=900).contains(&n), "Use a video up to 30 seconds");
    let mut offset = 16 + 4 * n;
    let mut data = MAGIC.to_vec();
    data.extend((n as u32).to_le_bytes());
    for frame in &frames {
        data.extend((offset as u32).to_le_bytes());
        offset += frame.len();
        ensure!(offset <= LIMIT, "Video exceeds 64 MiB after conversion");
    }
    data.extend((offset as u32).to_le_bytes());
    for f in frames {
        data.extend(f)
    }
    inspect(&data)?;
    Ok(data)
}
pub fn frame(data: &[u8], tick: u64) -> Result<Pixmap> {
    ensure!(is_video(data) && data.len() <= LIMIT, "invalid video table");
    let i = usize::try_from(tick / 1600)
        .ok()
        .context("video frame out of range")?;
    ensure!(i < word(data, 8)? && i < 900, "video frame out of range");
    let bytes = jpeg(data, i)?;
    let [w, h] = header(bytes)?;
    let mut decoder = Decoder::new(bytes);
    decoder.set_max_decoding_buffer_size(1280 * 720 * 4);
    let rgb = decoder.decode()?;
    ensure!(
        rgb.len() == (w * h) as usize * 3,
        "inconsistent video frame dimensions"
    );
    let mut pix = Pixmap::new(w, h).context("frame allocation")?;
    for (d, s) in pix.data_mut().chunks_exact_mut(4).zip(rgb.chunks_exact(3)) {
        d[..3].copy_from_slice(s);
        d[3] = 255;
    }
    Ok(pix)
}

/// Select independent JPEGs without decoding or recompressing their pixels.
pub fn select(data: &[u8], indices: &[usize]) -> Result<Vec<u8>> {
    let count = (inspect(data)?.1 / 1600) as usize;
    ensure!(
        (1..=900).contains(&indices.len()),
        "use 1–900 output frames"
    );
    let mut total = 16 + 4 * indices.len();
    let mut frames = Vec::with_capacity(indices.len());
    for &i in indices {
        ensure!(i < count, "frame selection outside footage");
        let bytes = jpeg(data, i)?;
        total += bytes.len();
        ensure!(total <= LIMIT, "retimed footage exceeds 64 MiB");
        frames.push(bytes.to_vec());
    }
    encode(frames)
}
