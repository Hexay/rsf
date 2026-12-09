//! `raycast_heightField` (GuRaycastTests.cpp) with one hit, as `Physics.Raycast` runs it on the
//! TerrainCollider: the inflated local-bounds pretest and far-start offset, then
//! `traceSegment<HFTraceSegmentCallback, false, false>` (GuHeightFieldUtil.h), whose DDA tests each
//! cell's two triangles in (u, h, v) space with an enlarged, back-face-culled `intersectRayTriangle`.

use super::trace::{ceil_up, floor_down};
use super::{PxField, center_extents, px_max, px_min, ray_aabb2};
use crate::math::{Vec3, v3};
use crate::mesh::intersect_ray_triangle_enlarged;

/// `GU_RAY_SURFACE_OFFSET`.
const SURFACE_OFFSET: f32 = 10.0;
const NORMALIZATION_EPSILON: f32 = 1e-20;

/// A raycast hit: `distance` along the ray, world `point` and `normal`, PhysX's face index.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PxRay {
    pub distance: f32,
    pub point: Vec3,
    pub normal: Vec3,
    pub triangle: u32,
}

fn magnitude(v: Vec3) -> f32 {
    v.dot(v).sqrt()
}

/// `Gu::rayAABBIntersect2` (with `RAYAABB_EPSILON`): the entry distance, 0 from inside.
fn ray_aabb_intersect2(min: Vec3, max: Vec3, origin: Vec3, dir: Vec3) -> Option<f32> {
    const EPS: f32 = 0.00001;
    let (lo, hi, o, d) = ([min.x, min.y, min.z], [max.x, max.y, max.z], [origin.x, origin.y, origin.z], [dir.x, dir.y, dir.z]);
    let mut inside = true;
    let mut max_t = [-1.0f32; 3];
    for i in 0..3 {
        if o[i] < lo[i] {
            inside = false;
            if d[i].to_bits() != 0 {
                max_t[i] = (lo[i] - o[i]) / d[i];
            }
        } else if o[i] > hi[i] {
            inside = false;
            if d[i].to_bits() != 0 {
                max_t[i] = (hi[i] - o[i]) / d[i];
            }
        }
    }
    if inside {
        return Some(0.0);
    }
    let mut plane = 0;
    if max_t[1] > max_t[plane] {
        plane = 1;
    }
    if max_t[2] > max_t[plane] {
        plane = 2;
    }
    if max_t[plane].is_sign_negative() {
        return None;
    }
    for i in (0..3).filter(|&i| i != plane) {
        let c = o[i] + max_t[plane] * d[i];
        if c < lo[i] - EPS || c > hi[i] + EPS {
            return None;
        }
    }
    Some(max_t[plane])
}

/// `Gu::intersectRayTriangle` with culling, enlarged 1e-4: `t` along the (unit) ray.
fn intersect_ray_triangle(orig: Vec3, dir: Vec3, v0: Vec3, v1: Vec3, v2: Vec3) -> Option<f32> {
    intersect_ray_triangle_enlarged(orig, dir, [v0, v1, v2], 1e-4).map(|(t, ..)| t)
}

impl PxField {
    /// `PxScene::raycast` against the terrain alone (closest hit); `dir` as `new Ray` left it.
    pub(crate) fn raycast(&self, origin: Vec3, dir: Vec3, max_dist: f32) -> Option<PxRay> {
        // the pose's rotation is the identity: its inverse transform is the subtraction, exactly
        let local_orig = origin - self.pose;
        let mut norm_dir = dir;
        let mag = magnitude(dir);
        if mag >= NORMALIZATION_EPSILON {
            norm_dir = dir * (1.0 / mag);
        }
        let (lo, hi) = self.local_bounds();
        let (center, ext) = center_extents(lo, hi);
        let ext = ext * 1.01;
        let (lo, hi) = (center - ext, center + ext);
        let t = ray_aabb_intersect2(lo, hi, local_orig, dir)?;
        if t > max_dist {
            return None;
        }
        let (offset, start) = if t > 0.0 {
            let offset = t - SURFACE_OFFSET;
            (offset, local_orig + norm_dir * offset)
        } else {
            (0.0, local_orig)
        };
        let widest = px_max(hi.x - lo.x, px_max(hi.y - lo.y, hi.z - lo.z));
        let length = px_min(max_dist - offset, SURFACE_OFFSET + 2.0 * widest);
        let (pos, triangle) = self.trace_ray(start, norm_dir, length, (lo, hi))?;
        let mut normal = self.normal_at_shape_point(pos.x, pos.z);
        let m = magnitude(normal);
        if m > 0.0 {
            normal = normal * (1.0 / m);
        }
        let distance = px_max(0.0, (pos - local_orig).dot(dir));
        Some(PxRay { distance, point: pos + self.pose, normal, triangle })
    }

