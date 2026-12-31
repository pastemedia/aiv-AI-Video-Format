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

/// Return the raw lossless RGBA PNG bytes for cel frame `i` without re-encoding.
pub fn frame_png(data: &[u8], i: usize) -> Result<&[u8]> {
    let info = inspect(data)?;
    ensure!(i < info.frames as usize, "cel frame index out of range");
    frame_slice(data, i)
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
        Ok(raw.min(count - 1))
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

/// Slice a grid sprite sheet PNG (`cols` x `rows`) into lossless RGBA `AIVCEL01` frames,
/// optionally removing a solid/green-screen background via soft-edge chroma keying with spill suppression.
pub fn encode_sprite_sheet(
    sheet_png: &[u8],
    cols: u32,
    rows: u32,
    fps: [u32; 2],
    looping: bool,
    chroma_key: Option<([u8; 3], u8)>,
    frame_limit: Option<usize>,
) -> Result<Vec<u8>> {
    ensure!(crate::is_png(sheet_png), "sprite sheet must be a PNG");
    ensure!(
        (1..=64).contains(&cols) && (1..=64).contains(&rows),
        "sprite sheet grid must be 1..=64 per axis"
    );
    let src = Pixmap::decode_png(sheet_png).context("decode sprite sheet PNG")?;
    let sw = src.width();
    let sh = src.height();
    ensure!(
        sw % cols == 0 && sh % rows == 0,
        "sprite sheet {}x{} is not evenly divisible by {}x{}",
        sw,
        sh,
        cols,
        rows
    );
    let fw = sw / cols;
    let fh = sh / rows;
    ensure!(
        (1..=MAX_WIDTH).contains(&fw) && (1..=MAX_HEIGHT).contains(&fh),
        "sliced frame {}x{} exceeds 1920x1080",
        fw,
        fh
    );
    let total = (cols as usize) * (rows as usize);
    let count = frame_limit.unwrap_or(total).min(total);
    ensure!(
        (1..=MAX_FRAMES).contains(&count),
        "sprite sheet frame count must be 1..={MAX_FRAMES}"
    );

    let mut frames = Vec::with_capacity(count);
    let src_data = src.data();
    for idx in 0..count {
        let c = (idx as u32) % cols;
        let r = (idx as u32) / cols;
        let ox = (c * fw) as usize;
        let oy = (r * fh) as usize;
        let mut tile = Pixmap::new(fw, fh).context("allocate cel tile")?;
        let dst = tile.data_mut();
        for y in 0..(fh as usize) {
            let s_off = 4 * ((oy + y) * (sw as usize) + ox);
            let d_off = 4 * (y * (fw as usize));
            dst[d_off..d_off + 4 * (fw as usize)]
                .copy_from_slice(&src_data[s_off..s_off + 4 * (fw as usize)]);
        }
        if let Some(([kr, kg, kb], tol)) = chroma_key {
            let tol_f = f32::from(tol).max(1.0);
            let soft = tol_f * 0.35;
            let lo = (tol_f - soft).max(0.0);
            let hi = tol_f + soft;
            let spill_hi = hi + tol_f * 0.65;
            let key_f = [f32::from(kr), f32::from(kg), f32::from(kb)];
            for px in tile.data_mut().chunks_exact_mut(4) {
                let a = px[3];
                if a == 0 {
                    continue;
                }
                let af = f32::from(a);
                let mut sr = (f32::from(px[0]) * 255.0 / af).clamp(0.0, 255.0);
                let mut sg = (f32::from(px[1]) * 255.0 / af).clamp(0.0, 255.0);
                let mut sb = (f32::from(px[2]) * 255.0 / af).clamp(0.0, 255.0);
                let dr = sr - key_f[0];
                let dg = sg - key_f[1];
                let db = sb - key_f[2];
                let dist = (dr * dr + dg * dg + db * db).sqrt();
                if dist <= lo {
                    px.copy_from_slice(&[0, 0, 0, 0]);
                } else if dist < spill_hi {
                    let factor = ((dist - lo) / (hi - lo)).clamp(0.0, 1.0);
                    // Suppress key-color spill on fringe pixels by pulling toward neutral luminance
                    let spill = (1.0 - ((dist - lo) / (spill_hi - lo)).clamp(0.0, 1.0)) * 0.75;
                    let luma = sr * 0.299 + sg * 0.587 + sb * 0.114;
                    if kg > kr && kg > kb {
                        let max_rb = sr.max(sb);
                        sg = sg.min(max_rb + (sg - max_rb) * (1.0 - spill));
                    } else if kb > kr && kb > kg {
                        let max_rg = sr.max(sg);
                        sb = sb.min(max_rg + (sb - max_rg) * (1.0 - spill));
                    } else {
                        sr += (luma - sr) * spill * 0.5;
                        sg += (luma - sg) * spill * 0.5;
                        sb += (luma - sb) * spill * 0.5;
                    }
                    let new_a = (af * factor).round().clamp(0.0, 255.0) as u8;
                    let na = f32::from(new_a);
                    px[0] = ((sr * na + 127.0) / 255.0).round().min(na) as u8;
                    px[1] = ((sg * na + 127.0) / 255.0).round().min(na) as u8;
                    px[2] = ((sb * na + 127.0) / 255.0).round().min(na) as u8;
                    px[3] = new_a;
                }
            }
        }
        frames.push(tile.encode_png()?);
    }
    encode(frames, fps, looping)
}
