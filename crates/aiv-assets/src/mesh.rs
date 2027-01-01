//! Inert, deterministic 3D cel/toon mesh asset format (`.aivmesh`) for Omega AIV.
//!
//! Layout (`AIVMESH1`, little-endian):
//! - Magic: `b"AIVMESH1"` (8 bytes)
//! - Header: `vert_count: u32`, `tri_count: u32`, `mat_count: u32` (12 bytes)
//! - Materials (`mat_count * 14` bytes):
//!   `base_rgb[3], shade_rgb[3], rim_rgb[3], outline_width: f32, unlit: u8`
//! - Vertices (`vert_count * 24` bytes): `pos[3]: f32, normal[3]: f32`
//! - Triangles (`tri_count * 14` bytes): `v0: u32, v1: u32, v2: u32, mat: u16`
use anyhow::{Context, Result, bail, ensure};
use std::f32::consts::{PI, TAU};

pub const MAGIC: &[u8; 8] = b"AIVMESH1";
pub const MAX_VERTICES: usize = 16_384;
pub const MAX_TRIANGLES: usize = 32_768;
pub const MAX_MATERIALS: usize = 16;
pub const MAX_MESH_BYTES: usize = 16 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeshMaterial {
    pub base_rgb: [u8; 3],
    pub shade_rgb: [u8; 3],
    pub rim_rgb: [u8; 3],
    pub outline_width: f32,
    pub unlit: bool,
}

