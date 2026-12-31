//! Portable lossless RGBA PNG cel/flipbook animation sequence (`video/x-aiv-cel`).
//!
//! Layout (little-endian):
//! - `[0..8]`   ASCII magic `AIVCEL01`
//! - `[8..12]`  `fps_num: u32` (1..=240 * fps_den)
//! - `[12..16]` `fps_den: u32` (1..=100000)
//! - `[16..20]` `width: u32` (1..=1920)
//! - `[20..24]` `height: u32` (1..=1080)
//! - `[24..28]` `frame_count: u32` (1..=3600)
//! - `[28..32]` `flags: u32` (bit 0 = looping, remaining bits reserved/0)
//! - `[32..36 + 4*N]` `(N + 1)` u32 byte offsets of independent RGBA PNG frames.
use anyhow::{Context, Result, ensure};
use tiny_skia::Pixmap;

const MAGIC: &[u8] = b"AIVCEL01";
pub const LIMIT: usize = 64 * 1024 * 1024;
pub const MAX_FRAMES: usize = 3600;
pub const MAX_WIDTH: u32 = 1920;
pub const MAX_HEIGHT: u32 = 1080;
pub const FLAG_LOOP: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CelInfo {
    pub size: [u32; 2],
    pub fps: [u32; 2],
    pub frames: u32,
    pub duration_ticks: u64,
    pub looping: bool,
}

pub fn is_cel(data: &[u8]) -> bool {
    data.starts_with(MAGIC)
}

fn word(data: &[u8], i: usize) -> Result<u32> {
    Ok(u32::from_le_bytes(
        data.get(i..i + 4)
            .context("short cel header or table")?
            .try_into()?,
    ))
}

