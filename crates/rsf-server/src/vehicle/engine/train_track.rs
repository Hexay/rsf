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

/// port: WorldSpline.GetPointAndTangentCubicHermiteWorld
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
        hi = (at + 10.0 - 1.0).min(d.lut.len() as f32).ceil() as usize;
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
fn is_forward(t: &TrainTracks, s: usize, asker_forward: Vec3, at: f32) -> bool {
    let sp = &t.splines[s];
    let tan = point_and_tangent(&t.datas[sp.data], at).1;
    let w = u::rotate(sp.rotation, tan).mul_elem(sp.local_scale);
    u::dot_v(asker_forward, w) >= 0.0
}

/// port: TrainTrackSpline.MoveAlongSpline(prevSplineDist, askerForward, distMoved) with the
/// default track selection and no preferred alternatives (a spawn's walk).
#[crate::probe::hit]
pub fn move_along(t: &TrainTracks, s: usize, prev_dist: f32, asker_forward: Vec3, moved: f32) -> Moved {
    let fwd = is_forward(t, s, asker_forward, prev_dist);
    walk(t, s, prev_dist, moved, fwd)
}

fn walk(t: &TrainTracks, s: usize, from: f32, max_move: f32, fwd: bool) -> Moved {
    let length = t.datas[t.splines[s].data].length;
    let dist = if fwd { from + max_move } else { from - max_move };
    let sp = &t.splines[s];
    if dist < 0.0 {
        let Some(l) = select(&sp.prev, sp.straightest_prev) else { return Moved { spline: s, dist: 0.0, at_end_of_line: true } };
        let rest = if fwd { dist } else { -dist };
        let len = t.datas[t.splines[l.track].data].length;
        return if l.reverse { walk(t, l.track, 0.0, rest, !fwd) } else { walk(t, l.track, len, rest, fwd) };
    }
    if dist > length {
        let Some(l) = select(&sp.next, sp.straightest_next) else { return Moved { spline: s, dist: length, at_end_of_line: true } };
        let rest = if fwd { dist - length } else { -(dist - length) };
        let len = t.datas[t.splines[l.track].data].length;
        return if l.reverse { walk(t, l.track, len, rest, !fwd) } else { walk(t, l.track, 0.0, rest, fwd) };
    }
    Moved { spline: s, dist, at_end_of_line: false }
}

/// port: TrainTrackSpline.GetTrackSelection under `TrackSelection.Default`: the only option,
/// else the straightest.
#[crate::probe::hit]
fn select(options: &[Link], straightest: usize) -> Option<Link> {
    match options.len() {
        0 => None,
        1 => Some(options[0]),
        _ => options.get(straightest).copied(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::truth::trains::{Link, Spline};

    /// A straight 10 m spline along +z, LUT points every 0.5 m.
    fn straight() -> SplineData {
        let mut lut = vec![Vec::new(); 11];
        for k in 0..=20 {
            let d = k as f32 * 0.5;
            lut[d.floor() as usize].push((d, v3(0.0, 0.0, d)));
        }
        SplineData { length: 10.0, start: Vec3::ZERO, end: v3(0.0, 0.0, 10.0), start_tangent: v3(0.0, 0.0, 1.0), end_tangent: v3(0.0, 0.0, 1.0), lut }
    }

    fn track(next: Vec<Link>, prev: Vec<Link>) -> Spline {
        let chain = vec![transform::local(Vec3::ZERO, rsf_physics::Quat::IDENTITY)];
        Spline { path: String::new(), data: 0, chain, rotation: rsf_physics::Quat::IDENTITY, local_scale: Vec3::ONE, next, prev, straightest_next: 0, straightest_prev: 0 }
    }

    #[test]
    fn lut_lerps_between_points() {
        let (p, t) = point_and_tangent(&straight(), 3.25);
        assert_eq!((p.z, t.z), (3.25, 1.0));
        assert_eq!(point_and_tangent(&straight(), 12.0).0.z, 10.0);
    }

    #[test]
    fn walk_crosses_a_reversed_connection() {
        let a = track(vec![Link { track: 1, reverse: true }], vec![]);
        let b = track(vec![Link { track: 0, reverse: true }], vec![]);
        let t = TrainTracks { splines: vec![a, b], datas: vec![straight()], cars: Default::default() };
        let m = move_along(&t, 0, 8.0, v3(0.0, 0.0, 1.0), 3.0);
        assert_eq!((m.spline, m.dist, m.at_end_of_line), (1, 9.0, false));
        let back = move_along(&t, 0, 2.0, v3(0.0, 0.0, 1.0), -3.0);
        assert!(back.at_end_of_line && back.dist == 0.0);
        assert_eq!(find_track_near(&t, v3(0.2, 0.0, 4.0), 15.0).map(|f| f.1), Some(4.0));
    }
}
