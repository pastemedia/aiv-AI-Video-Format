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
    let mut faces: Vec<[usize; 3]> = Vec::new();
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
                for k in 1..poly.len() - 1 {
                    faces.push([poly[0], poly[k], poly[k + 1]]);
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
    for &[i0, i1, i2] in &faces {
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
        .map(|[a, b, c]| MeshTriangle {
            indices: [a as u32, b as u32, c as u32],
            material: 0,
        })
        .collect();
    let data = MeshData {
        materials: vec![mat],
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
            let wood = b.add_mat(material_from_rgb(
                primary_rgb.unwrap_or([158, 92, 48]),
                2.2,
                false,
            ));
            let trim = b.add_mat(material_from_rgb(
                accent_rgb.unwrap_or([238, 188, 72]),
                1.8,
                false,
            ));
            let sail = b.add_mat(material_from_rgb([248, 242, 226], 2.0, false));
            let flag = b.add_mat(material_from_rgb([30, 32, 42], 1.8, false));

            // Tapered hull (layered boat profile along X, bow at +X, stern at -X)
            b.add_box([0.0, 0.38, 0.0], [0.72, 0.22, 0.34], wood);
            b.add_box([0.0, 0.56, 0.0], [0.58, 0.12, 0.24], wood);
            // Raised stern cabin + golden rail trim
            b.add_box([-0.46, 0.14, 0.0], [0.28, 0.16, 0.32], wood);
            b.add_box([0.0, 0.16, 0.35], [0.72, 0.04, 0.03], trim);
            b.add_box([0.0, 0.16, -0.35], [0.72, 0.04, 0.03], trim);
            // Bow prow & bowsprit
            b.add_box([0.78, 0.24, 0.0], [0.16, 0.14, 0.22], wood);
            b.add_box([1.02, 0.12, 0.0], [0.22, 0.04, 0.04], trim);
            // Main mast + crow's nest + yardarm
            b.add_cylinder([0.06, -0.22, 0.0], 0.04, 0.055, 1.12, 10, wood);
            b.add_cylinder([0.06, -0.66, 0.0], 0.12, 0.09, 0.10, 10, trim);
            b.add_box([0.06, -0.48, 0.0], [0.04, 0.04, 0.58], wood);
            // Billowing curved mainsail (5 vertical strips curving forward toward +X)
            let strips = 5usize;
            for i in 0..strips {
                let t0 = i as f32 / strips as f32;
                let t1 = (i + 1) as f32 / strips as f32;
                let y0 = -0.46 + t0 * 0.54;
                let y1 = -0.46 + t1 * 0.54;
                let b0 = (t0 * PI).sin() * 0.22;
                let b1 = (t1 * PI).sin() * 0.22;
                let x0 = 0.10 + b0;
                let x1 = 0.10 + b1;
                b.push_quad(
                    [x0, y0, -0.48],
                    [x0, y0, 0.48],
                    [x1, y1, 0.48],
                    [x1, y1, -0.48],
                    sail,
                );
                b.push_quad(
                    [x0 - 0.01, y0, 0.48],
                    [x0 - 0.01, y0, -0.48],
                    [x1 - 0.01, y1, -0.48],
                    [x1 - 0.01, y1, 0.48],
                    sail,
                );
            }
            // Top pirate flag
            b.add_box([-0.10, -0.82, 0.0], [0.16, 0.09, 0.02], flag);
        }
        "sword" | "katana" => {
            let steel = b.add_mat(material_from_rgb(
                primary_rgb.unwrap_or([226, 236, 248]),
                2.0,
                false,
            ));
            let gold = b.add_mat(material_from_rgb(
                accent_rgb.unwrap_or([238, 192, 72]),
                1.8,
                false,
            ));
            let wrap = b.add_mat(material_from_rgb([54, 34, 62], 1.8, false));
            b.add_box([0.0, -0.26, 0.0], [0.055, 0.66, 0.022], steel);
            b.add_cylinder([0.0, 0.42, 0.0], 0.16, 0.16, 0.04, 12, gold);
            b.add_cylinder([0.0, 0.64, 0.0], 0.042, 0.042, 0.40, 10, wrap);
            b.add_sphere([0.0, 0.85, 0.0], 0.055, 6, 10, gold);
        }
        "island" => {
            let rock = b.add_mat(material_from_rgb(
                primary_rgb.unwrap_or([122, 114, 108]),
                2.2,
                false,
            ));
            let grass = b.add_mat(material_from_rgb(
                accent_rgb.unwrap_or([88, 182, 92]),
                2.0,
                false,
            ));
            b.add_cylinder([0.0, 0.25, 0.0], 0.72, 0.92, 0.50, 12, rock);
            b.add_cylinder([-0.15, -0.10, -0.05], 0.44, 0.60, 0.34, 10, rock);
            b.add_cylinder([0.0, -0.02, 0.0], 0.74, 0.76, 0.08, 12, grass);
            b.add_cylinder([-0.15, -0.28, -0.05], 0.46, 0.48, 0.08, 10, grass);
        }
        "treasure-chest" | "chest" => {
            let wood = b.add_mat(material_from_rgb(
                primary_rgb.unwrap_or([146, 86, 44]),
                2.2,
                false,
            ));
            let gold = b.add_mat(material_from_rgb(
                accent_rgb.unwrap_or([244, 198, 72]),
                1.8,
                false,
            ));
            b.add_box([0.0, 0.16, 0.0], [0.64, 0.34, 0.40], wood);
            b.add_box([0.0, -0.22, 0.0], [0.64, 0.18, 0.38], wood);
            b.add_box([0.0, -0.02, 0.41], [0.12, 0.14, 0.04], gold);
            b.add_box([-0.46, 0.0, 0.0], [0.06, 0.54, 0.42], gold);
            b.add_box([0.46, 0.0, 0.0], [0.06, 0.54, 0.42], gold);
        }
        "lantern" => {
            let iron = b.add_mat(material_from_rgb(
                primary_rgb.unwrap_or([48, 52, 66]),
                2.0,
                false,
            ));
            let flame = b.add_mat(material_from_rgb(
                accent_rgb.unwrap_or([255, 224, 118]),
                1.2,
                true,
            ));
            b.add_cylinder([0.0, -0.52, 0.0], 0.10, 0.38, 0.22, 10, iron);
            b.add_cylinder([0.0, 0.52, 0.0], 0.34, 0.28, 0.14, 10, iron);
            b.add_cylinder([0.0, 0.0, 0.0], 0.24, 0.22, 0.80, 10, flame);
        }
        other => bail!(
            "unknown 3D mesh preset '{other}'. Use pirate-ship, island, sword, treasure-chest, lantern, cube, sphere, cylinder, cone, or torus"
        ),
    }
    b.finish()
}
