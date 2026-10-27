//! port: VolumeClouds.LateUpdate's wind scroll. The clock is EnvSync's `engineTime` plus the
//! realtime since it arrived, else the app clock (vanilla's `Time.time` when not playing); offline
//! fidelity scenes pin it (`SceneEngineTime`). Each frame `dt = clock - last` (last from 0):
//! `detail += wind·dt`, `weather -= wind·dt·0.0003`. Under a constant wind both are wind × clock
//! however the clock jumped, which the runtime traces confirm (research/il2cpp/clouds.md).

use crate::net::entities::EntityFeed;

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Scroll {
    pub weather: [f32; 2],
    pub detail: [f32; 2],
}

#[derive(Default)]
pub struct ScrollState {
    scroll: Scroll,
    last: f32,
    /// (EnvSync count seen, realtime when it arrived).
    sync: Option<(u64, f32)>,
}

impl ScrollState {
    /// Seconds on the server's engine clock: the feed's synced clock, else `pinned`, else `app`.
    fn synced(&mut self, feed: Option<&EntityFeed>, real: f32) -> Option<f32> {
        let f = feed?;
        let t = f.env_engine_time?;
        if self.sync.is_none_or(|(n, _)| n != f.env_syncs) {
            self.sync = Some((f.env_syncs, real));
        }
        Some(t + real - self.sync.map_or(real, |(_, at)| at))
    }

    /// This frame's scroll under `wind`. A pinned clock restarts from 0 so offline scenes do not
    /// depend on which scenes ran before (vanilla's own history differs from ours anyway).
    pub fn advance(&mut self, feed: Option<&EntityFeed>, pinned: Option<f32>, (real, app): (f32, f32), wind: [f32; 2]) -> Scroll {
        let clock = match (self.synced(feed, real), pinned) {
            (Some(t), _) => t,
            (None, Some(t)) => {
                (self.scroll, self.last) = (Scroll::default(), 0.0);
                t
            }
            (None, None) => app,
        };
        let dt = clock - self.last;
        self.last = clock;
        for (i, w) in wind.into_iter().enumerate() {
            self.scroll.weather[i] -= w * dt * 0.0003;
            self.scroll.detail[i] += w * dt;
        }
        self.scroll
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pinned_scroll_is_wind_times_clock() {
        let mut s = ScrollState::default();
        s.advance(None, Some(50.0), (3.0, 3.0), [1.0, 1.0]);
        let got = s.advance(None, Some(109.44113), (4.0, 4.0), [2.25, 1.75]);
        // tundra_noon, runtime trace 2: detail (246.2426, 191.5221), weather (-0.073873, -0.057457)
        assert!((got.detail[0] - 246.2426).abs() < 1e-2 && (got.detail[1] - 191.5220).abs() < 1e-2, "{got:?}");
        assert!((got.weather[0] + 0.073873).abs() < 1e-5 && (got.weather[1] + 0.057457).abs() < 1e-5, "{got:?}");
    }

    #[test]
    fn app_clock_integrates() {
        let mut s = ScrollState::default();
        s.advance(None, None, (0.0, 2.0), [1.0, 0.0]);
        let got = s.advance(None, None, (0.0, 5.0), [3.0, 0.0]);
        assert_eq!(got.detail, [2.0 + 9.0, 0.0]);
    }
}
