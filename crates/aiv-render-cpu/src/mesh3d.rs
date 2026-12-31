//! Deterministic pure-Rust CPU toon/cel 3D triangle rasterizer with Z-buffer
//! and anime ink silhouette/crease outline pass for `.aivmesh` assets.
use crate::cam3d::{Camera3DView, rot_x_mat, rot_y_mat, rot_z_mat};
use aiv_assets::mesh::{MeshData, MeshMaterial};
use aiv_ir::Pose;
use tiny_skia::Pixmap;

fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn norm3(v: [f64; 3]) -> [f64; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if l > 1e-9 {
        [v[0] / l, v[1] / l, v[2] / l]
    } else {
        [0.0, -1.0, 0.0]
    }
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

fn mat3_vec(m: [[f64; 3]; 3], v: [f64; 3]) -> [f64; 3] {
    [
        m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
        m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
        m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
    ]
}

fn lerp_rgb(a: [u8; 3], b: [u8; 3], t: f64) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        (f64::from(a[0]) + (f64::from(b[0]) - f64::from(a[0])) * t).round() as u8,
        (f64::from(a[1]) + (f64::from(b[1]) - f64::from(a[1])) * t).round() as u8,
        (f64::from(a[2]) + (f64::from(b[2]) - f64::from(a[2])) * t).round() as u8,
    ]
}

fn shade_toon(mat: &MeshMaterial, n_cam: [f64; 3], light_dir: [f64; 3]) -> [u8; 3] {
    if mat.unlit {
        return mat.base_rgb;
    }
    let ndotl = dot3(n_cam, light_dir);
    // Half-vector between view (0, 0, 1) and key light for crisp anime specular gleam.
    let half_v = norm3([light_dir[0], light_dir[1], light_dir[2] + 1.0]);
    let ndoth = dot3(n_cam, half_v).max(0.0);
    // Grazing Fresnel rim light for dramatic anime backlight separation.
    let view_facing = n_cam[2].abs().clamp(0.0, 1.0);
    let rim = (1.0 - view_facing).powf(2.5);
    if rim > 0.56 && ndotl > -0.25 {
        return mat.rim_rgb;
    }
    if ndoth > 0.92 && ndotl > 0.25 {
        return lerp_rgb(mat.base_rgb, [255, 252, 240], 0.55);
    }
    if ndotl > 0.50 {
        lerp_rgb(mat.base_rgb, mat.rim_rgb, 0.26)
    } else if ndotl > 0.06 {
        mat.base_rgb
    } else if ndotl > -0.45 {
        mat.shade_rgb
    } else {
        // Subtle cool-indigo shadow core depth
        lerp_rgb(mat.shade_rgb, [22, 18, 42], 0.28)
    }
}

