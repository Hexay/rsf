//! `UnityEngine.Time`'s own frame arithmetic (UnityPlayer's `TimeManager`).

/// Unity's discrete time: ticks per second.
const HZ: f64 = 141_120_000.0;

/// `Time.smoothDeltaTime`: the frame deltas under a weight that starts at 0 and settles at 1, in
/// whole ticks as the engine keeps it (the lerp truncates to one).
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct SmoothDelta {
    ticks: i64,
    weight: f32,
}

fn ticks(dt: f32) -> i64 {
    // the engine's delta is a tick count its f32 `deltaTime` was cut from: the nearest one
    (f64::from(dt) * HZ).round() as i64 // as-ok: a frame's ticks fit
}

impl SmoothDelta {
    /// Where frames of a constant `dt` settle.
    pub fn steady(dt: f32) -> Self {
        Self { ticks: ticks(dt), weight: 1.0 }
    }

    /// `TimeManager::Update`'s step for a frame of `dt`.
    pub fn advance(&mut self, dt: f32) {
        self.weight = self.weight * 0.8 + 0.2;
        let k = f64::from(0.2 / self.weight);
        let next = (1.0 - k) * self.ticks as f64 + ticks(dt) as f64 * k; // as-ok: cvtsi2sd
        self.ticks = next as i64; // as-ok: cvttsd2si
    }

    pub fn seconds(&self) -> f32 {
        (self.ticks as f64 * (1.0 / HZ)) as f32 // as-ok: as the engine converts it
    }
}
