//! `AIInformationZone`'s point pickers over its move/cover points (and grid when it has one):
//! GetBestMovePointNear, GetBestCoverPoint. Who uses a point, LOS and the ocean level are the
//! engine's ([`ZoneHost`]).

use rsf_ai::math::{add, distance, dot, inverse_lerp, normalized, sub, V3};

use crate::draws::Draws;
use crate::zone_grid::{Grid, MAX_POINTS};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MovePoint {
    /// Host handle (`AIPoint`).
    pub id: u64,
    pub pos: V3,
    /// `transform.parent.gameObject.activeSelf`.
    pub active: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CoverPoint {
    pub id: u64,
    pub pos: V3,
    /// `transform.forward`.
    pub forward: V3,
    pub cover_dot: f32,
}

/// One zone: `movePointArray` / `coverPointArray` in registration order, its grid if any.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Zone {
    pub moves: Vec<MovePoint>,
    pub covers: Vec<CoverPoint>,
    pub grid: Option<Grid>,
}

pub trait ZoneHost: Draws {
    /// `transform.position`; None = null / destroyed.
    fn position(&mut self, id: u64) -> Option<V3>;
    /// `AIPoint.currentUser`.
    fn point_user(&mut self, point: u64) -> Option<u64>;
    fn is_player(&mut self, id: u64) -> bool;
    fn is_human_npc(&mut self, id: u64) -> bool;
    /// `HumanNPC.CanSeeTarget(target, fromOffset)`.
    fn can_see_target(&mut self, npc: u64, target: u64, from_offset: V3) -> bool {
        crate::human::can_see_target(self, npc, target, from_offset)
    }
    /// `HumanNPC.AdditionalLosBlockingLayer`.
    fn additional_los_blocking_layer(&mut self, _npc: u64) -> i32 {
        unimplemented!("AdditionalLosBlockingLayer: not wired")
    }
    /// `BasePlayer.IsPlayerVisibleToUs(player, fromOffset, mask)` asked by `npc`.
    fn is_player_visible_to_us(&mut self, _npc: u64, _player: u64, _from_offset: V3, _mask: i32) -> bool {
        unimplemented!("IsPlayerVisibleToUs: not wired")
    }
    /// `Physics.Raycast(origin, dir, out hit, maxDistance, mask)`: `hit.point`.
    fn raycast(&mut self, _origin: V3, _dir: V3, _max_distance: f32, _mask: i32) -> Option<V3> {
        unimplemented!("Physics.Raycast: not wired")
    }
    /// `transform.position = pos` of an AIPoint.
    fn set_point_position(&mut self, _point: u64, _pos: V3) {
        unimplemented!("AIPoint position: not wired")
    }
    /// `transform.localPosition = (local.x, y, local.z)` of an AIPoint; its new world position.
    fn set_point_local_y(&mut self, _point: u64, _y: f32) -> V3 {
        unimplemented!("AIPoint localPosition: not wired")
    }
    /// `Physics.Linecast(a, b, mask, QueryTriggerInteraction.Ignore)`.
    fn linecast(&mut self, a: V3, b: V3, mask: i32) -> bool;
    /// `WaterSystem.OceanLevel`.
    fn ocean_level(&mut self) -> f32;
    /// `ConVar.AI.usegrid`.
    fn use_grid(&mut self) -> bool;
    /// `AIInformationZone.UseSimpleLOSCheck`.
    fn use_simple_los_check(&mut self) -> bool {
        false
    }
}

const RANDOM: &str = "AIInformationZone.GetBestMovePointNear";
/// `GetBestMovePointNear`'s Linecast mask.
const LOS_MASK: i32 = 1218519297;

/// `AIPoint.CanBeUsedBy`.
fn can_be_used_by(user: Option<u64>, by: Option<u64>) -> bool {
    (by.is_some() && user == by) || user.is_none()
}

/// What a range query hands back: the array it returned and how many leading slots count.
struct InRange {
    grid: bool,
    count: usize,
}

impl Zone {
    /// port: AIInformationZone.GetMovePointsInRange
    fn moves_in_range(&mut self, use_grid: bool, p: V3, max_range: f32) -> InRange {
        match self.grid.as_mut().filter(|_| use_grid) {
            Some(g) => InRange { grid: true, count: g.move_points_in_range(p, max_range) },
            None => InRange { grid: false, count: self.moves.len() },
        }
    }

    /// port: AIInformationZone.GetCoverPointsInRange
    fn covers_in_range(&mut self, use_grid: bool, p: V3, max_range: f32) -> InRange {
        match self.grid.as_mut().filter(|_| use_grid) {
            Some(g) => InRange { grid: true, count: g.cover_points_in_range(p, max_range) },
            None => InRange { grid: false, count: self.covers.len() },
        }
    }

    fn move_slot(&self, r: &InRange, i: usize) -> Option<usize> {
        if r.grid { self.grid.as_ref().and_then(|g| g.move_results.get(i).copied().flatten()) } else { (i < self.moves.len()).then_some(i) }
    }

    fn cover_slot(&self, r: &InRange, i: usize) -> Option<usize> {
        if r.grid { self.grid.as_ref().and_then(|g| g.cover_results.get(i).copied().flatten()) } else { (i < self.covers.len()).then_some(i) }
    }
}

