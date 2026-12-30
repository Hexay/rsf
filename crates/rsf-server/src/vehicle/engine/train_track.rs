//! `TrainTrackSpline` / `WorldSplineData` geometry over truth trains.json: LUT lookups, the
//! nearest spline point, the spline walk across connections (`MoveAlongSpline`).

use rsf_physics::math::unity::rotate_native;
use rsf_physics::{Vec3, v3};
use rsf_vehicle::math::{inverse_lerp, lerp};

use crate::math::mathf::floor_to_int;
use crate::math::unity::{self as u, transform};
use crate::truth::trains::{Link, Spline, SplineData, TrainTracks};

/// port: WorldSplineData.GetPointAndTangentCubicHermite — a lerp between the LUT points around
/// `distance` (local space).
#[crate::probe::hit]
pub fn point_and_tangent(d: &SplineData, distance: f32) -> (Vec3, Vec3) {
    if distance <= 0.0 {
        return (d.start, d.start_tangent);
    }
    if distance >= d.length {
        return (d.end, d.end_tangent);
    }
    let mut num = floor_to_int(distance);
    if d.lut.len() as i32 <= num {
        return (d.end, d.end_tangent);
    }
    let mut j: i32 = -1;
    while j < 0 && num as f32 > 0.0 {
        for (i, p) in d.lut[num as usize].iter().enumerate() {
            if p.0 > distance {
                break;
            }
            j = i as i32;
        }
        if j < 0 {
            num -= 1;
        }
    }
    let (a, va) = if j < 0 { (0.0, d.start) } else { d.lut[num as usize][j as usize] };
    j = -1;
    while j < 0 && (num as usize) < d.lut.len() {
        if let Some(i) = d.lut[num as usize].iter().position(|p| p.0 > distance) {
            j = i as i32;
        } else {
            num += 1;
        }
    }
    let (b, vb) = if j < 0 { (d.length, d.end) } else { d.lut[num as usize][j as usize] };
    let t = inverse_lerp(a, b, distance);
    let tangent = u::normalized_v(vb - va);
    (v3(lerp(va.x, vb.x, t), lerp(va.y, vb.y, t), lerp(va.z, vb.z, t)), tangent)
}

/// `Transform.TransformVector` on the chain's last node.
fn transform_vector(s: &Spline, v: Vec3) -> Vec3 {
    s.chain.iter().rev().fold(v, |v, n| rotate_native(n.rotation, v.mul_elem(n.scale)))
}

/// port: WorldSpline.GetPointAndTangentCubicHermiteWorld(float,Vector3)
#[crate::probe::hit]
pub fn point_and_tangent_world(t: &TrainTracks, s: usize, distance: f32) -> (Vec3, Vec3) {
    let sp = &t.splines[s];
    let (p, tan) = point_and_tangent(&t.datas[sp.data], distance);
    (transform::transform_point(&sp.chain, p), transform_vector(sp, tan))
}

/// port: TrainTrackSpline.GetPositionAndTangent — the tangent flipped to face `asker_forward`.
#[crate::probe::hit]
pub fn position_and_tangent(t: &TrainTracks, s: usize, distance: f32, asker_forward: Vec3) -> (Vec3, Vec3) {
    let (p, tan) = point_and_tangent_world(t, s, distance);
    (p, if u::dot_v(asker_forward, tan) < 0.0 { -tan } else { tan })
}

/// port: TrainTrackSpline.GetDistance — world distance to the spline and the spline distance of
/// the nearest LUT point (a 10 m coarse pass on splines over 40 m).
#[crate::probe::hit]
pub fn distance_to(t: &TrainTracks, s: usize, position: Vec3, max_error: f32) -> (f32, f32) {
    let sp = &t.splines[s];
    let d = &t.datas[sp.data];
    let max = max_error * max_error;
    let local = transform::inverse_transform_point(&sp.chain, position);
    let (mut best, mut at) = (f32::MAX, 0.0f32);
    let (mut lo, mut hi) = (0usize, d.lut.len());
    if d.length > 40.0 {
        let mut i = 0i32;
        while (i as f32) < d.length + 10.0 {
            let m = u::sqr_magnitude(point_and_tangent(d, i as f32).0 - local);
            if m < best {
                (best, at) = (m, i as f32);
            }
            i += 10;
        }
        lo = floor_to_int((at - 10.0 + 1.0).max(0.0)) as usize;
        hi = crate::math::mathf::ceil_to_int((at + 10.0 - 1.0).min(d.lut.len() as f32)) as usize;
    }
    'entries: for entry in d.lut.iter().take(hi).skip(lo) {
        for &(dist, pos) in entry {
            let m = u::sqr_magnitude(pos - local);
            if m < best {
                (best, at) = (m, dist);
                if m < max {
                    continue 'entries;
                }
            }
        }
    }
    ((best as f64).sqrt() as f32, at)
}

/// port: TrainTrackSpline.TryFindTrackNear — the spline nearest `pos` (`GetDistance`, 1 m error)
/// within `max_dist`. Gotcha: vanilla's candidates are the splines owning a Terrain-layer collider
/// in the sphere; ours takes every spline, so a tie goes to the lowest truth index.
#[crate::probe::hit]
pub fn find_track_near(t: &TrainTracks, pos: Vec3, max_dist: f32) -> Option<(usize, f32)> {
    let mut best: Option<(usize, f32, f32)> = None;
    for s in 0..t.splines.len() {
        let (d, at) = distance_to(t, s, pos, 1.0);
        if d <= max_dist && best.is_none_or(|b| d < b.1) {
            best = Some((s, d, at));
        }
    }
    best.map(|b| (b.0, b.2))
}

