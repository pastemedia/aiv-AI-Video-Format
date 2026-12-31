//! Native 3D perspective camera and 2.5D projective plane warping for Omega AIV.
//!
//! Coordinate convention (100% compatible with 2D canvas):
//! - World origin `(0, 0, 0)` sits at the center of the movie canvas `(W/2, H/2)`.
//! - `+X` points right, `+Y` points down, `+Z` points toward the viewer.
//! - A default camera (`fov=50`, `x=0, y=0, z=0, pitch=0, yaw=0, roll=0`) sits at
//!   `(0, 0, +f)` where `f = (H/2) / tan(fov/2)`, looking along `-Z`, so any
//!   layer at `Z=0, RotX=0, RotY=0` projects 1:1 identically to 2D.
use aiv_ir::{Camera3DState, Pose};
use tiny_skia::Pixmap;

#[derive(Clone, Copy, Debug)]
pub struct Camera3DView {
    pub focal: f64,
    pub cam_pos: [f64; 3],
    /// Orthonormal camera basis rows (world-to-camera rotation):
    /// `right` (+X), `down` (+Y), `back` (+Z toward viewer, so forward = -back).
    pub rot: [[f64; 3]; 3],
    pub movie_size: [f64; 2],
    pub scale: f64,
    pub offset: [f64; 2],
    pub dof_focus: Option<f64>,
    pub dof_strength: f64,
}

fn mat3_mul(a: [[f64; 3]; 3], b: [[f64; 3]; 3]) -> [[f64; 3]; 3] {
    let mut out = [[0.0; 3]; 3];
    for r in 0..3 {
        for c in 0..3 {
            out[r][c] = a[r][0] * b[0][c] + a[r][1] * b[1][c] + a[r][2] * b[2][c];
        }
    }
    out
}

fn mat3_transpose(m: [[f64; 3]; 3]) -> [[f64; 3]; 3] {
    [
        [m[0][0], m[1][0], m[2][0]],
        [m[0][1], m[1][1], m[2][1]],
        [m[0][2], m[1][2], m[2][2]],
    ]
}

fn mat3_vec(m: [[f64; 3]; 3], v: [f64; 3]) -> [f64; 3] {
    [
        m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
        m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
        m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
    ]
}

pub fn rot_x_mat(deg: f64) -> [[f64; 3]; 3] {
    let (s, c) = deg.to_radians().sin_cos();
    [[1.0, 0.0, 0.0], [0.0, c, -s], [0.0, s, c]]
}

pub fn rot_y_mat(deg: f64) -> [[f64; 3]; 3] {
    let (s, c) = deg.to_radians().sin_cos();
    [[c, 0.0, s], [0.0, 1.0, 0.0], [-s, 0.0, c]]
}

pub fn rot_z_mat(deg: f64) -> [[f64; 3]; 3] {
    let (s, c) = deg.to_radians().sin_cos();
    [[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]]
}

impl Camera3DView {
    pub fn new(state: Camera3DState, movie_size: [u32; 2], scale: f32, offset: [f32; 2]) -> Self {
        let mw = f64::from(movie_size[0]);
        let mh = f64::from(movie_size[1]);
        let half_fov = (state.fov.clamp(10.0, 150.0) * 0.5).to_radians();
        let focal = (mh * 0.5) / half_fov.tan();
        let cam_rot_world = mat3_mul(
            mat3_mul(rot_y_mat(state.yaw), rot_x_mat(state.pitch)),
            rot_z_mat(state.roll),
        );
        Self {
            focal,
            cam_pos: [state.x, state.y, focal + state.z],
            rot: mat3_transpose(cam_rot_world),
            movie_size: [mw, mh],
            scale: f64::from(scale),
            offset: [f64::from(offset[0]), f64::from(offset[1])],
            dof_focus: state.dof_focus,
            dof_strength: state.dof_strength,
        }
    }

    /// True when the camera has no pitch, yaw, or roll rotation.
    pub fn is_flat_orientation(&self) -> bool {
        (self.rot[0][0] - 1.0).abs() < 1e-6
            && (self.rot[1][1] - 1.0).abs() < 1e-6
            && (self.rot[2][2] - 1.0).abs() < 1e-6
    }