    /// `traceSegment<…, false, false>` stopping at the first face hit: the shape-space hit point
    /// and the face index.
    fn trace_ray(&self, p0_in: Vec3, dir: Vec3, len: f32, (lo, hi): (Vec3, Vec3)) -> Option<(Vec3, u32)> {
        let (hit, tnear, tfar) = ray_aabb2(lo, hi, p0_in, dir, len);
        if !hit {
            return None;
        }
        let p0 = p0_in + dir * tnear;
        let p1 = p0_in + dir * tfar;
        let (row_scale, column_scale, hs) = (self.row_scale, self.column_scale, self.height_scale);
        let (nb_vi, nb_ui) = (self.res as i32, self.res as i32);
        let clamp_eps = 1e-7f32;
        let nb_ucells = (nb_ui - 1) as f32 * (1.0 - clamp_eps);
        let nb_vcells = (nb_vi - 1) as f32 * (1.0 - clamp_eps);
        let uu0 = p0.x * self.one_over_row;
        let u0 = px_min(px_max(uu0, 1e-7), nb_ucells);
        let uv0 = p0.z * self.one_over_column;
        let v0 = px_min(px_max(uv0, 1e-7), nb_vcells);
        let h0 = p0.y;
        let uu1 = p1.x * self.one_over_row;
        let uv1 = p1.z * self.one_over_column;
        let (mut du, mut dv, dh) = (uu1 - uu0, uv1 - uv0, p1.y - h0);
        let step_uif = if du >= 0.0 { 1.0f32 } else { -1.0 };
        let step_vif = if dv >= 0.0 { 1.0f32 } else { -1.0 };
        let (step_ui, step_vi) = (step_uif as i32, step_vif as i32); // as-ok: ±1
        if du.abs() < 1e-10 {
            du = step_uif * 1e-10;
        }
        if dv.abs() < 1e-10 {
            dv = step_vif * 1e-10;
        }
        let auh_p0 = v3(p0_in.x * self.one_over_row, p0_in.y, p0_in.z * self.one_over_column);
        let duhv = v3(dir.x * len * self.one_over_row, dir.y * len, dir.z * len * self.one_over_column);
        let duhv_length = magnitude(duhv);
        let mut dn = duhv;
        if duhv_length > NORMALIZATION_EPSILON {
            dn = duhv * (1.0 / duhv_length);
        }
        let mut ui = rsf_cast::f32_i32(if du > 0.0 { u0.floor() } else { u0.ceil() });
        let mut vi = rsf_cast::f32_i32(if dv > 0.0 { v0.floor() } else { v0.ceil() });
        let uhit0 = if du > 0.0 { ceil_up(u0) } else { floor_down(u0) };
        let vhit0 = if dv > 0.0 { ceil_up(v0) } else { floor_down(v0) };
        let mut tu = (uhit0 - uu0) / du;
        let mut tv = (vhit0 - uv0) / dv;
        if tu < 0.0 {
            tu = (clamp_eps / du).abs();
        }
        if tv < 0.0 {
            tv = (clamp_eps / dv).abs();
        }
        let (step_tu, step_tv) = (1.0 / du.abs(), 1.0 / dv.abs());
        let h_from_t = |t: f32| h0 + t * dh;
        let (mut uif, mut vif) = (ui as f32, vi as f32);
        let uflip = (1 - step_ui) as usize;
        let vflip = ((1 - step_vi) / 2) as usize;
        let t_end = 1.0f32 - 1e-4;
        let height = |vertex: i64| self.samples[vertex as usize] as f32 * hs;
        let mut h_prev = h_from_t(0.0);
        loop {
            let t_min = px_min(tu, tv);
            let h_next = h_from_t(t_min);
            let col0 = i64::from(nb_vi) * i64::from(ui) + i64::from(vi);
            let col1 = i64::from(nb_vi) * i64::from(ui + step_ui) + i64::from(vi);
            let h = [height(col0), height(col0 + i64::from(step_vi)), height(col1), height(col1 + i64::from(step_vi))];
            let min_h = px_min(px_min(h[0], h[1]), px_min(h[2], h[3]));
            let max_h = px_max(px_max(h[0], h[1]), px_max(h[2], h[3]));
            let (range_min, range_max) = (px_min(h_prev, h_next), px_max(h_prev, h_next));
            if !(range_min - 1e-4 > max_h || range_max + 1e-4 < min_h) {
                let (h00, h01, h10, h11) = (h[uflip + vflip], h[1 + uflip - vflip], h[2 - uflip + vflip], h[3 - uflip - vflip]);
                let (min_u, max_u) = (px_min(uif, uif + step_uif), px_max(uif, uif + step_uif));
                let (min_v, max_v) = (px_min(vif, vif + step_vif), px_max(vif, vif + step_vif));
                let (p00, p01, p10, p11) = (v3(min_u, h00, min_v), v3(min_u, h01, max_v), v3(max_u, h10, min_v), v3(max_u, h11, max_v));
                let cell = (nb_vi * (ui + step_ui).min(ui) + (vi + step_vi).min(vi)) as u32;
                // every sample's tess bit is set (isZerothVertexShared): no pointer rotation
                let within = |t: f32| (t >= 0.0 && t <= duhv_length).then_some(t);
                let t0 = intersect_ray_triangle(auh_p0, dn, p10, p00, p11).and_then(within);
                let t1 = intersect_ray_triangle(auh_p0, dn, p01, p11, p00).and_then(within);
                let first = match (t0, t1) {
                    (Some(a), b) if a <= b.unwrap_or(f32::MAX) => Some((a, cell * 2)),
                    (a, Some(b)) if b <= a.unwrap_or(f32::MAX) => Some((b, cell * 2 + 1)),
                    _ => None,
                };
                if let Some((t, tri)) = first {
                    let p = v3((auh_p0.x + dn.x * t) * row_scale, auh_p0.y + dn.y * t, (auh_p0.z + dn.z * t) * column_scale);
                    return Some((p, tri));
                }
            }
            if tu < tv {
                ui += step_ui;
                if ui + step_ui < 0 || ui + step_ui >= nb_ui {
                    break;
                }
                uif += step_uif;
                tu += step_tu;
            } else {
                vi += step_vi;
                if vi + step_vi < 0 || vi + step_vi >= nb_vi {
                    break;
                }
                vif += step_vif;
                tv += step_tv;
            }
            h_prev = h_next;
            if t_min >= t_end {
                break;
            }
        }
        None
    }