/// `MoveResult`: where the walk ended.
#[derive(Debug, Clone, Copy)]
pub struct Moved {
    pub spline: usize,
    pub dist: f32,
    pub at_end_of_line: bool,
}

/// port: TrainTrackSpline.IsForward
#[crate::probe::hit]
pub fn is_forward(t: &TrainTracks, s: usize, asker_forward: Vec3, at: f32) -> bool {
    let sp = &t.splines[s];
    let tan = point_and_tangent(&t.datas[sp.data], at).1;
    let w = u::rotate(sp.rotation, tan).mul_elem(sp.local_scale);
    u::dot_v(asker_forward, w) >= 0.0
}

/// `TrackRequest`: `selection` is the driver's (Default 0, Left 1, Right 2), the alternatives win over it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Request {
    pub selection: i32,
    pub alt_a: Option<usize>,
    pub alt_b: Option<usize>,
}

/// port: TrainTrackSpline.MoveAlongSpline(float,Vector3,float,TrackRequest,SplineAction)
#[crate::probe::hit]
pub fn move_along(t: &TrainTracks, s: usize, prev_dist: f32, asker_forward: Vec3, moved: f32, req: Request) -> Moved {
    let fwd = is_forward(t, s, asker_forward, prev_dist);
    move_along_request(t, s, prev_dist, moved, fwd, 0.0, &mut Walk { req, on: &mut |_| {} })
}

struct Walk<'a> {
    req: Request,
    on: &'a mut dyn FnMut(&mut SplineStep),
}

/// `MoveResult` as a `MoveRequest.onSpline` sees it on one spline: the request's start, the
/// projected end (the callback may pull it in), `totalDistMoved` before this spline.
#[derive(Debug, Clone, Copy)]
pub struct SplineStep {
    pub spline: usize,
    pub from: f32,
    pub to: f32,
    pub total: f32,
    pub length: f32,
}

/// [`move_along`] with `MoveAlongSpline`'s `onSpline` callback, run on each spline walked.
pub fn move_along_with(t: &TrainTracks, s: usize, prev_dist: f32, asker_forward: Vec3, moved: f32, on: &mut dyn FnMut(&mut SplineStep)) -> Moved {
    let fwd = is_forward(t, s, asker_forward, prev_dist);
    move_along_request(t, s, prev_dist, moved, fwd, 0.0, &mut Walk { req: Request::default(), on })
}

/// port: TrainTrackSpline.MoveAlongSpline(MoveRequest,Boolean,Single) — the request starts at
/// `from`; `onSpline` sees the projected end (and may pull it in) before the spline is left.
#[crate::probe::hit]
fn move_along_request(t: &TrainTracks, s: usize, from: f32, max_move: f32, fwd: bool, total: f32, walk: &mut Walk) -> Moved {
    let length = t.datas[t.splines[s].data].length;
    let mut step = SplineStep { spline: s, from, to: if fwd { from + max_move } else { from - max_move }, total, length };
    (walk.on)(&mut step);
    if step.to < 0.0 {
        step.total += from;
        return move_to_prev(t, s, &step, fwd, walk);
    }
    if step.to > length {
        step.total += length - from;
        return move_to_next(t, s, &step, fwd, walk);
    }
    Moved { spline: s, dist: step.to, at_end_of_line: false }
}

/// port: TrainTrackSpline.MoveToNextSpline — the rest of the move on the selected next track.
#[crate::probe::hit]
fn move_to_next(t: &TrainTracks, s: usize, step: &SplineStep, fwd: bool, walk: &mut Walk) -> Moved {
    let sp = &t.splines[s];
    let Some(l) = select(&sp.next, sp.straightest_next, true, fwd, walk.req) else { return Moved { spline: s, dist: step.length, at_end_of_line: true } };
    let rest = if fwd { step.to - step.length } else { 0.0 - (step.to - step.length) };
    let len = t.datas[t.splines[l.track].data].length;
    if l.reverse { move_along_request(t, l.track, len, rest, !fwd, step.total, walk) } else { move_along_request(t, l.track, 0.0, rest, fwd, step.total, walk) }
}

/// port: TrainTrackSpline.MoveToPrevSpline — the rest of the move on the selected previous track.
#[crate::probe::hit]
fn move_to_prev(t: &TrainTracks, s: usize, step: &SplineStep, fwd: bool, walk: &mut Walk) -> Moved {
    let sp = &t.splines[s];
    let Some(l) = select(&sp.prev, sp.straightest_prev, false, fwd, walk.req) else { return Moved { spline: s, dist: 0.0, at_end_of_line: true } };
    let rest = if fwd { step.to } else { 0.0 - step.to };
    let len = t.datas[t.splines[l.track].data].length;
    if l.reverse { move_along_request(t, l.track, 0.0, rest, !fwd, step.total, walk) } else { move_along_request(t, l.track, len, rest, fwd, step.total, walk) }
}

/// port: TrainTrackSpline.GetTrackSelection — `None` without an option.
#[crate::probe::hit]
fn select(options: &[Link], straightest: usize, next: bool, train_forward: bool, req: Request) -> Option<Link> {
    if options.len() < 2 {
        return options.first().copied();
    }
    if let Some(l) = options.iter().find(|l| [req.alt_a, req.alt_b].contains(&Some(l.track))) {
        return Some(*l);
    }
    let flipped = next ^ train_forward;
    match (req.selection, flipped) {
        (1, false) | (2, true) => options.first().copied(),
        (1, true) | (2, false) => options.last().copied(),
        _ => options.get(straightest).copied(),
    }
}