    /// Transform a world point `(wx, wy, wz)` (origin at movie center) into camera space.
    /// Returns `[cx, cy, depth]` where `depth > 0` is in front of the camera.
    pub fn world_to_camera(&self, world: [f64; 3]) -> [f64; 3] {
        let rel = [
            world[0] - self.cam_pos[0],
            world[1] - self.cam_pos[1],
            world[2] - self.cam_pos[2],
        ];
        let c = mat3_vec(self.rot, rel);
        // Camera looks along -Z in camera coordinates, so depth = -c[2].
        [c[0], c[1], -c[2]]
    }

    /// Project a camera-space point `[cx, cy, depth]` (with `depth > 0`) to output canvas pixels.
    #[inline]
    pub fn project_camera(&self, cam_pt: [f64; 3]) -> Option<([f64; 2], f64)> {
        let [cx, cy, depth] = cam_pt;
        if depth <= 1.0 {
            return None;
        }
        let inv = self.focal / depth;
        let mx = cx * inv + self.movie_size[0] * 0.5;
        let my = cy * inv + self.movie_size[1] * 0.5;
        Some((
            [
                mx * self.scale + self.offset[0],
                my * self.scale + self.offset[1],
            ],
            depth,
        ))
    }

    /// Project a world point to output canvas pixels `(sx, sy)` and positive camera depth.
    pub fn project_world(&self, world: [f64; 3]) -> Option<([f64; 2], f64)> {
        self.project_camera(self.world_to_camera(world))
    }

    /// Compute depth-of-field blur radius (in movie pixels) for a given camera depth.
    pub fn dof_blur(&self, depth: f64) -> f64 {
        if self.dof_strength <= 0.0 {
            return 0.0;
        }
        let focus = self.dof_focus.unwrap_or(self.focal);
        let coc = ((depth - focus).abs() / self.focal.max(1.0)) * 22.0 * self.dof_strength;
        coc.clamp(0.0, 32.0)
    }

    /// Map a 2D node's local point `(lx, ly)` (already offset by `-pivot`) to 3D world space.
    pub fn node_local_to_world(&self, pose: &Pose, [lx, ly]: [f64; 2]) -> [f64; 3] {
        // Apply 2D affine matrix (scale/shear/rotZ), then 3D RotX & RotY around the joint.
        let ax = pose.matrix[0] * lx + pose.matrix[1] * ly;
        let ay = pose.matrix[2] * lx + pose.matrix[3] * ly;
        let r3 = mat3_mul(rot_y_mat(pose.rot_y), rot_x_mat(pose.rot_x));
        let rotated = mat3_vec(r3, [ax, ay, 0.0]);
        [
            pose.joint[0] - self.movie_size[0] * 0.5 + rotated[0],
            pose.joint[1] - self.movie_size[1] * 0.5 + rotated[1],
            pose.z + rotated[2],
        ]
    }

    /// Camera depth of a node's joint center (for far-to-near depth sorting & DoF).
    pub fn node_depth(&self, pose: &Pose) -> f64 {
        let world = [
            pose.joint[0] - self.movie_size[0] * 0.5,
            pose.joint[1] - self.movie_size[1] * 0.5,
            pose.z,
        ];
        self.world_to_camera(world)[2]
    }
}

/// Solve an 8x8 linear system `A * x = b` via Gaussian elimination with partial pivoting.
fn solve_8x8(mut a: [[f64; 9]; 8]) -> Option<[f64; 8]> {
    for col in 0..8 {
        let mut pivot = col;
        let mut max_v = a[col][col].abs();
        for (r, row) in a.iter().enumerate().skip(col + 1) {
            let v = row[col].abs();
            if v > max_v {
                max_v = v;
                pivot = r;
            }
        }
        if max_v < 1e-12 {
            return None;
        }
        a.swap(col, pivot);
        let div = a[col][col];
        for v in &mut a[col][col..9] {
            *v /= div;
        }
        for r in 0..8 {
            if r == col {
                continue;
            }
            let factor = a[r][col];
            if factor == 0.0 {
                continue;
            }
            for c in col..9 {
                a[r][c] -= factor * a[col][c];
            }
        }
    }
    let mut x = [0.0; 8];
    for r in 0..8 {
        x[r] = a[r][8];
    }
    Some(x)
}

