//! port: TickInterpolatorCache (TickInterpolatorCache.cs) for one player: the start point plus one
//! segment per accepted tick, and the curve stepping the noclip/flyhack jobs walk it with.

use rsf_physics::Vec3;

#[derive(Clone, Debug, PartialEq)]
pub struct TickPath {
    /// `[start, end of segment 1, …]`.
    points: Vec<Vec3>,
    lengths: Vec<f32>,
    length: f32,
}

impl TickPath {
    pub fn new(start: Vec3) -> TickPath {
        TickPath {
            points: vec![start],
            lengths: Vec::new(),
            length: 0.0,
        }
    }

    /// A path from recorded points (`[start, ticks…]`), as `AddTick` builds it.
    pub fn from_points(points: &[Vec3]) -> TickPath {
        let mut p = TickPath::new(points.first().copied().unwrap_or_default());
        for &q in points.iter().skip(1) {
            p.add(q);
        }
        p
    }

    /// port: TickInterpolatorCache.Reset(int, Vector3) (TickInterpolatorCache.cs:167).
    pub fn reset(&mut self, start: Vec3) {
        self.points.clear();
        self.points.push(start);
        self.lengths.clear();
        self.length = 0.0;
    }

    /// port: TickInterpolatorCache.AddTick(int, Vector3) (TickInterpolatorCache.cs:145).
    pub fn add(&mut self, point: Vec3) {
        let len = distance(self.end(), point);
        self.length += len;
        self.lengths.push(len);
        self.points.push(point);
    }

    /// port: TickInterpolatorCache.GetStartPoint
    pub fn start(&self) -> Vec3 {
        self.points[0]
    }

    /// port: TickInterpolatorCache.GetEndPoint(ReadOnlyState,Int32) — segment `Count`.
    pub fn end(&self) -> Vec3 {
        self.points[self.points.len() - 1]
    }

    /// `PlayerInfo.Count`: ticks added since the last reset.
    pub fn count(&self) -> usize {
        self.lengths.len()
    }

    /// `PlayerInfo.Length`.
    pub fn length(&self) -> f32 {
        self.length
    }

    pub fn points(&self) -> &[Vec3] {
        &self.points
    }

    /// The `(from, to)` steps of GatherNoClipBatchesJob/GatherFlyingBatchesJob at protection ≥ 3:
    /// `PlayerTickIterator.MoveNext(max(Length / maxSteps, stepSize))` until it stops advancing.
    pub fn curve(&self, max_steps: i32, step_size: f32) -> Vec<(Vec3, Vec3)> {
        let distance = (self.length / max_steps as f32).max(step_size);
        let mut out = Vec::new();
        let mut from = self.start();
        let mut i = 0;
        loop {
            // port: TickInterpolatorCache.PlayerTickIterator.MoveNext (TickInterpolatorCache.cs:76)
            let mut moved = 0.0f32;
            let mut to = from;
            while moved < distance && i < self.lengths.len() {
                to = self.points[i + 1];
                moved += self.lengths[i];
                i += 1;
            }
            if moved <= 0.0 {
                return out;
            }
            out.push((from, to));
            from = to;
        }
    }
}

/// `Vector3.Distance` under Mono: f32 differences, summed and rooted wide, narrowed once.
pub fn distance(a: Vec3, b: Vec3) -> f32 {
    let (x, y, z) = ((a.x - b.x) as f64, (a.y - b.y) as f64, (a.z - b.z) as f64);
    (x * x + y * y + z * z).sqrt() as f32
}

/// `Vector3.magnitude` under Mono.
pub fn magnitude(v: Vec3) -> f32 {
    distance(v, Vec3::ZERO)
}

/// `Vector3Ex.Magnitude2D` inside a Burst job: plain f32.
pub fn magnitude_2d(v: Vec3) -> f32 {
    (v.x * v.x + v.z * v.z).sqrt()
}