fn png_header_size(data: &[u8]) -> Result<[u32; 2]> {
    ensure!(
        data.len() >= 24 && data.starts_with(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR"),
        "cel frame must be PNG"
    );
    let w = u32::from_be_bytes(data[16..20].try_into().unwrap());
    let h = u32::from_be_bytes(data[20..24].try_into().unwrap());
    ensure!(
        (1..=MAX_WIDTH).contains(&w) && (1..=MAX_HEIGHT).contains(&h),
        "cel frame dimensions exceed 1920x1080"
    );
    Ok([w, h])
}

fn frame_slice(data: &[u8], i: usize) -> Result<&[u8]> {
    let start = word(data, 32 + 4 * i)? as usize;
    let end = word(data, 36 + 4 * i)? as usize;
    ensure!(start < end && end <= data.len(), "invalid cel frame range");
    Ok(&data[start..end])
}

pub fn inspect(data: &[u8]) -> Result<CelInfo> {
    ensure!(
        is_cel(data) && data.len() <= LIMIT && data.len() >= 40,
        "invalid cel container"
    );
    let fps_num = word(data, 8)?;
    let fps_den = word(data, 12)?;
    let w = word(data, 16)?;
    let h = word(data, 20)?;
    let count = word(data, 24)? as usize;
    let flags = word(data, 28)?;
    ensure!(
        fps_den > 0
            && fps_den <= 100_000
            && fps_num >= fps_den
            && fps_num <= 240 * fps_den
            && (1..=MAX_WIDTH).contains(&w)
            && (1..=MAX_HEIGHT).contains(&h)
            && (1..=MAX_FRAMES).contains(&count)
            && (flags & !FLAG_LOOP) == 0,
        "invalid cel metadata"
    );
    let table_end = 36usize
        .checked_add(4 * count)
        .context("cel table overflow")?;
    ensure!(
        data.len() >= table_end
            && word(data, 32)? as usize == table_end
            && word(data, 32 + 4 * count)? as usize == data.len(),
        "invalid cel offset table"
    );
    let mut prev = table_end;
    for i in 0..count {
        let next = word(data, 36 + 4 * i)? as usize;
        ensure!(
            next > prev && next <= data.len(),
            "invalid cel frame offset"
        );
        let sz = png_header_size(&data[prev..next])?;
        ensure!(sz == [w, h], "inconsistent cel frame dimensions");
        prev = next;
    }
    let duration_ticks = (u128::from(count as u64) * 48_000 * u128::from(fps_den))
        .div_ceil(u128::from(fps_num)) as u64;
    Ok(CelInfo {
        size: [w, h],
        fps: [fps_num, fps_den],
        frames: count as u32,
        duration_ticks,
        looping: (flags & FLAG_LOOP) != 0,
    })
}

pub fn encode(frames: Vec<Vec<u8>>, fps: [u32; 2], looping: bool) -> Result<Vec<u8>> {
    let n = frames.len();
    ensure!(
        (1..=MAX_FRAMES).contains(&n),
        "cel sequence requires 1..=3600 frames"
    );
    ensure!(
        fps[1] > 0 && fps[1] <= 100_000 && fps[0] >= fps[1] && fps[0] <= 240 * fps[1],
        "invalid cel fps"
    );
    let [w, h] = png_header_size(&frames[0])?;
    for f in &frames {
        ensure!(png_header_size(f)? == [w, h], "inconsistent cel frame size");
        Pixmap::decode_png(f).context("invalid PNG in cel sequence")?;
    }
    let mut offset = 36 + 4 * n;
    let mut data = Vec::with_capacity(offset + frames.iter().map(Vec::len).sum::<usize>());
    data.extend_from_slice(MAGIC);
    data.extend_from_slice(&fps[0].to_le_bytes());
    data.extend_from_slice(&fps[1].to_le_bytes());
    data.extend_from_slice(&w.to_le_bytes());
    data.extend_from_slice(&h.to_le_bytes());
    data.extend_from_slice(&(n as u32).to_le_bytes());
    data.extend_from_slice(&(if looping { FLAG_LOOP } else { 0 }).to_le_bytes());
    for f in &frames {
        data.extend_from_slice(&(offset as u32).to_le_bytes());
        offset = offset.checked_add(f.len()).context("cel size overflow")?;
        ensure!(offset <= LIMIT, "cel sequence exceeds 64 MiB");
    }
    data.extend_from_slice(&(offset as u32).to_le_bytes());
    for f in frames {
        data.extend_from_slice(&f);
    }
    inspect(&data)?;
    Ok(data)
}

pub fn frame_index(data: &[u8], tick: u64) -> Result<usize> {
    ensure!(
        is_cel(data) && data.len() <= LIMIT && data.len() >= 40,
        "invalid cel container"
    );
    let fps_num = u128::from(word(data, 8)?);
    let fps_den = u128::from(word(data, 12)?);
    let count = word(data, 24)? as usize;
    let flags = word(data, 28)?;
    ensure!(
        fps_num > 0 && fps_den > 0 && (1..=MAX_FRAMES).contains(&count),
        "invalid cel metadata"
    );
    let raw = ((u128::from(tick) * fps_num) / (48_000u128 * fps_den)) as usize;
    if (flags & FLAG_LOOP) != 0 {
        Ok(raw % count)
    } else {
        ensure!(raw < count, "cel frame out of range");
        Ok(raw)
    }
}

pub fn frame_by_index(data: &[u8], index: usize) -> Result<Pixmap> {
    let w = word(data, 16)?;
    let h = word(data, 20)?;
    let count = word(data, 24)? as usize;
    ensure!(index < count, "cel frame out of range");
    let bytes = frame_slice(data, index)?;
    let pix = Pixmap::decode_png(bytes).context("corrupt cel PNG frame")?;
    ensure!(
        pix.width() == w && pix.height() == h,
        "inconsistent decoded cel frame dimensions"
    );
    Ok(pix)
}

pub fn frame(data: &[u8], tick: u64) -> Result<Pixmap> {
    let idx = frame_index(data, tick)?;
    frame_by_index(data, idx)
}

/// Rasterize a sequence of SVG or PNG frames at `size` into a lossless RGBA `AIVCEL01` asset.
pub fn encode_frames_mixed(
    frames: &[&[u8]],
    size: [u32; 2],
    fps: [u32; 2],
    looping: bool,
) -> Result<Vec<u8>> {
    ensure!(
        (1..=MAX_WIDTH).contains(&size[0]) && (1..=MAX_HEIGHT).contains(&size[1]),
        "cel size must be within 1920x1080"
    );
    let mut encoded = Vec::with_capacity(frames.len());
    for raw in frames {
        if crate::is_png(raw) {
            let sz = png_header_size(raw)?;
            ensure!(sz == size, "PNG cel frame dimensions must match cel size");
            encoded.push(raw.to_vec());
        } else {
            let mut pix = Pixmap::new(size[0], size[1]).context("cel frame canvas")?;
            crate::draw_svg(
                raw,
                [size[0] as f32, size[1] as f32],
                tiny_skia::Transform::identity(),
                &mut pix,
            )?;
            encoded.push(pix.encode_png()?);
        }
    }
    encode(encoded, fps, looping)
}