    /// `HeightFieldUtil::getNormalAtShapePoint` (unnormalized; tess bit set everywhere).
    fn normal_at_shape_point(&self, x: f32, z: f32) -> Vec3 {
        let (xc, yc, zc) = (self.one_over_row, self.one_over_height, self.one_over_column);
        let (x, z) = (px_max(x * xc, 0.0), px_max(z * zc, 0.0));
        let limit = (self.res - 2) as f32;
        let x1 = px_min(x, limit + (1.0 - (x + 1.0).abs() * 1e-6));
        let z1 = px_min(z, limit + (1.0 - (z + 1.0).abs() * 1e-6));
        let (fx, fz) = (x1.floor(), z1.floor());
        let (frac_x, frac_z) = (x1 - fx, z1 - fz);
        let columns = self.res;
        let vertex = rsf_cast::f32_u32(fx * columns as f32 + fz) as usize;
        let s = |i: usize| i32::from(self.samples[i]);
        let (ih0, ih2) = (s(vertex), s(vertex + columns + 1));
        if frac_z >= frac_x {
            let ih1 = s(vertex + 1);
            v3((ih1 - ih2) as f32 * xc, yc, (ih0 - ih1) as f32 * zc)
        } else {
            let ih1 = s(vertex + columns);
            v3((ih0 - ih1) as f32 * xc, yc, (ih1 - ih2) as f32 * zc)
        }
    }
}
