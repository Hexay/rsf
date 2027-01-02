//! `CollateTrainTracks`: the map's tracks cut where others branch off and linked end to end. Vanilla walks them in
//! Unity's object order, ours in the map's: it shows only where two links leave at the same angle.

use rsf_physics::{Vec3, v3};

use crate::math::mathf;
use crate::math::unity::transform::{Local, transform_point};
use crate::math::unity::{angle_v, rotate, scale_v, signed_angle_v, sqr_magnitude, sub_v};
use crate::truth::trains::Spline;

/// `ConnectedTrackInfo`
#[derive(Debug, Clone, PartialEq)]
pub struct Joint {
    pub track: usize,
    pub reverse: bool,
    pub angle: f32,
}

/// A `TrainTrackSpline` with what joining reads; `spline`'s links are made from `next` and `prev` at the end.
#[derive(Debug, Clone)]
pub struct Track {
    pub spline: Spline,
    pub hierarchy: i32,
    /// Its place in `SidingSplines`; a piece cut off it has none.
    pub siding: Option<usize>,
    pub lut_interval: f32,
    pub points: Vec<Vec3>,
    pub tangents: Vec<Vec3>,
    pub next: Vec<Joint>,
    pub prev: Vec<Joint>,
}

#[derive(Clone, Copy)]
struct End {
    at: Vec3,
    tangent: Vec3,
}

impl Track {
    fn chain(&self) -> &[Local] {
        &self.spline.chain
    }

    fn end(&self, i: usize) -> End {
        End { at: transform_point(self.chain(), self.points[i]), tangent: rotate(self.spline.rotation, self.tangents[i]).mul_elem(self.spline.local_scale) }
    }

    /// Its start and its end in the world.
    fn ends(&self) -> [End; 2] {
        [self.end(0), self.end(self.points.len() - 1)]
    }

    /// From one of its points to another, in the world.
    fn leg(&self, from: usize, to: usize) -> Vec3 {
        sub_v(transform_point(self.chain(), self.points[to]), transform_point(self.chain(), self.points[from]))
    }
}

/// port: CollateTrainTracks.NodesConnect
#[crate::probe::hit]
fn connect(ours: End, theirs: End) -> bool {
    sqr_magnitude(sub_v(ours.at, theirs.at)) < 0.010000001 && angle_v(ours.tangent, theirs.tangent) < 10.0
}

fn turned(e: End) -> End {
    End { tangent: scale_v(e.tangent, -1.0), ..e }
}

/// port: CollateTrainTracks.Process (the splits)
///
/// A track with its own curve is cut at each inner point where another one starts or ends; the pieces cut off follow
/// the tracks.
#[crate::probe::hit]
pub fn split(tracks: &mut Vec<Track>) {
    let ends: Vec<[End; 2]> = tracks.iter().map(Track::ends).collect();
    let mut pieces = Vec::new();
    for (ours, track) in tracks.iter_mut().enumerate().filter(|(_, t)| t.spline.data_index < 0 && t.points.len() > 3) {
        let mut node = track.points.len() - 2;
        while node >= 1 {
            let here = End { at: track.points[node], tangent: track.tangents[node] };
            let meets = |e: &End| connect(here, *e) || connect(here, turned(*e));
            if ends.iter().enumerate().any(|(theirs, e)| theirs != ours && e.iter().any(meets)) {
                let rest = Track { points: track.points[node..].to_vec(), tangents: track.tangents[node..].to_vec(), siding: None, ..track.clone() };
                track.points.truncate(node + 1);
                track.tangents.truncate(node + 1);
                pieces.push(rest);
                // vanilla steps past the next point too
                node -= 1;
            }
            node = node.saturating_sub(1);
        }
    }
    tracks.extend(pieces);
}

/// port: TrainTrackSpline.GetInitialVector
#[crate::probe::hit]
fn initial_vector(track: &Track, next: bool, reverse: bool) -> Vec3 {
    let last = track.points.len() - 1;
    match (next, reverse) {
        (true, true) => track.leg(last, last - 1),
        (true, false) => track.leg(0, 1),
        (false, true) => track.leg(1, 0),
        (false, false) => track.leg(last - 1, last),
    }
}

/// port: TrainTrackSpline.AddTrackConnection
#[crate::probe::hit]
fn add_connection(tracks: &mut [Track], ours: usize, theirs: usize, next: bool, reverse: bool) {
    let track = &tracks[ours];
    let links = if next { &track.next } else { &track.prev };
    if links.iter().any(|l| l.track == theirs) {
        return;
    }
    let last = track.points.len() - 1;
    let from = if next { track.leg(last - 1, last) } else { track.leg(0, 1) };
    let angle = signed_angle_v(from, initial_vector(&tracks[theirs], next, reverse), v3(0.0, 1.0, 0.0));
    let at = links.iter().position(|l| l.angle > angle).unwrap_or(links.len());
    let mut links = links.clone();
    links.insert(at, Joint { track: theirs, reverse, angle });
    let straightest = straightest(tracks, &links);
    let track = &mut tracks[ours];
    if next {
        (track.next, track.spline.straightest_next) = (links, straightest);
    } else {
        (track.prev, track.spline.straightest_prev) = (links, straightest);
    }
}

/// The link turning least among those of the lowest hierarchy, the first of equals.
fn straightest(tracks: &[Track], links: &[Joint]) -> usize {
    let lowest = links.iter().map(|l| tracks[l.track].hierarchy).min();
    let (mut best, mut least) = (0, f32::MAX);
    for (i, l) in links.iter().enumerate().filter(|(_, l)| Some(tracks[l.track].hierarchy) == lowest) {
        let turn = mathf::abs(l.angle);
        if turn < least {
            (best, least) = (i, turn);
        }
    }
    best
}

/// port: CollateTrainTracks.Process (the links)
#[crate::probe::hit]
pub fn link(tracks: &mut [Track]) {
    let ends: Vec<[End; 2]> = tracks.iter().map(Track::ends).collect();
    for (ours, &[start, end]) in ends.iter().enumerate() {
        if connect(start, end) {
            add_connection(tracks, ours, ours, true, false);
            add_connection(tracks, ours, ours, false, false);
            continue;
        }
        for (theirs, [their_start, their_end]) in ends.iter().enumerate().filter(|(i, _)| *i != ours) {
            for (our_end, their_first) in [(true, true), (true, false), (false, true), (false, false)] {
                let here = if our_end { end } else { start };
                let there = if their_first { *their_start } else { *their_end };
                let reverse = our_end != their_first;
                if connect(here, if reverse { turned(there) } else { there }) {
                    add_connection(tracks, ours, theirs, our_end, reverse);
                    add_connection(tracks, theirs, ours, !their_first, reverse);
                    break;
                }
            }
        }
    }
}
