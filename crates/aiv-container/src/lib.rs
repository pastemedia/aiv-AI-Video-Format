//! Native AIV 1.0 draft. All wire arithmetic is checked before seeking.
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom, Write},
    path::Path,
};
pub const MIB: usize = 1024 * 1024;
const MAGIC: &[u8] = b"AIV\0\r\n\x1a\n";
pub fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn num(b: &[u8], i: usize) -> u64 {
    u64::from_le_bytes(b[i..i + 8].try_into().unwrap())
}
fn put(b: &mut [u8], i: usize, v: u64) {
    b[i..i + 8].copy_from_slice(&v.to_le_bytes())
}
fn end(at: u64, n: u64) -> Result<u64> {
    Ok(at
        .checked_add(71)
        .and_then(|x| x.checked_add(n))
        .context("offset overflow")?
        & !7)
}
fn limit(kind: &str) -> usize {
    match kind {
        "MANF" => 4 * MIB,
        "SRCE" => 16 * MIB,
        _ => 64 * MIB,
    }
}
#[derive(Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub offset: String,
    pub encoded_length: String,
    pub decoded_length: String,
    pub codec: u16,
    pub flags: u16,
    pub sha256: String,
}
fn entry(at: u64, b: &[u8; 64]) -> Result<Entry> {
    let kind = std::str::from_utf8(&b[..4])?;
    ensure!(
        kind.bytes().all(|x| x.is_ascii_graphic()),
        "invalid chunk type"
    );
    let flags = u16::from_le_bytes([b[4], b[5]]);
    let codec = u16::from_le_bytes([b[6], b[7]]);
    ensure!(flags <= 1 && num(b, 24) > 0, "invalid flags or id");
    ensure!(
        flags == 0 || matches!(kind, "MANF" | "SRCE" | "IRJS" | "TMAP" | "ASST" | "INDX"),
        "unsupported critical {kind}"
    );
    ensure!(
        codec <= 1 && (codec == 1 || num(b, 8) == num(b, 16)),
        "invalid codec or length"
    );
    ensure!(
        num(b, 16) <= limit(kind) as u64 && num(b, 8) <= 64 * MIB as u64,
        "chunk budget exceeded"
    );
    ensure!(
        !matches!(kind, "INDX" | "MANF") || codec == 0,
        "compressed metadata"
    );
    Ok(Entry {
        kind: kind.into(),
        id: num(b, 24).to_string(),
        offset: at.to_string(),
        encoded_length: num(b, 8).to_string(),
        decoded_length: num(b, 16).to_string(),
        flags,
        codec,
        sha256: b[32..].iter().map(|x| format!("{x:02x}")).collect(),
    })
}
fn block(f: &mut File, at: u64) -> Result<[u8; 64]> {
    let mut b = [0; 64];
    f.seek(SeekFrom::Start(at))?;
    f.read_exact(&mut b)?;
    Ok(b)
}
fn payload(f: &mut File, e: &Entry) -> Result<Vec<u8>> {
    f.seek(SeekFrom::Start(e.offset.parse::<u64>()? + 64))?;
    let mut data = vec![0; e.encoded_length.parse()?];
    f.read_exact(&mut data)?;
    let n: usize = e.decoded_length.parse()?;
    if e.codec == 1 {
        ensure!(
            data.starts_with(&[40, 181, 47, 253])
                && zstd::zstd_safe::find_frame_compressed_size(&data) == Ok(data.len()),
            "invalid zstd frame"
        );
        let mut decoder = zstd::stream::read::Decoder::new(&data[..])?;
        decoder.window_log_max(26)?;
        let mut out = Vec::new();
        decoder.take(n as u64 + 1).read_to_end(&mut out)?;
        data = out;
    }
    ensure!(
        data.len() == n && hash(&data) == e.sha256,
        "{} digest mismatch",
        e.kind
    );
    Ok(data)
}
pub struct Document {
    file: File,
    entries: Vec<Entry>,
    by_id: std::collections::HashMap<String, usize>,
}
impl Document {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let mut f = File::open(path)?;
        let len = f.metadata()?.len();
        ensure!(len >= 256, "short file");
        let h = block(&mut f, 0)?;
        let t = block(&mut f, len - 64)?;
        ensure!(
            &h[..8] == MAGIC
                && h[8..12] == [1, 0, 0, 0]
                && h[12..16] == [64, 0, 0, 0]
                && num(&h, 16) <= 1
                && num(&h, 32) == 64
                && num(&h, 56) == 0,
            "bad AIV header"
        );
        let at = num(&t, 8);
        let size = num(&t, 16);
        ensure!(
            &t[..8] == b"AIVEND10"
                && num(&t, 24) == len
                && at >= 64
                && at.is_multiple_of(8)
                && size.is_multiple_of(8)
                && at.checked_add(size) == Some(len - 64),
            "bad footer"
        );
        for (i, val) in [(24, len), (40, at), (48, size)] {
            ensure!(
                num(&h, i) == val || (h[16] == 1 && num(&h, i) == 0),
                "footer disagreement"
            )
        }
        let ib = block(&mut f, at)?;
        let idx = entry(at, &ib)?;
        ensure!(
            idx.kind == "INDX"
                && idx.flags == 1
                && ib[32..] == t[32..]
                && end(at, num(&ib, 8))? == len - 64,
            "bad index"
        );
        let bytes = payload(&mut f, &idx)?;
        // Every index entry is a flat object. Bound collection growth before deserialization.
        ensure!(
            bytes.iter().filter(|&&x| x == b'{').count() <= 100000,
            "index budget exceeded"
        );
        let entries: Vec<Entry> = serde_json::from_slice(&bytes)?;
        let mut next = 64;
        let mut by_id = std::collections::HashMap::new();
        let mut total = 0;
        for e in &entries {
            let b = block(&mut f, next)?;
            ensure!(
                &entry(next, &b)? == e
                    && e.kind != "INDX"
                    && e.id != idx.id
                    && by_id.insert(e.id.clone(), by_id.len()).is_none(),
                "index mismatch or duplicate ID"
            );
            total += num(&b, 16);
            ensure!(total <= 256 * MIB as u64, "document budget exceeded");
            next = end(next, num(&b, 8))?;
            ensure!(next <= at, "overlap");
            padding(&mut f, next, num(&b, 8))?;
        }
        padding(&mut f, len - 64, num(&ib, 8))?;
        ensure!(
            next == at && entries.first().is_some_and(|e| e.kind == "MANF"),
            "bad layout"
        );
        for k in ["MANF", "SRCE", "IRJS", "TMAP"] {
            ensure!(
                entries.iter().filter(|e| e.kind == k).count() == 1,
                "expected one {k}"
            );
        }
        Ok(Self {
            file: f,
            entries,
            by_id,
        })
    }
    pub fn entry(&self, id: &str) -> Option<&Entry> {
        self.entries.get(*self.by_id.get(id)?)
    }
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }
    pub fn read(&mut self, id: &str) -> Result<Vec<u8>> {
        payload(
            &mut self.file,
            &self.entries[*self.by_id.get(id).context("missing chunk")?],
        )
    }
    pub fn kind(&mut self, k: &str) -> Result<Vec<u8>> {
        payload(
            &mut self.file,
            self.entries
                .iter()
                .find(|e| e.kind == k)
                .context("missing type")?,
        )
    }
    pub fn verify(&mut self) -> Result<()> {
        for e in &self.entries {
            payload(&mut self.file, e)?;
        }
        Ok(())
    }
}
fn padding(f: &mut File, next: u64, len: u64) -> Result<()> {
    let n = (8 - len % 8) % 8;
    let mut b = [0; 7];
    f.seek(SeekFrom::Start(next - n))?;
    f.read_exact(&mut b[..n as usize])?;
    ensure!(b == [0; 7], "nonzero padding");
    Ok(())
}
fn chunk(
    out: &mut Vec<u8>,
    kind: &str,
    id: u64,
    flags: u16,
    level: i32,
    data: &[u8],
) -> Result<Entry> {
    ensure!(
        kind.len() == 4 && data.len() <= limit(kind),
        "bad type or size"
    );
    let mut b = [0; 64];
    b[..4].copy_from_slice(kind.as_bytes());
    b[4..6].copy_from_slice(&flags.to_le_bytes());
    let compressed;
    let bytes = if !matches!(kind, "MANF" | "INDX") && data.len() > 128 {
        compressed = zstd::bulk::compress(data, level)?;
        if compressed.len() < data.len() {
            b[6] = 1;
            &compressed[..]
        } else {
            data
        }
    } else {
        data
    };
    put(&mut b, 8, bytes.len() as u64);
    put(&mut b, 16, data.len() as u64);
    put(&mut b, 24, id);
    b[32..].copy_from_slice(&Sha256::digest(data));
    let e = entry(out.len() as u64, &b)?;
    out.extend(b);
    out.extend(bytes);
    out.resize(out.len().next_multiple_of(8), 0);
    Ok(e)
}
pub fn pack(parts: &[(&str, Vec<u8>)]) -> Result<Vec<u8>> {
    pack_with_options(parts, &[], 3)
}
pub fn pack_with_options(
    critical: &[(&str, Vec<u8>)],
    optional: &[(&str, Vec<u8>)],
    level: i32,
) -> Result<Vec<u8>> {
    ensure!((1..=22).contains(&level), "invalid compression level");
    let count = critical.len().saturating_add(optional.len());
    let decoded: usize = critical
        .iter()
        .chain(optional.iter())
        .map(|x| x.1.len())
        .sum();
    ensure!(
        count <= 100000 && decoded <= 256 * MIB,
        "document budget exceeded"
    );
    let mut out = vec![0; 64];
    out[..8].copy_from_slice(MAGIC);
    out[8] = 1;
    out[12] = 64;
    out[32] = 64;
    let mut entries = vec![];
    for (i, (k, d)) in critical.iter().enumerate() {
        entries.push(chunk(&mut out, k, 1 + i as u64, 1, level, d)?);
    }
    let mut seen_known_opt = std::collections::BTreeSet::new();
    for (i, (k, d)) in optional.iter().enumerate() {
        ensure!(
            !matches!(*k, "MANF" | "SRCE" | "IRJS" | "TMAP" | "ASST" | "INDX"),
            "reserved chunk type {k}"
        );
        if matches!(*k, "POST" | "PROV") {
            ensure!(seen_known_opt.insert(*k), "duplicate optional chunk {k}");
        }
        entries.push(chunk(
            &mut out,
            k,
            1 + (critical.len() + i) as u64,
            0,
            level,
            d,
        )?);
    }
    let at = out.len() as u64;
    let index = serde_json::to_vec(&entries)?;
    chunk(&mut out, "INDX", entries.len() as u64 + 1, 1, level, &index)?;
    let size = out.len() as u64 - at;
    let len = at + size + 64;
    let mut footer = [0; 64];
    footer[..8].copy_from_slice(b"AIVEND10");
    footer[32..].copy_from_slice(&Sha256::digest(&index));
    for (i, j, v) in [(24, 24, len), (40, 8, at), (48, 16, size)] {
        put(&mut out, i, v);
        put(&mut footer, j, v);
    }
    out.extend(footer);
    Ok(out)
}
pub fn save(path: &Path, bytes: &[u8], verify: bool) -> Result<()> {
    save_with_overwrite(path, bytes, verify, false)
}
pub fn save_with_overwrite(path: &Path, bytes: &[u8], verify: bool, overwrite: bool) -> Result<()> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    temp.write_all(bytes)?;
    temp.as_file().sync_all()?;
    if verify {
        Document::open(temp.path())?.verify()?;
    }
    if overwrite {
        temp.persist(path)?;
    } else {
        temp.persist_noclobber(path)?;
    }
    Ok(())
}