impl Default for MeshMaterial {
    fn default() -> Self {
        Self {
            base_rgb: [220, 195, 160],
            shade_rgb: [120, 92, 74],
            rim_rgb: [255, 232, 168],
            outline_width: 2.0,
            unlit: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeshVertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MeshTriangle {
    pub indices: [u32; 3],
    pub material: u16,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MeshData {
    pub materials: Vec<MeshMaterial>,
    pub vertices: Vec<MeshVertex>,
    pub triangles: Vec<MeshTriangle>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MeshInfo {
    pub vertices: u32,
    pub triangles: u32,
    pub materials: u32,
}

pub fn is_mesh(bytes: &[u8]) -> bool {
    bytes.len() >= 20 && &bytes[..8] == MAGIC
}

pub fn validate(mesh: &MeshData) -> Result<()> {
    ensure!(
        !mesh.materials.is_empty() && mesh.materials.len() <= MAX_MATERIALS,
        "mesh material count must be 1..={MAX_MATERIALS}"
    );
    ensure!(
        !mesh.vertices.is_empty() && mesh.vertices.len() <= MAX_VERTICES,
        "mesh vertex count must be 1..={MAX_VERTICES}"
    );
    ensure!(
        !mesh.triangles.is_empty() && mesh.triangles.len() <= MAX_TRIANGLES,
        "mesh triangle count must be 1..={MAX_TRIANGLES}"
    );
    for m in &mesh.materials {
        ensure!(
            m.outline_width.is_finite() && (0.0..=16.0).contains(&m.outline_width),
            "invalid mesh material outline_width"
        );
    }
    for v in &mesh.vertices {
        ensure!(
            v.pos.iter().all(|x| x.is_finite() && x.abs() <= 1000.0)
                && v.normal.iter().all(|x| x.is_finite() && x.abs() <= 10.0),
            "mesh vertex out of bounds"
        );
    }
    let vc = mesh.vertices.len() as u32;
    let mc = mesh.materials.len() as u16;
    for t in &mesh.triangles {
        ensure!(
            t.indices.iter().all(|&i| i < vc) && t.material < mc,
            "mesh triangle index out of bounds"
        );
    }
    Ok(())
}

pub fn encode(mesh: &MeshData) -> Result<Vec<u8>> {
    validate(mesh)?;
    let total =
        20 + mesh.materials.len() * 14 + mesh.vertices.len() * 24 + mesh.triangles.len() * 14;
    ensure!(total <= MAX_MESH_BYTES, "mesh exceeds 16 MiB budget");
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&(mesh.vertices.len() as u32).to_le_bytes());
    out.extend_from_slice(&(mesh.triangles.len() as u32).to_le_bytes());
    out.extend_from_slice(&(mesh.materials.len() as u32).to_le_bytes());
    for m in &mesh.materials {
        out.extend_from_slice(&m.base_rgb);
        out.extend_from_slice(&m.shade_rgb);
        out.extend_from_slice(&m.rim_rgb);
        out.extend_from_slice(&m.outline_width.to_le_bytes());
        out.push(u8::from(m.unlit));
    }
    for v in &mesh.vertices {
        for c in v.pos {
            out.extend_from_slice(&c.to_le_bytes());
        }
        for c in v.normal {
            out.extend_from_slice(&c.to_le_bytes());
        }
    }
    for t in &mesh.triangles {
        for idx in t.indices {
            out.extend_from_slice(&idx.to_le_bytes());
        }
        out.extend_from_slice(&t.material.to_le_bytes());
    }
    Ok(out)
}

pub fn inspect(bytes: &[u8]) -> Result<MeshInfo> {
    let mesh = decode(bytes)?;
    Ok(MeshInfo {
        vertices: mesh.vertices.len() as u32,
        triangles: mesh.triangles.len() as u32,
        materials: mesh.materials.len() as u32,
    })
}

pub fn decode(bytes: &[u8]) -> Result<MeshData> {
    ensure!(
        is_mesh(bytes) && bytes.len() <= MAX_MESH_BYTES,
        "invalid AIVMESH1 header or size"
    );
    let vc = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
    let tc = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    let mc = u32::from_le_bytes(bytes[16..20].try_into().unwrap()) as usize;
    ensure!(
        (1..=MAX_VERTICES).contains(&vc)
            && (1..=MAX_TRIANGLES).contains(&tc)
            && (1..=MAX_MATERIALS).contains(&mc),
        "mesh counts out of bounds"
    );
    let expected = 20usize
        .checked_add(mc.checked_mul(14).context("overflow")?)
        .and_then(|n| n.checked_add(vc.checked_mul(24)?))
        .and_then(|n| n.checked_add(tc.checked_mul(14)?))
        .context("mesh size overflow")?;
    ensure!(bytes.len() == expected, "truncated or trailing mesh bytes");
    let mut off = 20usize;
    let mut materials = Vec::with_capacity(mc);
    for _ in 0..mc {
        let base_rgb = [bytes[off], bytes[off + 1], bytes[off + 2]];
        let shade_rgb = [bytes[off + 3], bytes[off + 4], bytes[off + 5]];
        let rim_rgb = [bytes[off + 6], bytes[off + 7], bytes[off + 8]];
        let outline_width = f32::from_le_bytes(bytes[off + 9..off + 13].try_into().unwrap());
        let unlit_b = bytes[off + 13];
        ensure!(unlit_b <= 1, "invalid material unlit flag");
        materials.push(MeshMaterial {
            base_rgb,
            shade_rgb,
            rim_rgb,
            outline_width,
            unlit: unlit_b != 0,
        });
        off += 14;
    }
    let mut vertices = Vec::with_capacity(vc);
    for _ in 0..vc {
        let mut f = [0.0f32; 6];
        for (i, slot) in f.iter_mut().enumerate() {
            *slot = f32::from_le_bytes(bytes[off + i * 4..off + i * 4 + 4].try_into().unwrap());
        }
        vertices.push(MeshVertex {
            pos: [f[0], f[1], f[2]],
            normal: [f[3], f[4], f[5]],
        });
        off += 24;
    }
    let mut triangles = Vec::with_capacity(tc);
    for _ in 0..tc {
        let v0 = u32::from_le_bytes(bytes[off..off + 4].try_into().unwrap());
        let v1 = u32::from_le_bytes(bytes[off + 4..off + 8].try_into().unwrap());
        let v2 = u32::from_le_bytes(bytes[off + 8..off + 12].try_into().unwrap());
        let material = u16::from_le_bytes(bytes[off + 12..off + 14].try_into().unwrap());
        triangles.push(MeshTriangle {
            indices: [v0, v1, v2],
            material,
        });
        off += 14;
    }
    let mesh = MeshData {
        materials,
        vertices,
        triangles,
    };
    validate(&mesh)?;
    Ok(mesh)
}

fn sub3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn norm3(v: [f32; 3]) -> [f32; 3] {
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if len > 1e-6 {
        [v[0] / len, v[1] / len, v[2] / len]
    } else {
        [0.0, 1.0, 0.0]
    }
}

pub fn shade_from_base([r, g, b]: [u8; 3]) -> [u8; 3] {
    [
        (f32::from(r) * 0.56).round() as u8,
        (f32::from(g) * 0.52).round() as u8,
        (f32::from(b) * 0.64).round() as u8,
    ]
}

pub fn rim_from_base([r, g, b]: [u8; 3]) -> [u8; 3] {
    [
        (f32::from(r) * 0.6 + 102.0).min(255.0).round() as u8,
        (f32::from(g) * 0.6 + 96.0).min(255.0).round() as u8,
        (f32::from(b) * 0.5 + 80.0).min(255.0).round() as u8,
    ]
}

pub fn material_from_rgb(base: [u8; 3], outline_width: f32, unlit: bool) -> MeshMaterial {
    MeshMaterial {
        base_rgb: base,
        shade_rgb: shade_from_base(base),
        rim_rgb: rim_from_base(base),
        outline_width,
        unlit,
    }
}

struct Builder {
    materials: Vec<MeshMaterial>,
    vertices: Vec<MeshVertex>,
    triangles: Vec<MeshTriangle>,
}

impl Builder {
    fn new() -> Self {
        Self {
            materials: Vec::new(),
            vertices: Vec::new(),
            triangles: Vec::new(),
        }
    }

    fn add_mat(&mut self, mat: MeshMaterial) -> u16 {
        let id = self.materials.len() as u16;
        self.materials.push(mat);
        id
    }

    fn push_flat_tri(&mut self, a: [f32; 3], b: [f32; 3], c: [f32; 3], mat: u16) {
        let n = norm3(cross3(sub3(b, a), sub3(c, a)));
        let base = self.vertices.len() as u32;
        self.vertices.push(MeshVertex { pos: a, normal: n });
        self.vertices.push(MeshVertex { pos: b, normal: n });
        self.vertices.push(MeshVertex { pos: c, normal: n });
        self.triangles.push(MeshTriangle {
            indices: [base, base + 1, base + 2],
            material: mat,
        });
    }

    fn push_quad(&mut self, a: [f32; 3], b: [f32; 3], c: [f32; 3], d: [f32; 3], mat: u16) {
        self.push_flat_tri(a, b, c, mat);
        self.push_flat_tri(a, c, d, mat);
    }

    fn add_box(&mut self, center: [f32; 3], half: [f32; 3], mat: u16) {
        let [cx, cy, cz] = center;
        let [hx, hy, hz] = half;
        let p = [
            [cx - hx, cy - hy, cz - hz],
            [cx + hx, cy - hy, cz - hz],
            [cx + hx, cy + hy, cz - hz],
            [cx - hx, cy + hy, cz - hz],
            [cx - hx, cy - hy, cz + hz],
            [cx + hx, cy - hy, cz + hz],
            [cx + hx, cy + hy, cz + hz],
            [cx - hx, cy + hy, cz + hz],
        ];
        // +Z front, -Z back, +X right, -X left, -Y top, +Y bottom (Y-down screen-friendly)
        self.push_quad(p[4], p[5], p[6], p[7], mat);
        self.push_quad(p[1], p[0], p[3], p[2], mat);
        self.push_quad(p[5], p[1], p[2], p[6], mat);
        self.push_quad(p[0], p[4], p[7], p[3], mat);
        self.push_quad(p[0], p[1], p[5], p[4], mat);
        self.push_quad(p[7], p[6], p[2], p[3], mat);
    }

    fn add_cylinder(
        &mut self,
        center: [f32; 3],
        r_top: f32,
        r_bot: f32,
        height: f32,
        segs: usize,
        mat: u16,
    ) {
        let y_top = center[1] - height * 0.5;
        let y_bot = center[1] + height * 0.5;
        for i in 0..segs {
            let a0 = TAU * (i as f32) / (segs as f32);
            let a1 = TAU * ((i + 1) as f32) / (segs as f32);
            let (s0, c0) = a0.sin_cos();
            let (s1, c1) = a1.sin_cos();
            let t0 = [center[0] + r_top * c0, y_top, center[2] + r_top * s0];
            let t1 = [center[0] + r_top * c1, y_top, center[2] + r_top * s1];
            let b0 = [center[0] + r_bot * c0, y_bot, center[2] + r_bot * s0];
            let b1 = [center[0] + r_bot * c1, y_bot, center[2] + r_bot * s1];
            self.push_quad(t0, t1, b1, b0, mat);
            if r_top > 1e-4 {
                self.push_flat_tri([center[0], y_top, center[2]], t1, t0, mat);
            }
            if r_bot > 1e-4 {
                self.push_flat_tri([center[0], y_bot, center[2]], b0, b1, mat);
            }
        }
    }

    fn add_sphere(&mut self, center: [f32; 3], radius: f32, rings: usize, segs: usize, mat: u16) {
        let base = self.vertices.len() as u32;
        for r in 0..=rings {
            let phi = PI * (r as f32) / (rings as f32);
            let sp = phi.sin();
            let cp = phi.cos();
            for s in 0..=segs {
                let theta = TAU * (s as f32) / (segs as f32);
                let nx = sp * theta.cos();
                let ny = -cp;
                let nz = sp * theta.sin();
                self.vertices.push(MeshVertex {
                    pos: [
                        center[0] + radius * nx,
                        center[1] + radius * ny,
                        center[2] + radius * nz,
                    ],
                    normal: [nx, ny, nz],
                });
            }
        }
        let stride = (segs + 1) as u32;
        for r in 0..rings as u32 {
            for s in 0..segs as u32 {
                let i0 = base + r * stride + s;
                let i1 = i0 + 1;
                let i2 = i0 + stride;
                let i3 = i2 + 1;
                self.triangles.push(MeshTriangle {
                    indices: [i0, i1, i3],
                    material: mat,
                });
                self.triangles.push(MeshTriangle {
                    indices: [i0, i3, i2],
                    material: mat,
                });
            }
        }
    }

    /// Loft a smooth 2D grid of 3D points `[rows][cols]` with smooth averaged vertex normals.
    fn add_smooth_grid(&mut self, grid: &[Vec<[f32; 3]>], wrap_u: bool, mat: u16) {
        let rows = grid.len();
        if rows < 2 {
            return;
        }
        let cols = grid[0].len();
        if cols < 2 {
            return;
        }
        let mut normals = vec![vec![[0.0f32; 3]; cols]; rows];
        let u_lim = if wrap_u { cols } else { cols - 1 };
        for r in 0..rows - 1 {
            for c in 0..u_lim {
                let c1 = (c + 1) % cols;
                let a = grid[r][c];
                let b = grid[r][c1];
                let d = grid[r + 1][c];
                let e = grid[r + 1][c1];
                let n1 = cross3(sub3(b, a), sub3(e, a));
                let n2 = cross3(sub3(e, a), sub3(d, a));
                for (rr, cc, n) in [
                    (r, c, n1),
                    (r, c1, n1),
                    (r + 1, c1, n1),
                    (r, c, n2),
                    (r + 1, c1, n2),
                    (r + 1, c, n2),
                ] {
                    normals[rr][cc][0] += n[0];
                    normals[rr][cc][1] += n[1];
                    normals[rr][cc][2] += n[2];
                }
            }
        }
        let base = self.vertices.len() as u32;
        for r in 0..rows {
            for c in 0..cols {
                self.vertices.push(MeshVertex {
                    pos: grid[r][c],
                    normal: norm3(normals[r][c]),
                });
            }
        }
        let stride = cols as u32;
        for r in 0..(rows - 1) as u32 {
            for c in 0..u_lim as u32 {
                let c1 = (c + 1) % stride;
                let i0 = base + r * stride + c;
                let i1 = base + r * stride + c1;
                let i2 = base + (r + 1) * stride + c;
                let i3 = base + (r + 1) * stride + c1;
                self.triangles.push(MeshTriangle {
                    indices: [i0, i1, i3],
                    material: mat,
                });
                self.triangles.push(MeshTriangle {
                    indices: [i0, i3, i2],
                    material: mat,
                });
            }
        }
    }

    /// Add a tapered smooth 3D tube between `a` and `b` (for curved bowsprits, masts, rigging, handles).
    fn add_tube(&mut self, a: [f32; 3], b: [f32; 3], r0: f32, r1: f32, segs: usize, mat: u16) {
        let axis = norm3(sub3(b, a));
        let up = if axis[1].abs() < 0.9 {
            [0.0, 1.0, 0.0]
        } else {
            [1.0, 0.0, 0.0]
        };
        let u = norm3(cross3(axis, up));
        let v = norm3(cross3(axis, u));
        let mut ring0 = Vec::with_capacity(segs);
        let mut ring1 = Vec::with_capacity(segs);
        for i in 0..segs {
            let ang = TAU * (i as f32) / (segs as f32);
            let (s, c) = ang.sin_cos();
            let dir = [
                u[0] * c + v[0] * s,
                u[1] * c + v[1] * s,
                u[2] * c + v[2] * s,
            ];
            ring0.push([a[0] + dir[0] * r0, a[1] + dir[1] * r0, a[2] + dir[2] * r0]);
            ring1.push([b[0] + dir[0] * r1, b[1] + dir[1] * r1, b[2] + dir[2] * r1]);
        }
        self.add_smooth_grid(&[ring0, ring1], true, mat);
    }

    /// Add a doubly-curved wind-billowing canvas sail with smooth vertex normals.
    #[allow(clippy::too_many_arguments)]
    fn add_curved_sail(
        &mut self,
        tl: [f32; 3],
        tr: [f32; 3],
        bl: [f32; 3],
        br: [f32; 3],
        bulge: [f32; 3],
        rows: usize,
        cols: usize,
        mat: u16,
    ) {
        let mut grid = Vec::with_capacity(rows + 1);
        for r in 0..=rows {
            let v = r as f32 / rows as f32;
            let sv = (v * PI).sin();
            let mut row = Vec::with_capacity(cols + 1);
            for c in 0..=cols {
                let u = c as f32 / cols as f32;
                let su = (u * PI).sin().max(0.0).powf(0.65);
                let b = sv * (0.38 + 0.62 * su);
                let top = [
                    tl[0] + (tr[0] - tl[0]) * u,
                    tl[1] + (tr[1] - tl[1]) * u,
                    tl[2] + (tr[2] - tl[2]) * u,
                ];
                let bot = [
                    bl[0] + (br[0] - bl[0]) * u,
                    bl[1] + (br[1] - bl[1]) * u,
                    bl[2] + (br[2] - bl[2]) * u,
                ];
                // Subtle scallop curve along bottom leech
                let arch = -0.045 * (u * PI).sin() * v;
                row.push([
                    top[0] + (bot[0] - top[0]) * v + bulge[0] * b,
                    top[1] + (bot[1] - top[1]) * v + bulge[1] * b + arch,
                    top[2] + (bot[2] - top[2]) * v + bulge[2] * b,
                ]);
            }
            grid.push(row);
        }
        self.add_smooth_grid(&grid, false, mat);
    }

    fn finish(self) -> Result<MeshData> {
        let data = MeshData {
            materials: self.materials,
            vertices: self.vertices,
            triangles: self.triangles,
        };
        validate(&data)?;
        Ok(data)
    }
}

/// Parse a Wavefront `.obj` mesh (vertices `v` and faces `f` with 3 or 4 vertices)
/// and normalize it into `[-1, 1]` local space with computed outward normals.
pub fn parse_obj(obj_text: &str, mat: MeshMaterial) -> Result<MeshData> {
    let mut positions = Vec::new();
    let mut faces: Vec<([usize; 3], u16)> = Vec::new();
    let mut materials = vec![mat];
    let mut mat_names: std::collections::BTreeMap<String, u16> = std::collections::BTreeMap::new();
    let mut current_mat = 0u16;
    const PALETTE: [[u8; 3]; 6] = [
        [218, 128, 86],
        [98, 168, 224],
        [235, 194, 92],
        [124, 196, 138],
        [192, 118, 206],
        [214, 210, 202],
    ];
    for raw_line in obj_text.lines() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let mut parts = line.split_whitespace();
        match parts.next() {
            Some("v") => {
                let x: f32 = parts.next().context("obj v x")?.parse()?;
                let y: f32 = parts.next().context("obj v y")?.parse()?;
                let z: f32 = parts.next().context("obj v z")?.parse()?;
                ensure!(
                    x.is_finite() && y.is_finite() && z.is_finite(),
                    "non-finite obj vertex"
                );
                // Flip OBJ Y-up into AIV Y-down screen-friendly convention.
                positions.push([x, -y, z]);
                ensure!(
                    positions.len() <= MAX_VERTICES,
                    "obj vertex budget exceeded"
                );
            }
            Some("usemtl") => {
                if let Some(mname) = parts.next() {
                    if mat_names.is_empty() {
                        mat_names.insert(mname.to_owned(), 0);
                        current_mat = 0;
                    } else if let Some(&id) = mat_names.get(mname) {
                        current_mat = id;
                    } else if materials.len() < MAX_MATERIALS {
                        let id = materials.len() as u16;
                        let rgb = PALETTE[(id as usize - 1) % PALETTE.len()];
                        materials.push(material_from_rgb(rgb, mat.outline_width, mat.unlit));
                        mat_names.insert(mname.to_owned(), id);
                        current_mat = id;
                    }
                }
            }
            Some("f") => {
                let mut poly = Vec::new();
                for tok in parts {
                    let idx_str = tok.split('/').next().unwrap_or(tok);
                    let raw_idx: isize = idx_str.parse().context("invalid obj face index")?;
                    let idx = if raw_idx > 0 {
                        (raw_idx - 1) as usize
                    } else {
                        positions
                            .len()
                            .checked_sub(raw_idx.unsigned_abs())
                            .context("obj negative index out of range")?
                    };
                    ensure!(idx < positions.len(), "obj face index out of range");
                    poly.push(idx);
                }
                ensure!(poly.len() >= 3, "obj face needs at least 3 vertices");
                // Negating Y flips handedness, so reverse winding to preserve outward normals.
                for k in 1..poly.len() - 1 {
                    faces.push(([poly[0], poly[k + 1], poly[k]], current_mat));
                    ensure!(faces.len() <= MAX_TRIANGLES, "obj triangle budget exceeded");
                }
            }
            _ => {}
        }
    }
    ensure!(
        !positions.is_empty() && !faces.is_empty(),
        "obj mesh must contain vertices and faces"
    );
    // Normalize into unit bounding sphere around origin.
    let mut min_p = [f32::INFINITY; 3];
    let mut max_p = [f32::NEG_INFINITY; 3];
    for p in &positions {
        for i in 0..3 {
            min_p[i] = min_p[i].min(p[i]);
            max_p[i] = max_p[i].max(p[i]);
        }
    }
    let center = [
        (min_p[0] + max_p[0]) * 0.5,
        (min_p[1] + max_p[1]) * 0.5,
        (min_p[2] + max_p[2]) * 0.5,
    ];
    let extent = (max_p[0] - min_p[0])
        .max(max_p[1] - min_p[1])
        .max(max_p[2] - min_p[2])
        .max(1e-4);
    let scale = 1.6 / extent;
    for p in &mut positions {
        for i in 0..3 {
            p[i] = (p[i] - center[i]) * scale;
        }
    }
    let mut normals = vec![[0.0f32; 3]; positions.len()];
    for &([i0, i1, i2], _) in &faces {
        let n = cross3(
            sub3(positions[i1], positions[i0]),
            sub3(positions[i2], positions[i0]),
        );
        for &idx in &[i0, i1, i2] {
            normals[idx][0] += n[0];
            normals[idx][1] += n[1];
            normals[idx][2] += n[2];
        }
    }
    let vertices = positions
        .into_iter()
        .zip(normals)
        .map(|(pos, n)| MeshVertex {
            pos,
            normal: norm3(n),
        })
        .collect();
    let triangles = faces
        .into_iter()
        .map(|([a, b, c], material)| MeshTriangle {
            indices: [a as u32, b as u32, c as u32],
            material,
        })
        .collect();
    let data = MeshData {
        materials,
        vertices,
        triangles,
    };
    validate(&data)?;
    Ok(data)
}

/// Generate a built-in anime-ready 3D cel-shaded mesh preset.
pub fn preset(
    name: &str,
    primary_rgb: Option<[u8; 3]>,
    accent_rgb: Option<[u8; 3]>,
) -> Result<MeshData> {
    let mut b = Builder::new();
    match name.trim().to_ascii_lowercase().as_str() {
        "cube" | "box" => {
            let m = b.add_mat(material_from_rgb(
                primary_rgb.unwrap_or([225, 130, 82]),
                2.2,
                false,
            ));
            b.add_box([0.0, 0.0, 0.0], [0.65, 0.65, 0.65], m);
        }
        "sphere" | "orb" => {
            let m = b.add_mat(material_from_rgb(
                primary_rgb.unwrap_or([95, 185, 245]),
                2.2,
                false,
            ));
            b.add_sphere([0.0, 0.0, 0.0], 0.78, 12, 18, m);
        }
        "cylinder" | "pillar" => {
            let m = b.add_mat(material_from_rgb(
                primary_rgb.unwrap_or([208, 198, 184]),
                2.0,
                false,
            ));
            b.add_cylinder([0.0, 0.0, 0.0], 0.45, 0.48, 1.4, 16, m);
        }
        "cone" => {
            let m = b.add_mat(material_from_rgb(
                primary_rgb.unwrap_or([238, 190, 92]),
                2.0,
                false,
            ));
            b.add_cylinder([0.0, 0.0, 0.0], 0.01, 0.68, 1.35, 16, m);
        }
        "torus" | "ring" => {
            let m = b.add_mat(material_from_rgb(
                primary_rgb.unwrap_or([250, 204, 78]),
                2.0,
                false,
            ));
            let (maj, min) = (0.62f32, 0.22f32);
            let (nu, nv) = (20usize, 12usize);
            let base = b.vertices.len() as u32;
            for iu in 0..=nu {
                let u = TAU * (iu as f32) / (nu as f32);
                let (su, cu) = u.sin_cos();
                for iv in 0..=nv {
                    let v = TAU * (iv as f32) / (nv as f32);
                    let (sv, cv) = v.sin_cos();
                    let r = maj + min * cv;
                    b.vertices.push(MeshVertex {
                        pos: [r * cu, min * sv, r * su],
                        normal: [cv * cu, sv, cv * su],
                    });
                }
            }
            let stride = (nv + 1) as u32;
            for iu in 0..nu as u32 {
                for iv in 0..nv as u32 {
                    let i0 = base + iu * stride + iv;
                    let i1 = i0 + 1;
                    let i2 = i0 + stride;
                    let i3 = i2 + 1;
                    b.triangles.push(MeshTriangle {
                        indices: [i0, i2, i3],
                        material: m,
                    });
                    b.triangles.push(MeshTriangle {
                        indices: [i0, i3, i1],
                        material: m,
                    });
                }
            }
        }
        "pirate-ship" | "ship" => {
            let hull_wood = b.add_mat(material_from_rgb(
                primary_rgb.unwrap_or([152, 82, 46]),
                2.0,
                false,
            ));
            let dark_wood = b.add_mat(material_from_rgb([92, 48, 30], 1.8, false));
            let gold = b.add_mat(material_from_rgb(
                accent_rgb.unwrap_or([246, 198, 76]),
                1.6,
                false,
            ));
            let sail_cream = b.add_mat(material_from_rgb([250, 244, 228], 1.8, false));
            let sail_red = b.add_mat(material_from_rgb([204, 46, 56], 1.6, false));
            let flag_blk = b.add_mat(material_from_rgb([26, 24, 34], 1.6, false));
            let window_glow = b.add_mat(material_from_rgb([255, 228, 132], 0.8, true));

            // 1. Sculpted sweeping galleon hull lofted along X (stern -0.78 -> prow +0.86)
            let stations = 13usize;
            let ring_pts = 11usize;
            let mut hull_grid: Vec<Vec<[f32; 3]>> = Vec::with_capacity(stations);
            for si in 0..stations {
                let s = si as f32 / (stations - 1) as f32; // 0 = stern, 1 = bow
                let x = -0.78 + s * 1.64;
                // Dramatic anime ship sheer curve: high ornate stern, graceful dip midship, sweeping upturned bow!
                let sheer_y = 0.24 - 0.22 * (1.0 - s).powf(2.4) - 0.16 * s.powf(2.6);
                let keel_y = 0.62 - 0.14 * (1.0 - s).powf(3.0) - 0.28 * s.powf(2.4);
                let beam = if s < 0.12 {
                    0.24 * (0.45 + 0.55 * (s / 0.12))
                } else if s > 0.72 {
                    0.34 * ((1.0 - s) / 0.28).max(0.0).powf(0.75)
                } else {
                    0.34 * (0.85 + 0.15 * ((s - 0.12) / 0.60 * PI).sin())
                };
                let mut ring = Vec::with_capacity(ring_pts);
                for pi in 0..ring_pts {
                    let u = pi as f32 / (ring_pts - 1) as f32; // 0 = port gunwale -> 0.5 = keel -> 1 = stbd gunwale
                    let theta = (u - 0.5) * PI; // -pi/2 .. +pi/2
                    let ct = theta.cos().max(0.0);
                    let z = theta.sin() * beam * (0.72 + 0.28 * ct.powf(0.4));
                    let y = sheer_y + (keel_y - sheer_y) * ct.powf(0.75);
                    ring.push([x, y, z]);
                }
                hull_grid.push(ring);
            }
            b.add_smooth_grid(&hull_grid, false, hull_wood);

            // Deck cap & curved golden gunwale sheer rails along port/starboard
            let mut port_rail = Vec::with_capacity(stations);
            let mut stbd_rail = Vec::with_capacity(stations);
            for ring in &hull_grid {
                port_rail.push(ring[0]);
                stbd_rail.push(*ring.last().unwrap());
            }
            b.add_smooth_grid(&[port_rail.clone(), stbd_rail.clone()], false, dark_wood);
            for i in 0..stations - 1 {
                b.add_tube(port_rail[i], port_rail[i + 1], 0.028, 0.028, 6, gold);
                b.add_tube(stbd_rail[i], stbd_rail[i + 1], 0.028, 0.028, 6, gold);
            }

            // Stern captain's cabin & glowing arched stern windows
            let mut cabin_rings: Vec<Vec<[f32; 3]>> = Vec::new();
            for &(cx, rx, ry, rz) in &[
                (-0.76f32, 0.0f32, 0.08f32, 0.22f32),
                (-0.58, 0.0, 0.06, 0.28),
                (-0.40, 0.0, 0.14, 0.26),
            ] {
                let _ = rx;
                let mut r = Vec::new();
                for k in 0..7 {
                    let a = (k as f32 / 6.0 - 0.5) * PI;
                    r.push([cx, ry + 0.14 * (1.0 - a.cos()), a.sin() * rz]);
                }
                cabin_rings.push(r);
            }
            b.add_smooth_grid(&cabin_rings, false, dark_wood);
            // Glowing stern lantern windows
            for wz in [-0.11f32, 0.0, 0.11] {
                b.add_sphere([-0.75, 0.16, wz], 0.042, 6, 8, window_glow);
            }
            // Golden figurehead orb & upturned curved bowsprit spar
            b.add_sphere([0.85, 0.14, 0.0], 0.075, 8, 10, gold);
            b.add_tube(
                [0.62, 0.18, 0.0],
                [1.14, -0.08, 0.0],
                0.036,
                0.016,
                8,
                dark_wood,
            );

            // 2. Twin tapering masts (Mainmast + Mizzenmast) & crow's nest + yardarms
            b.add_tube(
                [0.08, 0.24, 0.0],
                [0.06, -0.84, 0.0],
                0.046,
                0.020,
                10,
                dark_wood,
            );
            b.add_cylinder([0.06, -0.66, 0.0], 0.10, 0.07, 0.09, 10, gold);
            // Main lower & upper curved yardarms
            b.add_tube(
                [0.08, -0.36, -0.52],
                [0.08, -0.36, 0.52],
                0.018,
                0.018,
                6,
                dark_wood,
            );
            b.add_tube(
                [0.07, -0.62, -0.34],
                [0.07, -0.62, 0.34],
                0.015,
                0.015,
                6,
                dark_wood,
            );
            // Mizzen mast & yardarm
            b.add_tube(
                [-0.42, 0.10, 0.0],
                [-0.45, -0.56, 0.0],
                0.032,
                0.015,
                8,
                dark_wood,
            );
            b.add_tube(
                [-0.44, -0.38, -0.30],
                [-0.44, -0.38, 0.30],
                0.014,
                0.014,
                6,
                dark_wood,
            );

            // 3. Lush doubly-curved wind-billowing sails (Main + Topsail + Mizzen + Jib)
            b.add_curved_sail(
                [0.10, -0.35, -0.50],
                [0.10, -0.35, 0.50],
                [0.14, 0.14, -0.44],
                [0.14, 0.14, 0.44],
                [0.24, -0.02, 0.0],
                7,
                8,
                sail_cream,
            );
            b.add_curved_sail(
                [0.09, -0.61, -0.32],
                [0.09, -0.61, 0.32],
                [0.10, -0.38, -0.42],
                [0.10, -0.38, 0.42],
                [0.16, -0.01, 0.0],
                5,
                6,
                sail_cream,
            );
            b.add_curved_sail(
                [-0.42, -0.37, -0.29],
                [-0.42, -0.37, 0.29],
                [-0.38, -0.02, -0.25],
                [-0.38, -0.02, 0.25],
                [0.15, -0.01, 0.0],
                5,
                6,
                sail_red,
            );
            // Triangular billowing jib sail from bowsprit to mainmast
            b.add_curved_sail(
                [0.10, -0.58, 0.0],
                [0.12, -0.55, 0.02],
                [0.54, 0.08, -0.04],
                [1.08, -0.06, 0.02],
                [0.06, -0.03, 0.14],
                5,
                5,
                sail_cream,
            );

            // Rigging stay ropes & wavy dark pirate flag at mainmast peak
            b.add_tube(
                [0.06, -0.78, 0.0],
                [1.10, -0.06, 0.0],
                0.008,
                0.008,
                5,
                flag_blk,
            );
            b.add_tube(
                [0.06, -0.76, 0.0],
                [-0.45, -0.52, 0.0],
                0.008,
                0.008,
                5,
                flag_blk,
            );
            b.add_curved_sail(
                [0.06, -0.86, 0.0],
                [-0.24, -0.82, 0.04],
                [0.06, -0.73, 0.0],
                [-0.22, -0.70, 0.04],
                [0.0, 0.01, 0.07],
                3,
                5,
                flag_blk,
            );
        }
        "sword" | "katana" => {
            let steel = b.add_mat(material_from_rgb(
                primary_rgb.unwrap_or([228, 238, 250]),
                1.8,
                false,
            ));
            let steel_spine = b.add_mat(material_from_rgb([156, 174, 198], 1.6, false));
            let gold = b.add_mat(material_from_rgb(
                accent_rgb.unwrap_or([246, 196, 68]),
                1.6,
                false,
            ));
            let wrap = b.add_mat(material_from_rgb([44, 24, 54], 1.6, false));
            let crimson = b.add_mat(material_from_rgb([196, 36, 52], 1.4, false));

            // 1. Sleek curved `sori` anime katana blade with sharp diamond cross-section & kissaki tip
            let segs = 14usize;
            let mut blade_grid: Vec<Vec<[f32; 3]>> = Vec::with_capacity(segs + 1);
            for i in 0..=segs {
                let t = i as f32 / segs as f32; // 0 = habaki collar, 1 = razor tip
                let y = 0.36 - t * 1.24;
                // Graceful katana sori curvature toward +X
                let curve_x = 0.14 * t * t;
                let width = if t > 0.86 {
                    0.068 * ((1.0 - t) / 0.14).max(0.0).powf(0.65)
                } else {
                    0.068 * (1.0 - 0.18 * t)
                };
                let thick = if t > 0.86 {
                    0.022 * ((1.0 - t) / 0.14)
                } else {
                    0.022 * (1.0 - 0.25 * t)
                };
                // 4-point beveled diamond cross section (sharp front edge, shinogi ridge left/right, spine)
                blade_grid.push(vec![
                    [curve_x + width, y, 0.0],
                    [curve_x - width * 0.15, y, thick],
                    [curve_x - width * 0.72, y, 0.0],
                    [curve_x - width * 0.15, y, -thick],
                ]);
            }
            b.add_smooth_grid(&blade_grid, true, steel);
            // Golden habaki blade collar & ornate sculpted circular tsuba guard
            b.add_cylinder([0.0, 0.36, 0.0], 0.052, 0.058, 0.08, 10, gold);
            b.add_cylinder([0.0, 0.42, 0.0], 0.165, 0.165, 0.032, 18, gold);
            b.add_cylinder([0.0, 0.42, 0.0], 0.132, 0.132, 0.040, 14, steel_spine);
            // Curved wrapped tsuka hilt with crimson diamond accents & golden pommel
            b.add_tube([0.0, 0.44, 0.0], [-0.03, 0.84, 0.0], 0.042, 0.038, 10, wrap);
            for k in 0..4 {
                let y = 0.50 + k as f32 * 0.085;
                b.add_cylinder([-0.008 * k as f32, y, 0.0], 0.046, 0.046, 0.024, 8, crimson);
            }
            b.add_sphere([-0.035, 0.86, 0.0], 0.052, 8, 10, gold);
        }
        "island" => {
            let rock = b.add_mat(material_from_rgb(
                primary_rgb.unwrap_or([124, 112, 104]),
                1.8,
                false,
            ));
            let cliff_dark = b.add_mat(material_from_rgb([86, 78, 76], 1.8, false));
            let grass = b.add_mat(material_from_rgb(
                accent_rgb.unwrap_or([76, 178, 92]),
                1.6,
                false,
            ));
            let sand = b.add_mat(material_from_rgb([238, 212, 152], 1.4, false));
            let water = b.add_mat(material_from_rgb([126, 224, 255], 0.8, true));

            // 1. Organic fluted rocky archipelago base lofted with sinusoidal crags
            let segs = 18usize;
            let mut base_grid: Vec<Vec<[f32; 3]>> = Vec::new();
            for &(y, rx, rz, crag) in &[
                (0.50f32, 0.96f32, 0.78f32, 0.14f32),
                (0.32, 0.84, 0.68, 0.16),
                (0.10, 0.68, 0.54, 0.14),
                (-0.04, 0.52, 0.42, 0.10),
            ] {
                let mut ring = Vec::with_capacity(segs);
                for s in 0..segs {
                    let a = TAU * s as f32 / segs as f32;
                    let wobble = 1.0 + crag * (a * 3.0).sin() + crag * 0.5 * (a * 5.0 + 1.1).cos();
                    ring.push([a.cos() * rx * wobble, y, a.sin() * rz * wobble]);
                }
                base_grid.push(ring);
            }
            b.add_smooth_grid(&base_grid, true, rock);

            // Golden beach cove rim & sculpted twin dramatic anime cliff peaks
            b.add_sphere([0.28, 0.42, 0.34], 0.28, 8, 12, sand);
            let mut peak_grid: Vec<Vec<[f32; 3]>> = Vec::new();
            for &(y, r, ox, oz) in &[
                (0.12f32, 0.46f32, -0.22f32, -0.06f32),
                (-0.14, 0.34, -0.24, -0.08),
                (-0.42, 0.18, -0.20, -0.06),
                (-0.66, 0.04, -0.16, -0.04),
            ] {
                let mut ring = Vec::with_capacity(14);
                for s in 0..14 {
                    let a = TAU * s as f32 / 14.0;
                    let w = 1.0 + 0.18 * (a * 3.0 + 0.7).cos();
                    ring.push([ox + a.cos() * r * w, y, oz + a.sin() * r * 0.85 * w]);
                }
                peak_grid.push(ring);
            }
            b.add_smooth_grid(&peak_grid, true, cliff_dark);

            // Lush layered emerald foliage canopy domes & bright waterfall ribbon
            for &(cx, cy, cz, rad) in &[
                (-0.20f32, -0.12f32, 0.12f32, 0.26f32),
                (0.16, 0.02, -0.04, 0.28),
                (0.36, 0.12, 0.12, 0.22),
                (-0.42, 0.06, -0.10, 0.24),
                (-0.14, -0.34, 0.02, 0.18),
            ] {
                b.add_sphere([cx, cy, cz], rad, 8, 12, grass);
            }
            b.add_curved_sail(
                [-0.08, -0.04, 0.36],
                [0.04, -0.04, 0.38],
                [-0.10, 0.48, 0.56],
                [0.06, 0.48, 0.58],
                [0.0, 0.0, 0.08],
                5,
                3,
                water,
            );
        }
        "treasure-chest" | "chest" => {
            let wood = b.add_mat(material_from_rgb(
                primary_rgb.unwrap_or([146, 78, 40]),
                2.0,
                false,
            ));
            let wood_dark = b.add_mat(material_from_rgb([96, 48, 24], 1.8, false));
            let gold = b.add_mat(material_from_rgb(
                accent_rgb.unwrap_or([248, 202, 72]),
                1.6,
                false,
            ));
            let treasure_glow = b.add_mat(material_from_rgb([255, 232, 118], 1.0, true));
            let ruby = b.add_mat(material_from_rgb([236, 46, 78], 1.2, false));

            // 1. Flared carved wooden chest lower body (wider at top than base)
            let mut body_grid: Vec<Vec<[f32; 3]>> = Vec::new();
            for &(y, hw, hd) in &[(0.46f32, 0.58f32, 0.34f32), (0.04, 0.66, 0.40)] {
                body_grid.push(vec![[-hw, y, hd], [hw, y, hd], [hw, y, -hd], [-hw, y, -hd]]);
            }
            b.add_smooth_grid(&body_grid, true, wood);
            b.add_box([0.0, 0.46, 0.0], [0.58, 0.03, 0.34], wood_dark);

            // 2. Overflowing mound of glowing golden coins & faceted rubies inside!
            b.add_sphere([0.0, 0.04, 0.0], 0.36, 8, 12, treasure_glow);
            b.add_sphere([-0.26, 0.08, 0.04], 0.24, 6, 10, treasure_glow);
            b.add_sphere([0.26, 0.08, 0.04], 0.24, 6, 10, treasure_glow);
            b.add_sphere([0.10, -0.08, 0.16], 0.09, 6, 8, ruby);
            b.add_sphere([-0.18, -0.04, 0.18], 0.075, 6, 8, ruby);

            // 3. Arched barrel-vaulted lid tilted slightly open (hinged at back z = -0.38)
            let lid_segs = 10usize;
            let mut lid_grid: Vec<Vec<[f32; 3]>> = Vec::with_capacity(lid_segs + 1);
            let open_rad = -0.32f32; // Tilted slightly back to show golden glow!
            let (so, co) = open_rad.sin_cos();
            let rot_lid = |p: [f32; 3]| -> [f32; 3] {
                let ry = p[1] - 0.02;
                let rz = p[2] + 0.38;
                [p[0], 0.02 + ry * co - rz * so, -0.38 + ry * so + rz * co]
            };
            for i in 0..=lid_segs {
                let u = i as f32 / lid_segs as f32;
                let ang = u * PI; // 0 = front (+Z) -> PI = back (-Z)
                let z = ang.cos() * 0.40;
                let y = 0.02 - ang.sin() * 0.32;
                lid_grid.push(vec![
                    rot_lid([-0.66, y, z]),
                    rot_lid([-0.42, y, z]),
                    rot_lid([0.42, y, z]),
                    rot_lid([0.66, y, z]),
                ]);
            }
            b.add_smooth_grid(&lid_grid, false, wood);
            // Curved golden iron straps arching over both body and vaulted lid
            for &sx in &[-0.46f32, 0.46] {
                b.add_box([sx, 0.25, 0.0], [0.065, 0.23, 0.42], gold);
                for i in 0..lid_segs {
                    let a0 = i as f32 / lid_segs as f32 * PI;
                    let a1 = (i + 1) as f32 / lid_segs as f32 * PI;
                    let p0 = rot_lid([sx, 0.01 - a0.sin() * 0.34, a0.cos() * 0.42]);
                    let p1 = rot_lid([sx, 0.01 - a1.sin() * 0.34, a1.cos() * 0.42]);
                    b.add_tube(p0, p1, 0.036, 0.036, 6, gold);
                }
            }
            // Ornate brass front lockplate & corner trim
            b.add_box([0.0, 0.09, 0.41], [0.13, 0.14, 0.04], gold);
            b.add_sphere([0.0, 0.11, 0.44], 0.035, 6, 8, wood_dark);
        }
        "lantern" => {
            let bronze = b.add_mat(material_from_rgb(
                primary_rgb.unwrap_or([52, 46, 64]),
                1.8,
                false,
            ));
            let brass = b.add_mat(material_from_rgb([216, 174, 84], 1.6, false));
            let glow = b.add_mat(material_from_rgb(
                accent_rgb.unwrap_or([255, 224, 118]),
                1.0,
                true,
            ));
            let core = b.add_mat(material_from_rgb([255, 250, 220], 0.0, true));

            // Sculpted curved storm-lantern dome cap + brass finial + hanging ring
            b.add_cylinder([0.0, -0.44, 0.0], 0.22, 0.44, 0.16, 14, bronze);
            b.add_cylinder([0.0, -0.58, 0.0], 0.09, 0.22, 0.14, 12, brass);
            b.add_sphere([0.0, -0.70, 0.0], 0.075, 6, 10, brass);
            // Stepped pedestal base
            b.add_cylinder([0.0, 0.46, 0.0], 0.36, 0.42, 0.12, 14, bronze);
            b.add_cylinder([0.0, 0.56, 0.0], 0.42, 0.46, 0.08, 14, brass);
            // Glowing tapered amber glass lantern chamber + hot inner flame
            b.add_cylinder([0.0, 0.02, 0.0], 0.27, 0.23, 0.78, 14, glow);
            b.add_sphere([0.0, 0.06, 0.0], 0.13, 8, 10, core);
            // 4 sleek bronze vertical cage bars framing the glowing glass
            for i in 0..4 {
                let a = (i as f32 + 0.5) * TAU * 0.25;
                let (s, c) = a.sin_cos();
                b.add_tube(
                    [c * 0.31, -0.38, s * 0.31],
                    [c * 0.28, 0.42, s * 0.28],
                    0.024,
                    0.024,
                    6,
                    bronze,
                );
            }
        }
        other => bail!(
            "unknown 3D mesh preset '{other}'. Use pirate-ship, island, sword, treasure-chest, lantern, cube, sphere, cylinder, cone, or torus"
        ),
    }
    b.finish()
}
