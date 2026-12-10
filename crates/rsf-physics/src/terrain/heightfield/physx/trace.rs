//! `HeightFieldUtil::traceSegment<T, false, true>`: the DDA over cells with an inflated
//! extent (`OverlapTraceSegment`), handing triangle indices to the sweep in batches of
//! `HF_SWEEP_REPORT_BUFFER_SIZE`. The batch boundaries matter: each batch is swept from scratch.

use super::{PxField, px_max, px_min, ray_aabb2};
use crate::math::Vec3;

const BUFFER: usize = 64;

#[derive(Clone, Copy)]
struct Rect {
    min_u: i32,
    max_u: i32,
    min_v: i32,
    max_v: i32,
}

/// `OverlapLine`: a row (`column == false`, `line` = u) or a column of new cells.
struct Line {
    column: bool,
    line: i32,
    min: i32,
    max: i32,
}

struct Overlap<'a, F: FnMut(&[u32]) -> bool> {
    hf: &'a PxField,
    on_batch: F,
    min_y: f32,
    max_y: f32,
    min_row: i32,
    max_row: i32,
    min_column: i32,
    max_column: i32,
    offset_u: i32,
    offset_v: i32,
    step_u: i32,
    step_v: i32,
    previous: Option<Rect>,
    buffer: Vec<u32>,
}

/// `HeightField::getMin` / `getMax`: clamped floor / ceil of a cell coordinate.
fn clamp_cell(x: f32, nb: usize, round: fn(f32) -> f32) -> i32 {
    if x < 0.0 {
        0
    } else if x > nb as f32 {
        nb as i32
    } else {
        round(x) as u32 as i32 // as-ok: 0 <= x <= nb here
    }
}

impl<F: FnMut(&[u32]) -> bool> Overlap<'_, F> {
    fn rect(&self, ui: i32, vi: i32) -> Rect {
        Rect { min_u: ui - self.offset_u, max_u: ui + self.offset_u, min_v: vi - self.offset_v, max_v: vi + self.offset_v }
    }

    /// `init` (first call) or `step`; false = the callback aborted.
    fn visit(&mut self, ui: i32, vi: i32, step_ui: i32, step_vi: i32) -> bool {
        let current = self.rect(ui, vi);
        let ok = match self.previous {
            None => {
                self.step_u = if step_ui > 0 { 0 } else { -1 };
                self.step_v = if step_vi > 0 { 0 } else { -1 };
                self.visit_rect(current)
            }
            Some(previous) => match difference(current, previous) {
                Some(line) => self.visit_line(line),
                None => true,
            },
        };
        if !ok || !self.report() {
            return false;
        }
        self.previous = Some(current);
        true
    }

    fn visit_rect(&mut self, r: Rect) -> bool {
        for ui in r.min_u + self.step_u..=r.max_u + self.step_u {
            if ui < self.min_row {
                continue;
            }
            if ui >= self.max_row {
                break;
            }
            for vi in r.min_v + self.step_v..=r.max_v + self.step_v {
                if vi < self.min_column {
                    continue;
                }
                if vi >= self.max_column {
                    break;
                }
                if !self.test(ui * self.hf.res as i32 + vi) {
                    return false;
                }
            }
        }
        true
    }

    fn visit_line(&mut self, l: Line) -> bool {
        if l.min > l.max {
            return true;
        }
        let res = self.hf.res as i32;
        if l.column {
            let vi = l.line + self.step_v;
            if vi < self.min_column || vi >= self.max_column {
                return true;
            }
            for ui in l.min + self.step_u..=l.max + self.step_u {
                if ui >= self.max_row {
                    break;
                }
                if ui >= self.min_row && !self.test(res * ui + vi) {
                    return false;
                }
            }
        } else {
            let ui = l.line + self.step_u;
            if ui < self.min_row || ui >= self.max_row {
                return true;
            }
            for vi in l.min + self.step_v..=l.max + self.step_v {
                if vi >= self.max_column {
                    break;
                }
                if vi >= self.min_column && !self.test(res * ui + vi) {
                    return false;
                }
            }
        }
        true
    }

    /// `testVertexIndex`: the cell's two triangles unless all four heights miss the y range.
    fn test(&mut self, vertex: i32) -> bool {
        let (v, res) = (vertex as usize, self.hf.res);
        let h = [self.hf.height(v), self.hf.height(v + 1), self.hf.height(v + res), self.hf.height(v + res + 1)];
        if h.iter().all(|&h| self.max_y < h) || h.iter().all(|&h| self.min_y > h) {
            return true;
        }
        self.add(vertex as u32 * 2) && self.add(vertex as u32 * 2 + 1)
    }

    fn add(&mut self, triangle: u32) -> bool {
        if self.buffer.len() == BUFFER && !self.report() {
            return false;
        }
        self.buffer.push(triangle);
        true
    }

    fn report(&mut self) -> bool {
        if self.buffer.is_empty() {
            return true;
        }
        let again = (self.on_batch)(&self.buffer);
        self.buffer.clear();
        again
    }
}