/// Compute 3x3 homography mapping destination quad `dst[0..4]` -> source rectangle `[0,0]..[sw,sh]`.
fn quad_to_rect_homography(dst: [[f64; 2]; 4], sw: f64, sh: f64) -> Option<[f64; 9]> {
    let src = [[0.0, 0.0], [sw, 0.0], [sw, sh], [0.0, sh]];
    let mut m = [[0.0; 9]; 8];
    for i in 0..4 {
        let (x, y) = (dst[i][0], dst[i][1]);
        let (u, v) = (src[i][0], src[i][1]);
        m[2 * i] = [x, y, 1.0, 0.0, 0.0, 0.0, -u * x, -u * y, u];
        m[2 * i + 1] = [0.0, 0.0, 0.0, x, y, 1.0, -v * x, -v * y, v];
    }
    let h = solve_8x8(m)?;
    Some([h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7], 1.0])
}

#[inline]
fn sample_tile_bilinear(sdata: &[u8], sw_i: i32, sh_i: i32, u: f64, v: f64) -> [u8; 4] {
    let x0 = u.floor() as i32;
    let y0 = v.floor() as i32;
    let fx = (u - f64::from(x0)) as f32;
    let fy = (v - f64::from(y0)) as f32;
    let sample = |ix: i32, iy: i32| -> [f32; 4] {
        if ix < 0 || iy < 0 || ix >= sw_i || iy >= sh_i {
            return [0.0; 4];
        }
        let off = ((iy as usize) * (sw_i as usize) + (ix as usize)) * 4;
        [
            f32::from(sdata[off]),
            f32::from(sdata[off + 1]),
            f32::from(sdata[off + 2]),
            f32::from(sdata[off + 3]),
        ]
    };
    let p00 = sample(x0, y0);
    let p10 = sample(x0 + 1, y0);
    let p01 = sample(x0, y0 + 1);
    let p11 = sample(x0 + 1, y0 + 1);
    let w00 = (1.0 - fx) * (1.0 - fy);
    let w10 = fx * (1.0 - fy);
    let w01 = (1.0 - fx) * fy;
    let w11 = fx * fy;
    [
        (p00[0] * w00 + p10[0] * w10 + p01[0] * w01 + p11[0] * w11)
            .round()
            .clamp(0.0, 255.0) as u8,
        (p00[1] * w00 + p10[1] * w10 + p01[1] * w01 + p11[1] * w11)
            .round()
            .clamp(0.0, 255.0) as u8,
        (p00[2] * w00 + p10[2] * w10 + p01[2] * w01 + p11[2] * w11)
            .round()
            .clamp(0.0, 255.0) as u8,
        (p00[3] * w00 + p10[3] * w10 + p01[3] * w01 + p11[3] * w11)
            .round()
            .clamp(0.0, 255.0) as u8,
    ]
}