/// Rasterize an `.aivmesh` object into a tightly cropped premultiplied RGBA `Pixmap`
/// placed at output canvas coordinates `(origin_x, origin_y)`.
pub fn render_mesh(
    mesh: &MeshData,
    mesh_size: [f64; 2],
    pose: &Pose,
    cam: &Camera3DView,
    clip: [u32; 4],
    max_work: u64,
) -> Option<(u32, u32, Pixmap)> {
    let sx = mesh_size[0] * 0.5 * pose.effective_scale();
    let sy = mesh_size[1] * 0.5 * pose.effective_scale();
    let sz = sx.min(sy);
    let rot_obj = mat3_mul(
        mat3_mul(rot_y_mat(pose.rot_y), rot_x_mat(pose.rot_x)),
        rot_z_mat(pose.angle),
    );
    let origin_world = [
        pose.joint[0] - cam.movie_size[0] * 0.5,
        pose.joint[1] - cam.movie_size[1] * 0.5,
        pose.z,
    ];

    // Transform all vertices to camera & screen space.
    struct XVert {
        screen: [f64; 2],
        depth: f64,
        cam_norm: [f64; 3],
        valid: bool,
    }
    let mut xverts = Vec::with_capacity(mesh.vertices.len());
    let mut min_fx = f64::INFINITY;
    let mut min_fy = f64::INFINITY;
    let mut max_fx = f64::NEG_INFINITY;
    let mut max_fy = f64::NEG_INFINITY;
    let mut max_outline = 0.0f32;
    for m in &mesh.materials {
        max_outline = max_outline.max(m.outline_width);
    }

    for v in &mesh.vertices {
        let local_p = [
            f64::from(v.pos[0]) * sx,
            f64::from(v.pos[1]) * sy,
            f64::from(v.pos[2]) * sz,
        ];
        let rp = mat3_vec(rot_obj, local_p);
        let wp = [
            origin_world[0] + rp[0],
            origin_world[1] + rp[1],
            origin_world[2] + rp[2],
        ];
        let wn = norm3(mat3_vec(
            rot_obj,
            [
                f64::from(v.normal[0]),
                f64::from(v.normal[1]),
                f64::from(v.normal[2]),
            ],
        ));
        let cn = norm3(mat3_vec(cam.rot, wn));
        if let Some((scr, depth)) = cam.project_world(wp) {
            min_fx = min_fx.min(scr[0]);
            min_fy = min_fy.min(scr[1]);
            max_fx = max_fx.max(scr[0]);
            max_fy = max_fy.max(scr[1]);
            xverts.push(XVert {
                screen: scr,
                depth,
                cam_norm: cn,
                valid: true,
            });
        } else {
            xverts.push(XVert {
                screen: [0.0, 0.0],
                depth: 0.0,
                cam_norm: cn,
                valid: false,
            });
        }
    }

    let pad = (f64::from(max_outline) * cam.scale).ceil() + 3.0;
    let l = ((min_fx - pad).floor().max(0.0) as u32).max(clip[0]);
    let t = ((min_fy - pad).floor().max(0.0) as u32).max(clip[1]);
    let r = ((max_fx + pad).ceil().max(0.0) as u32).min(clip[2]);
    let b = ((max_fy + pad).ceil().max(0.0) as u32).min(clip[3]);
    if r <= l || b <= t {
        return None;
    }
    let wi = (r - l) as usize;
    let hi = (b - t) as usize;
    if (wi as u64) * (hi as u64) > max_work {
        return None;
    }

    let mut out = Pixmap::new(wi as u32, hi as u32)?;
    let mut zbuf = vec![f64::INFINITY; wi * hi];
    let mut nbuf = vec![[0.0f32; 3]; wi * hi];
    let mut obuf = vec![0.0f32; wi * hi];
    let odata = out.data_mut();
    // Classic anime upper-left-front key light direction (in camera space, +Y is down, +Z is toward viewer).
    let light_dir = norm3([-0.45, -0.62, 0.64]);

    let edge = |ax: f64, ay: f64, bx: f64, by: f64, px: f64, py: f64| -> f64 {
        (px - ax) * (by - ay) - (py - ay) * (bx - ax)
    };

    for tri in &mesh.triangles {
        let v0 = &xverts[tri.indices[0] as usize];
        let v1 = &xverts[tri.indices[1] as usize];
        let v2 = &xverts[tri.indices[2] as usize];
        if !v0.valid || !v1.valid || !v2.valid {
            continue;
        }
        let area = edge(
            v0.screen[0],
            v0.screen[1],
            v1.screen[0],
            v1.screen[1],
            v2.screen[0],
            v2.screen[1],
        );
        if area.abs() < 1e-4 {
            continue;
        }
        let inv_area = 1.0 / area;
        let mat = &mesh.materials[tri.material as usize];
        let min_x = v0.screen[0].min(v1.screen[0]).min(v2.screen[0]);
        let max_x = v0.screen[0].max(v1.screen[0]).max(v2.screen[0]);
        let min_y = v0.screen[1].min(v1.screen[1]).min(v2.screen[1]);
        let max_y = v0.screen[1].max(v1.screen[1]).max(v2.screen[1]);
        let x0 = ((min_x.floor() as i64) - i64::from(l)).clamp(0, wi as i64 - 1) as usize;
        let x1 = ((max_x.ceil() as i64) - i64::from(l)).clamp(0, wi as i64 - 1) as usize;
        let y0 = ((min_y.floor() as i64) - i64::from(t)).clamp(0, hi as i64 - 1) as usize;
        let y1 = ((max_y.ceil() as i64) - i64::from(t)).clamp(0, hi as i64 - 1) as usize;
        let inv_z0 = 1.0 / v0.depth;
        let inv_z1 = 1.0 / v1.depth;
        let inv_z2 = 1.0 / v2.depth;

        for py in y0..=y1 {
            let sy = f64::from(t) + py as f64 + 0.5;
            for px in x0..=x1 {
                let sx = f64::from(l) + px as f64 + 0.5;
                let w0 = edge(
                    v1.screen[0],
                    v1.screen[1],
                    v2.screen[0],
                    v2.screen[1],
                    sx,
                    sy,
                ) * inv_area;
                let w1 = edge(
                    v2.screen[0],
                    v2.screen[1],
                    v0.screen[0],
                    v0.screen[1],
                    sx,
                    sy,
                ) * inv_area;
                let w2 = 1.0 - w0 - w1;
                if w0 < -1e-4 || w1 < -1e-4 || w2 < -1e-4 {
                    continue;
                }
                let inv_z = w0 * inv_z0 + w1 * inv_z1 + w2 * inv_z2;
                if inv_z <= 1e-9 {
                    continue;
                }
                let depth = 1.0 / inv_z;
                let idx = py * wi + px;
                if depth >= zbuf[idx] {
                    continue;
                }
                zbuf[idx] = depth;
                let mut n = norm3([
                    w0 * v0.cam_norm[0] + w1 * v1.cam_norm[0] + w2 * v2.cam_norm[0],
                    w0 * v0.cam_norm[1] + w1 * v1.cam_norm[1] + w2 * v2.cam_norm[1],
                    w0 * v0.cam_norm[2] + w1 * v1.cam_norm[2] + w2 * v2.cam_norm[2],
                ]);
                if n[2] < 0.0 {
                    // Two-sided thin surfaces (e.g. billowing sails): flip normal toward camera.
                    n = [-n[0], -n[1], -n[2]];
                }
                nbuf[idx] = [n[0] as f32, n[1] as f32, n[2] as f32];
                obuf[idx] = mat.outline_width;
                let [cr, cg, cb] = shade_toon(mat, n, light_dir);
                let off = idx * 4;
                odata[off] = cr;
                odata[off + 1] = cg;
                odata[off + 2] = cb;
                odata[off + 3] = 255;
            }
        }
    }

    // Smooth anti-aliased anime silhouette & delicate crease ink outline pass.
    let ink_r_f = (f64::from(max_outline) * cam.scale).clamp(0.0, 4.5);
    let ink_radius = ink_r_f.ceil() as i32;
    if ink_radius > 0 && ink_r_f >= 0.35 {
        let z_orig = zbuf.clone();
        let n_orig = nbuf.clone();
        let ink_rgb = [22.0f64, 15.0, 28.0];
        for py in 0..hi {
            for px in 0..wi {
                let idx = py * wi + px;
                let z = z_orig[idx];
                if !z.is_finite() {
                    let mut best_d2 = f64::INFINITY;
                    let mut local_r = 0.0f64;
                    for dy in -ink_radius..=ink_radius {
                        let ny = py as i32 + dy;
                        if ny < 0 || ny >= hi as i32 {
                            continue;
                        }
                        for dx in -ink_radius..=ink_radius {
                            let d2 = f64::from(dx * dx + dy * dy);
                            if d2 >= best_d2 {
                                continue;
                            }
                            let nx = px as i32 + dx;
                            if nx < 0 || nx >= wi as i32 {
                                continue;
                            }
                            let nidx = ny as usize * wi + nx as usize;
                            if z_orig[nidx].is_finite() && obuf[nidx] > 0.0 {
                                best_d2 = d2;
                                local_r = (f64::from(obuf[nidx]) * cam.scale).clamp(0.5, 4.5);
                            }
                        }
                    }
                    if best_d2.is_finite() {
                        let d = best_d2.sqrt();
                        let alpha = ((local_r + 0.35 - d) / 1.05).clamp(0.0, 1.0);
                        if alpha > 0.02 {
                            let a = (alpha * 255.0).round() as u8;
                            let off = idx * 4;
                            // Premultiplied RGBA
                            odata[off] = (ink_rgb[0] * alpha).round() as u8;
                            odata[off + 1] = (ink_rgb[1] * alpha).round() as u8;
                            odata[off + 2] = (ink_rgb[2] * alpha).round() as u8;
                            odata[off + 3] = a;
                        }
                    }
                } else if obuf[idx] > 0.0 {
                    // Inside mesh: delicate crease / occlusion line blended cleanly.
                    let n0 = n_orig[idx];
                    let mut strength = 0.0f64;
                    for (dx, dy) in [(1i32, 0i32), (0, 1)] {
                        let nx = px as i32 + dx;
                        let ny = py as i32 + dy;
                        if nx >= wi as i32 || ny >= hi as i32 {
                            continue;
                        }
                        let nidx = ny as usize * wi + nx as usize;
                        let zn = z_orig[nidx];
                        if zn.is_finite() {
                            let n1 = n_orig[nidx];
                            let nd = n0[0] * n1[0] + n0[1] * n1[1] + n0[2] * n1[2];
                            let dz = (z - zn).abs() / z.max(1.0);
                            if dz > 0.075 {
                                strength = strength.max(0.88);
                            } else if nd < 0.34 {
                                strength = strength.max(0.68);
                            }
                        }
                    }
                    if strength > 0.0 {
                        let off = idx * 4;
                        let inv = 1.0 - strength;
                        odata[off] =
                            (f64::from(odata[off]) * inv + ink_rgb[0] * strength).round() as u8;
                        odata[off + 1] =
                            (f64::from(odata[off + 1]) * inv + ink_rgb[1] * strength).round() as u8;
                        odata[off + 2] =
                            (f64::from(odata[off + 2]) * inv + ink_rgb[2] * strength).round() as u8;
                    }
                }
            }
        }
    }

    Some((l, t, out))
}
