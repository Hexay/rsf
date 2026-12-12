//! `Network.TimeAverageValueData`: a per-second rate that blends the previous second in. Used by
//! the RPC rate limits (`rpcHistory`) and `BasePlayer.ticksPerSecond`.

/// Vanilla's Network.TimeAverageValueData.
#[derive(Debug, Clone, Copy, Default)]
pub struct TimeAverage {
    refresh: f64,
    prev: u64,
    next: u64,
}

impl TimeAverage {
    /// port: Network.TimeAverageValueData.Calculate
    #[crate::probe::hit]
    pub fn calculate(&mut self, now: f64) -> u64 {
        let mut dt = now - self.refresh;
        if dt >= 1.0 {
            self.prev = crate::math::cast::f64_u64(self.next as f64 / dt + 0.5);
            self.next = 0;
            self.refresh = now;
            dt = 0.0;
        }
        crate::math::cast::f64_u64(self.prev as f64 * (1.0 - dt)) + self.next
    }

    /// port: Network.TimeAverageValueData.Increment
    #[crate::probe::hit]
    pub fn increment(&mut self) {
        self.next += 1;
    }

    /// A fresh counter that has counted one event.
    pub fn once() -> Self {
        Self {
            next: 1,
            ..Self::default()
        }
    }
}