/// `computeRectangleDifference`: the row or column the move from `previous` added.
fn difference(current: Rect, previous: Rect) -> Option<Line> {
    if current.min_u != previous.min_u {
        let line = if current.min_u < previous.min_u { current.min_u } else { current.max_u };
        return Some(Line { column: false, line, min: current.min_v, max: current.max_v });
    }
    (current.min_v != previous.min_v).then(|| {
        let line = if current.min_v < previous.min_v { current.min_v } else { current.max_v };
        Line { column: true, line, min: current.min_u, max: current.max_u }
    })
}

pub(super) fn floor_down(x: f32) -> f32 {
    let f = x.floor();
    if f == x { f - 1.0 } else { f }
}

pub(super) fn ceil_up(x: f32) -> f32 {
    let f = x.ceil();
    if f == x { f + 1.0 } else { f }
}

impl PxField {
    /// The segment `p0 + dir * [0, len]` in shape space, inflated by `extent`, against the
    /// heightfield whose local bounds are `(lo, hi)`; `on_batch` returns false to stop.
    pub(super) fn trace(&self, p0: Vec3, dir: Vec3, len: f32, (lo, hi): (Vec3, Vec3), extent: Vec3, on_batch: impl FnMut(&[u32]) -> bool) {
        let (hit, tnear, tfar) = ray_aabb2(lo, hi, p0, dir, len);
        if !hit {
            return;
        }
        let near = p0 + dir * tnear;
        let far = p0 + dir * tfar;
        let end = p0 + dir * len;
        let (rows, columns) = (self.res, self.res);
        let mut ov = Overlap {
            hf: self,
            on_batch,
            min_y: (px_min(end.y, p0.y) - extent.y) * self.one_over_height,
            max_y: (px_max(end.y, p0.y) + extent.y) * self.one_over_height,
            min_row: clamp_cell((px_min(end.x, p0.x) - extent.x) * self.one_over_row, rows - 2, f32::floor),
            max_row: clamp_cell((px_max(end.x, p0.x) + extent.x) * self.one_over_row, rows - 1, f32::ceil),
            min_column: clamp_cell((px_min(end.z, p0.z) - extent.z) * self.one_over_column, columns - 2, f32::floor),
            max_column: clamp_cell((px_max(end.z, p0.z) + extent.z) * self.one_over_column, columns - 1, f32::ceil),
            offset_u: 0,
            offset_v: 0,
            step_u: 0,
            step_v: 0,
            previous: None,
            buffer: Vec::with_capacity(BUFFER),
        };
        let expand_u = (extent.x * self.one_over_row).ceil();
        let expand_v = (extent.z * self.one_over_column).ceil();
        ov.offset_u = rsf_cast::f32_i32(expand_u) + 1;
        ov.offset_v = rsf_cast::f32_i32(expand_v) + 1;

        let (nb_ui, nb_vi) = (rows as i32, columns as i32);
        let clamp_eps = 1e-7f32;
        let nb_ucells = (nb_ui - 1) as f32 * (1.0 - clamp_eps);
        let nb_vcells = (nb_vi - 1) as f32 * (1.0 - clamp_eps);
        let uu0 = near.x * self.one_over_row;
        let u0 = px_min(px_max(uu0, 1e-7 - expand_u), nb_ucells + expand_u);
        let uv0 = near.z * self.one_over_column;
        let v0 = px_min(px_max(uv0, 1e-7 - expand_v), nb_vcells + expand_v);
        let uu1 = far.x * self.one_over_row;
        let uv1 = far.z * self.one_over_column;
        let (mut du, mut dv) = (uu1 - uu0, uv1 - uv0);
        let step_uif = if du >= 0.0 { 1.0f32 } else { -1.0 };
        let step_vif = if dv >= 0.0 { 1.0f32 } else { -1.0 };
        let (step_ui, step_vi) = (step_uif as i32, step_vif as i32); // as-ok: ±1
        if du.abs() < 1e-10 {
            du = step_uif * 1e-10;
        }
        if dv.abs() < 1e-10 {
            dv = step_vif * 1e-10;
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
        let t_end = 1.0f32 + 1e-4;
        loop {
            let t_min = px_min(tu, tv);
            if !ov.visit(ui, vi, step_ui, step_vi) {
                return;
            }
            if tu < tv {
                ui += step_ui;
                let next = (ui + step_ui) as f32;
                if next < 0.0 - expand_u || next >= nb_ui as f32 + expand_u {
                    break;
                }
                tu += step_tu;
            } else {
                vi += step_vi;
                let next = (vi + step_vi) as f32;
                if next < 0.0 - expand_v || next >= nb_vi as f32 + expand_v {
                    break;
                }
                tv += step_tv;
            }
            if t_min >= t_end {
                break;
            }
        }
    }
}
