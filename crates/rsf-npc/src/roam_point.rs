//! `HumanPathFinder.GetBestRoamPoint`: the owner's information zone's move points scored by
//! heading, height, distance, use and (when clamped) closeness to the roam anchor.

use rsf_ai::math::{distance, dot, inverse_lerp, V3};

use crate::math::direction_2d;
use crate::zone::{Zone, ZoneHost};

const SITE: &str = "HumanPathFinder.GetBestRoamPoint";

/// `GetBestRoamPoint`'s inputs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RoamQuery {
    pub anchor: V3,
    pub current: V3,
    pub direction: V3,
    /// `anchorClampDistance`; −1 = unclamped.
    pub clamp_distance: f32,
    pub lookup_max_range: f32,
}

/// port: HumanPathFinder.GetBestRoamPoint(AIInformationZone,Vector3,Vector3,Vector3,float,float)
/// `zone` = `VirtualInfoZone ?? GetInformationZone(currentPos)` (the public overload's pick).
pub fn best_roam_point(zone: Option<&mut Zone>, h: &mut dyn ZoneHost, q: RoamQuery) -> Option<u64> {
    let z = zone?;
    let clamped = q.clamp_distance > -1.0;
    let ocean = h.ocean_level();
    let use_grid = h.use_grid();
    let (grid, count) = match z.grid.as_mut().filter(|_| use_grid) {
        Some(g) => (true, g.move_points_in_range(q.anchor, q.lookup_max_range)),
        None => (false, z.moves.len()),
    };
    let (mut best, mut num) = (None, f32::NEG_INFINITY);
    for i in 0..count {
        let k = if grid { z.grid.as_ref()?.move_results[i]? } else { i };
        let p = z.moves[k];
        if !p.active {
            continue;
        }
        let dy = (q.current[1] - p.pos[1]).abs();
        let under = q.current[1] < ocean;
        if !under && (p.pos[1] < ocean || dy > 5.0) {
            continue;
        }
        let acc = |s: f32, x: f64| (f64::from(s) + x) as f32;
        let heading = dot(q.direction, direction_2d(p.pos, q.current));
        let mut s = acc(0.0, f64::from(inverse_lerp(-1.0, 1.0, heading)) * 100.0);
        if h.point_user(p.id).is_none() {
            s += 1000.0;
        }
        s = acc(s, (1.0 - f64::from(inverse_lerp(1.0, 10.0, dy))) * 100.0);
        let d = distance(q.current, p.pos);
        if d <= 1.0 {
            s -= 3000.0;
        }
        if clamped {
            let da = distance(q.anchor, p.pos);
            if da <= q.clamp_distance {
                s += 1000.0;
                let near = 1.0 - f64::from(inverse_lerp(0.0, q.clamp_distance, da));
                s = acc(s, near * 200.0 * f64::from(h.range(SITE, 0.8, 1.0)));
            }
        } else if d > 3.0 {
            s = acc(s, f64::from(inverse_lerp(3.0, q.lookup_max_range, d)) * 50.0);
        }
        if s > num {
            best = Some(p.id);
            num = s;
        }
    }
    best
}