/// Warp a premultiplied RGBA source tile onto a screen quad `(dst_corners)` using
/// exact projective inverse homography and bilinear interpolation.
/// Returns `(origin_x, origin_y, warped_pixmap)` clipped to `[min_x, min_y, max_x, max_y]`.
pub fn warp_tile_to_quad(
    src: &Pixmap,
    dst_corners: [[f64; 2]; 4],
    clip: [u32; 4],
    max_work: u64,
) -> Option<(u32, u32, Pixmap)> {
    let mut min_fx = f64::INFINITY;
    let mut min_fy = f64::INFINITY;
    let mut max_fx = f64::NEG_INFINITY;
    let mut max_fy = f64::NEG_INFINITY;
    for [x, y] in dst_corners {
        if !x.is_finite() || !y.is_finite() {
            return None;
        }
        min_fx = min_fx.min(x);
        min_fy = min_fy.min(y);
        max_fx = max_fx.max(x);
        max_fy = max_fy.max(y);
    }
    let l = (min_fx.floor().max(0.0) as u32).max(clip[0]);
    let t = (min_fy.floor().max(0.0) as u32).max(clip[1]);
    let r = (max_fx.ceil().max(0.0) as u32).min(clip[2]);
    let b = (max_fy.ceil().max(0.0) as u32).min(clip[3]);
    if r <= l || b <= t {
        return None;
    }
    let wi = r - l;
    let hi = b - t;
    if u64::from(wi) * u64::from(hi) > max_work {
        return None;
    }
    let sw = src.width() as f64;
    let sh = src.height() as f64;
    let h = quad_to_rect_homography(dst_corners, sw, sh)?;
    let mut out = Pixmap::new(wi, hi)?;
    let sdata = src.data();
    let sw_i = src.width() as i32;
    let sh_i = src.height() as i32;
    let odata = out.data_mut();

    for py in 0..hi {
        let sy = f64::from(t + py) + 0.5;
        let row_off = (py as usize) * (wi as usize) * 4;
        for px in 0..wi {
            let sx = f64::from(l + px) + 0.5;
            let w = h[6] * sx + h[7] * sy + h[8];
            if w.abs() < 1e-9 {
                continue;
            }
            let u = (h[0] * sx + h[1] * sy + h[2]) / w - 0.5;
            let v = (h[3] * sx + h[4] * sy + h[5]) / w - 0.5;
            if u < -0.5 || v < -0.5 || u > sw - 0.5 || v > sh - 0.5 {
                continue;
            }
            let rgba = sample_tile_bilinear(sdata, sw_i, sh_i, u, v);
            let off = row_off + (px as usize) * 4;
            odata[off..off + 4].copy_from_slice(&rgba);
        }
    }
    Some((l, t, out))
}

