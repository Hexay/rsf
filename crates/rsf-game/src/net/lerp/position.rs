//! Port of vanilla's `PositionLerp` + `Rust.Interpolation.Interpolator<TransformSnapshot>`
//! (shared code: the server decompile has both). Snapshots are stamped on the client clock
//! through a shared server→client time offset; each frame the pose is read `delay` behind it,
//! smoothed over `smoothing`, extrapolated at most `extrapolation` past the last snapshot.

use bevy::prelude::*;

/// `ILerpInfo` defaults for a non-admin client (docs/archive/il2cpp/interpolation.md); inertia is 0.
pub const DELAY: f32 = 0.1;
pub const SMOOTHING: f32 = 0.1;
pub const EXTRAPOLATION: f32 = 1.0;
/// `PositionLerp.TimeOffsetInterval / 4`: snapshots per time-offset window.
const OFFSET_WINDOW: u32 = 4;
/// `PositionLerp.Interpolator` capacity hint and `DoCycle`'s idle-disable threshold (s).
const CAPACITY: usize = 32;
const IDLE_SECONDS: f32 = 10.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Snap {
    pub time: f32,
    pub pos: Vec3,
    pub rot: Quat,
}

impl Snap {
    fn lerp(a: &Snap, b: &Snap, t: f32, time: f32) -> Snap {
        Snap { time, pos: a.pos + (b.pos - a.pos) * t, rot: slerp_unclamped(a.rot, b.rot, t) }
    }
}

/// Unity `Quaternion.SlerpUnclamped`: the shorter arc, `t` outside 0..1 allowed.
fn slerp_unclamped(a: Quat, b: Quat, t: f32) -> Quat {
    let b = if a.dot(b) < 0.0 { -b } else { b };
    let d = a.dot(b).clamp(-1.0, 1.0);
    if d > 0.9995 {
        return (a + (b - a) * t).normalize();
    }
    let theta = d.acos();
    let s = theta.sin();
    (a * (((1.0 - t) * theta).sin() / s) + b * ((t * theta).sin() / s)).normalize()
}

/// `PositionLerp.TimeOffset`: static, so every lerp stamps snapshots with the same offset.
#[derive(Resource, Debug, Default, Clone, Copy)]
pub struct LerpClock {
    pub offset: f32,
}

/// The per-class `GetInterpolationDelay(Position)` and `GetExtrapolationTime` (s).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LerpParams {
    pub delay: f32,
    pub extrapolation: f32,
}

impl Default for LerpParams {
    fn default() -> Self {
        Self { delay: DELAY, extrapolation: EXTRAPOLATION }
    }
}

#[derive(Component, Debug, Clone)]
pub struct PositionLerp {
    list: Vec<Snap>,
    last: Option<Snap>,
    offsets: [f32; 4],
    offset_count: u32,
    last_client: f32,
    extrapolated: f32,
    pub params: LerpParams,
    pub enabled: bool,
}

/// `Interpolator.Query`'s result: the smoothing window's ends and the pose to show.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Segment {
    pub prev: Snap,
    pub next: Snap,
    pub tick: Snap,
}

impl PositionLerp {
    pub fn new(params: LerpParams) -> Self {
        Self {
            list: Vec::with_capacity(CAPACITY),
            last: None,
            offsets: [f32::MAX; 4],
            offset_count: 0,
            last_client: 0.0,
            extrapolated: 0.0,
            params,
            enabled: true,
        }
    }

    /// `SnapTo`: forget the history, hold `pose`.
    pub fn snap_to(&mut self, clock: &mut LerpClock, pose: &Transform, server_time: f32, now: f32) {
        self.list.clear();
        self.snapshot(clock, pose, server_time, now);
    }

    /// `Snapshot(pos, rot, serverTime)`.
    pub fn snapshot(&mut self, clock: &mut LerpClock, pose: &Transform, server_time: f32, now: f32) {
        let o = &mut self.offsets;
        o[0] = o[0].min(now - server_time);
        self.offset_count += 1;
        if self.offset_count >= OFFSET_WINDOW {
            *o = [f32::MAX, o[0], o[1], o[2]];
            self.offset_count = 0;
        }
        clock.offset = o.iter().copied().fold(f32::MAX, f32::min);
        let time = server_time + clock.offset;
        self.last_client = time;
        let s = Snap { time, pos: pose.translation, rot: pose.rotation };
        self.last = Some(s);
        self.list.push(s);
        let keep_after = time - (self.params.delay + SMOOTHING + 1.0);
        self.list.retain(|s| s.time >= keep_after);
    }

    /// `Interpolator.Query(time, interpolation, extrapolation, smoothing)`.
    pub fn query(&self, time: f32, interpolation: f32, extrapolation: f32, smoothing: f32) -> Option<Segment> {
        let last = self.last?;
        let Some(&first) = self.list.first() else {
            return Some(Segment { prev: last, next: last, tick: last });
        };
        let tick_time = time - interpolation - smoothing * 0.5;
        let next_time = (time - interpolation).min(last.time);
        let prev_time = next_time - smoothing;
        let (mut a0, mut a1, mut b0, mut b1) = (first, last, first, last);
        for s in &self.list {
            if s.time < prev_time {
                a0 = *s;
            } else if a1.time >= s.time {
                a1 = *s;
            }
            if s.time < next_time {
                b0 = *s;
            } else if b1.time >= s.time {
                b1 = *s;
            }
        }
        let at = |x: Snap, y: Snap, t: f32| {
            if y.time - x.time <= f32::EPSILON {
                Snap { time: t, ..y }
            } else {
                Snap::lerp(&x, &y, (t - x.time) / (y.time - x.time), t)
            }
        };
        let prev = at(a0, a1, prev_time);
        let next = at(b0, b1, next_time);
        if next.time - prev.time <= f32::EPSILON || tick_time - next.time > extrapolation {
            return Some(Segment { prev: next, next, tick: next });
        }
        let t = (tick_time - prev.time).min(next.time + extrapolation - prev.time) / (next.time - prev.time);
        Some(Segment { prev, next, tick: Snap::lerp(&prev, &next, t, tick_time) })
    }

    /// `DoCycle`: the pose to show now given the one shown (`GetNetworkPosition/Rotation`); also
    /// disables the lerp after `IDLE_SECONDS` without a snapshot (`LerpIdleDisable`).
    pub fn cycle(&mut self, shown: &Transform, now: f32, dt: f32) -> Option<(Vec3, Quat)> {
        let LerpParams { delay, extrapolation } = self.params;
        let seg = self.query(now, delay, extrapolation, SMOOTHING)?;
        let last_time = self.last.map_or(f32::MIN, |l| l.time);
        self.extrapolated = if seg.next.time >= last_time {
            (self.extrapolated + dt).min(extrapolation)
        } else {
            (self.extrapolated - dt).max(0.0)
        };
        let (mut pos, mut rot) = (seg.tick.pos, seg.tick.rot);
        if self.extrapolated > 0.0 && extrapolation > 0.0 {
            let t = (dt / (self.extrapolated / extrapolation * SMOOTHING)).clamp(0.0, 1.0);
            pos = shown.translation.lerp(pos, t);
            rot = shown.rotation.slerp(rot, t);
        }
        if now - self.last_client > IDLE_SECONDS {
            self.enabled = false;
        }
        Some((pos, rot))
    }
}

#[cfg(test)]
#[path = "tests_position.rs"]
mod tests;