/// `GetBestMovePointNear`'s flags and ranges.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct MoveQuery {
    pub min_range: f32,
    pub max_range: f32,
    pub check_los: bool,
    pub for_object: Option<u64>,
    pub return_closest: bool,
    pub return_random: bool,
}

/// port: AIInformationZone.GetBestMovePointNear
/// Vanilla bug kept: `returnRandom` indexes the whole returned array (the grid's 2048-slot
/// buffer), so it can hand back a stale point from an earlier query, or none.
pub fn best_move_point_near(z: &mut Zone, h: &mut dyn ZoneHost, target: Option<u64>, from: Option<u64>, q: MoveQuery) -> Option<u64> {
    let (target, from) = (target?, from?);
    let (tpos, fpos) = (h.position(target)?, h.position(from)?);
    let ocean = h.ocean_level();
    let r = z.moves_in_range(h.use_grid(), tpos, q.max_range);
    if r.count == 0 {
        return None;
    }
    let (mut best, mut closest) = (None, None);
    let (mut num, mut num2) = (-1.0f32, f32::INFINITY);
    for i in 0..r.count {
        let p = z.moves[z.move_slot(&r, i)?];
        if !p.active || (fpos[1] >= ocean && p.pos[1] < ocean) {
            continue;
        }
        let d = distance(tpos, p.pos);
        if d < num2 {
            closest = Some(p.id);
            num2 = d;
        }
        if d > q.max_range {
            continue;
        }
        let used = if can_be_used_by(h.point_user(p.id), q.for_object) { 100.0f32 } else { 0.0 };
        let score = (f64::from(used) + (1.0 - f64::from(inverse_lerp(q.min_range, q.max_range, d))) * 100.0) as f32;
        if score < num {
            continue;
        }
        if q.check_los {
            let seen = if !h.use_simple_los_check() && h.is_player(target) && h.is_human_npc(from) {
                h.can_see_target(from, target, sub(p.pos, fpos))
            } else {
                !h.linecast(add(tpos, [0.0, 1.0, 0.0]), add(p.pos, [0.0, 1.0, 0.0]), LOS_MASK)
            };
            if !seen {
                continue;
            }
        }
        if score > num {
            best = Some(p.id);
            num = score;
        }
    }
    if best.is_none() && q.return_random {
        let len = if r.grid { MAX_POINTS } else { z.moves.len() };
        let i = h.range_int(RANDOM, 0, len as i32) as usize;
        return z.move_slot(&r, i).map(|k| z.moves[k].id);
    }
    if best.is_none() && q.return_closest {
        return closest;
    }
    best
}

/// `GetBestCoverPoint`'s ranges and reuse rule.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CoverQuery {
    pub min_range: f32,
    pub max_range: f32,
    pub for_object: Option<u64>,
    pub allow_object_to_reuse: bool,
}

/// port: AIInformationZone.GetBestCoverPoint
/// Always straight-line distance: `distancesToCover` is never filled (ProcessDistancesAttempt
/// returns before computing), so `GetClosestRaw(onlyIncludeWithCover)` is null.
pub fn best_cover_point(z: &mut Zone, h: &mut dyn ZoneHost, cur: V3, hide: V3, q: CoverQuery) -> Option<u64> {
    let r = z.covers_in_range(h.use_grid(), cur, q.max_range);
    if r.count == 0 {
        return None;
    }
    let (mut best, mut num) = (None, 0.0f32);
    for i in 0..r.count {
        let c = z.covers[z.cover_slot(&r, i)?];
        let n = normalized(sub(hide, c.pos));
        let facing = dot(c.forward, n);
        if f64::from(facing) < 1.0 - f64::from(c.cover_dot) {
            continue;
        }
        let d = distance(cur, c.pos);
        let mut s = 0.0f32;
        let user = h.point_user(c.id);
        if user.is_some() {
            let mine = q.for_object.is_some() && user == q.for_object;
            if !(q.allow_object_to_reuse && mine) {
                s -= 1000.0;
            }
        }
        let acc = |s: f32, x: f64| (f64::from(s) + x) as f32;
        if q.min_range > 0.0 {
            s = acc(s, -(1.0 - f64::from(inverse_lerp(0.0, q.min_range, d))) * 100.0);
        }
        let dy = (c.pos[1] - cur[1]).abs();
        s = acc(s, (1.0 - f64::from(inverse_lerp(1.0, 5.0, dy))) * 500.0);
        s = acc(s, f64::from(inverse_lerp(1.0 - c.cover_dot, 1.0, facing)) * 50.0);
        s = acc(s, (1.0 - f64::from(inverse_lerp(2.0, q.max_range, d))) * 100.0);
        let near = 1.0 - inverse_lerp(4.0, 10.0, distance(cur, hide));
        let toward = dot(normalized(sub(c.pos, cur)), n);
        s = acc(s, -(f64::from(inverse_lerp(-1.0, 0.25, toward)) * 50.0 * f64::from(near)));
        if s > num {
            best = Some(c.id);
            num = s;
        }
    }
    best
}