/// Warp a tile whose 4 corners are given in camera space `[cx, cy, depth]`, cleanly clipping
/// against the near plane `depth >= 1.0` so layers straddling the camera never pop out.
pub fn warp_tile_camera_quad(
    src: &Pixmap,
    cam: &Camera3DView,
    cam_corners: [[f64; 3]; 4],
    clip: [u32; 4],
    max_work: u64,
) -> Option<(u32, u32, Pixmap)> {
    const NEAR: f64 = 1.0;
    let in_front: [bool; 4] = cam_corners.map(|c| c[2] > NEAR);
    if in_front.iter().all(|&f| f) {
        let mut dst = [[0.0; 2]; 4];
        for i in 0..4 {
            dst[i] = cam.project_camera(cam_corners[i])?.0;
        }
        return warp_tile_to_quad(src, dst, clip, max_work);
    }
    if in_front.iter().all(|&f| !f) {
        return None;
    }

    // Sutherland-Hodgman clip quad against `depth >= NEAR`, carrying source UV coordinates.
    let sw = src.width() as f64;
    let sh = src.height() as f64;
    let uvs = [[0.0, 0.0], [sw, 0.0], [sw, sh], [0.0, sh]];
    let mut poly: Vec<([f64; 3], [f64; 2])> = Vec::with_capacity(6);
    for i in 0..4 {
        let j = (i + 1) % 4;
        let a = cam_corners[i];
        let b = cam_corners[j];
        let ua = uvs[i];
        let ub = uvs[j];
        let a_in = a[2] >= NEAR;
        let b_in = b[2] >= NEAR;
        if a_in {
            poly.push((a, ua));
        }
        if a_in != b_in {
            let t = ((NEAR - a[2]) / (b[2] - a[2])).clamp(0.0, 1.0);
            let pt = [
                a[0] + (b[0] - a[0]) * t,
                a[1] + (b[1] - a[1]) * t,
                NEAR + 1e-4,
            ];
            let uv = [ua[0] + (ub[0] - ua[0]) * t, ua[1] + (ub[1] - ua[1]) * t];
            poly.push((pt, uv));
        }
    }
    if poly.len() < 3 {
        return None;
    }

    struct PVert {
        scr: [f64; 2],
        inv_z: f64,
        u_over_z: f64,
        v_over_z: f64,
    }
    let mut pverts = Vec::with_capacity(poly.len());
    let mut min_fx = f64::INFINITY;
    let mut min_fy = f64::INFINITY;
    let mut max_fx = f64::NEG_INFINITY;
    let mut max_fy = f64::NEG_INFINITY;
    for (pt, uv) in poly {
        let (scr, depth) = cam.project_camera(pt)?;
        min_fx = min_fx.min(scr[0]);
        min_fy = min_fy.min(scr[1]);
        max_fx = max_fx.max(scr[0]);
        max_fy = max_fy.max(scr[1]);
        let inv_z = 1.0 / depth;
        pverts.push(PVert {
            scr,
            inv_z,
            u_over_z: uv[0] * inv_z,
            v_over_z: uv[1] * inv_z,
        });
    }

    let l = (min_fx.floor().max(0.0) as u32).max(clip[0]);
    let t = (min_fy.floor().max(0.0) as u32).max(clip[1]);
    let r = (max_fx.ceil().max(0.0) as u32).min(clip[2]);
    let b = (max_fy.ceil().max(0.0) as u32).min(clip[3]);
    if r <= l || b <= t {
        return None;
    }
    let wi = r - l;
    let hi = b - t;
    if u64::from(wi) * u64::from(hi) > max_work {
        return None;
    }

    let mut out = Pixmap::new(wi, hi)?;
    let sdata = src.data();
    let sw_i = src.width() as i32;
    let sh_i = src.height() as i32;
    let odata = out.data_mut();
    let edge = |ax: f64, ay: f64, bx: f64, by: f64, px: f64, py: f64| -> f64 {
        (px - ax) * (by - ay) - (py - ay) * (bx - ax)
    };

    for k in 1..(pverts.len() - 1) {
        let v0 = &pverts[0];
        let v1 = &pverts[k];
        let v2 = &pverts[k + 1];
        let area = edge(
            v0.scr[0], v0.scr[1], v1.scr[0], v1.scr[1], v2.scr[0], v2.scr[1],
        );
        if area.abs() < 1e-4 {
            continue;
        }
        let inv_area = 1.0 / area;
        let x0 = ((v0.scr[0].min(v1.scr[0]).min(v2.scr[0]).floor() as i64) - i64::from(l))
            .clamp(0, wi as i64 - 1) as u32;
        let x1 = ((v0.scr[0].max(v1.scr[0]).max(v2.scr[0]).ceil() as i64) - i64::from(l))
            .clamp(0, wi as i64 - 1) as u32;
        let y0 = ((v0.scr[1].min(v1.scr[1]).min(v2.scr[1]).floor() as i64) - i64::from(t))
            .clamp(0, hi as i64 - 1) as u32;
        let y1 = ((v0.scr[1].max(v1.scr[1]).max(v2.scr[1]).ceil() as i64) - i64::from(t))
            .clamp(0, hi as i64 - 1) as u32;
        for py in y0..=y1 {
            let sy = f64::from(t + py) + 0.5;
            let row_off = (py as usize) * (wi as usize) * 4;
            for px in x0..=x1 {
                let sx = f64::from(l + px) + 0.5;
                let w0 = edge(v1.scr[0], v1.scr[1], v2.scr[0], v2.scr[1], sx, sy) * inv_area;
                let w1 = edge(v2.scr[0], v2.scr[1], v0.scr[0], v0.scr[1], sx, sy) * inv_area;
                let w2 = 1.0 - w0 - w1;
                if w0 < -1e-4 || w1 < -1e-4 || w2 < -1e-4 {
                    continue;
                }
                let inv_z = w0 * v0.inv_z + w1 * v1.inv_z + w2 * v2.inv_z;
                if inv_z <= 1e-9 {
                    continue;
                }
                let u = (w0 * v0.u_over_z + w1 * v1.u_over_z + w2 * v2.u_over_z) / inv_z - 0.5;
                let v = (w0 * v0.v_over_z + w1 * v1.v_over_z + w2 * v2.v_over_z) / inv_z - 0.5;
                if u < -0.5 || v < -0.5 || u > sw - 0.5 || v > sh - 0.5 {
                    continue;
                }
                let rgba = sample_tile_bilinear(sdata, sw_i, sh_i, u, v);
                let off = row_off + (px as usize) * 4;
                odata[off..off + 4].copy_from_slice(&rgba);
            }
        }
    }
    Some((l, t, out))
}
