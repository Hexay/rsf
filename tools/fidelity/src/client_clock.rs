//! The vanilla client's TOD clock between EnvSync updates (docs/archive/il2cpp/sky-environment.md):
//! - port: EnvSync.Update — each sync sets a pending offset (server − client); each frame the
//!   client applies `offset × 0.2 × dt` of it, or all of it at 60+ game minutes.
//! - port: TOD_Time.Update / ApplyTimeCurve — the clock progresses `1440 / DayLengthInMinutes` linear
//!   seconds per real second through `TimeCurve`: about 0.5× by day (9–18 h), up to 5× at night.
//!
//! Under a time re-sent every P seconds the client settles [`client_lead_seconds`] ahead of it.

/// Fraction of the pending offset the client applies per second.
pub const SYNC_APPROACH_PER_SECOND: f64 = 0.2;
/// An offset this large (game minutes, either sign) is applied at once.
pub const SYNC_SNAP_MINUTES: f64 = 60.0;
/// The client's `TOD_Time.DayLengthInMinutes` (client data, build 26140533; not sent by servers).
pub const CLIENT_DAY_LENGTH_MINUTES: f64 = 80.0;
/// The client's `TOD_Time.TimeCurve` at linear hours 0..=24 (build 26140533,
/// `rsf-assets-scan --sky`); the client interpolates these linearly.
pub const CLIENT_TIME_CURVE: [f32; 25] = [
    0.0, 5.038793, 7.7081404, 8.83749, 9.324268, 9.794881, 10.273236, 10.758305, 11.249051,
    11.744444, 12.243449, 12.745037, 13.248174, 13.751826, 14.254963, 14.75655, 15.255556,
    15.750948, 16.241695, 16.726763, 17.20512, 17.675734, 18.162785, 19.620111, 24.0,
];

/// Linear seconds per real second at a day length.
pub fn linear_rate(day_length_minutes: f64) -> f64 {
    86_400.0 / (day_length_minutes * 60.0)
}

/// Linear time (hours, looping daily) → hour of day plus whole days.
fn curve(s: &[f32; 25], u: f64) -> f64 {
    let (day, x) = (u.div_euclid(24.0), u.rem_euclid(24.0));
    let i = (x as usize).min(23);
    let (a, b) = (f64::from(s[i]), f64::from(s[i + 1]));
    day * 24.0 + a + (b - a) * (x - i as f64)
}

/// Hour → linear time, the inverse of [`curve`] over one day.
fn inverse(s: &[f32; 25], hour: f64) -> f64 {
    let (day, h) = (hour.div_euclid(24.0), hour.rem_euclid(24.0));
    let i = s[1..].iter().position(|&v| h < f64::from(v)).unwrap_or(23);
    let (a, b) = (f64::from(s[i]), f64::from(s[i + 1]));
    day * 24.0 + i as f64 + (h - a) / (b - a)
}

/// port: TOD_Time.ApplyTimeCurve — the hour change after `linear_hours` of progression from `hour`.
pub fn curve_step(s: &[f32; 25], hour: f64, linear_hours: f64) -> f64 {
    curve(s, inverse(s, hour) + linear_hours) - hour
}

/// Game seconds per real second the client's own clock runs at `hour`.
pub fn client_rate(hour: f64) -> f64 {
    let s = &CLIENT_TIME_CURVE;
    let i = (inverse(s, hour).rem_euclid(24.0) as usize).min(23);
    linear_rate(CLIENT_DAY_LENGTH_MINUTES) * f64::from(s[i + 1] - s[i])
}

/// How far ahead of `hour`, re-sent every `period` real seconds, the client settles: per period it
/// drifts `rate × period` and is pulled back `lead × (1 − e^(−0.2 period))`.
pub fn client_lead_seconds(hour: f64, period: f64) -> f64 {
    client_rate(hour) * period / (1.0 - (-SYNC_APPROACH_PER_SECOND * period).exp())
}

/// port: EnvSync.Update's pending sync offset, in game seconds.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct PendingSync(pub f64);

impl PendingSync {
    /// This frame's correction (game seconds), taken off the pending offset.
    pub fn step(&mut self, dt: f64) -> f64 {
        let step = if self.0.abs() < SYNC_SNAP_MINUTES * 60.0 {
            self.0 * SYNC_APPROACH_PER_SECOND * dt
        } else {
            self.0
        };
        self.0 -= step;
        step
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The client at 60 fps from `hour`, the server sending `sent` (hours) every second; the
    /// client's range over the last 2 s, in game seconds relative to `hour`.
    fn simulate(hour: f64, sent: f64, seconds: f64) -> (f64, f64) {
        let dt = 1.0 / 60.0;
        let linear = linear_rate(CLIENT_DAY_LENGTH_MINUTES) * dt / 3600.0;
        let (mut h, mut pending, mut lo, mut hi) = (hour, PendingSync::default(), f64::MAX, f64::MIN);
        for frame in 0..(seconds / dt) as u32 {
            if frame % 60 == 0 {
                pending.0 = (sent - h) * 3600.0;
            }
            h += pending.step(dt) / 3600.0 + curve_step(&CLIENT_TIME_CURVE, h, linear);
            if f64::from(frame) * dt > seconds - 2.0 {
                let off = (h - hour) * 3600.0;
                (lo, hi) = (lo.min(off), hi.max(off));
            }
        }
        (lo, hi)
    }

    #[test]
    fn sending_hour_minus_lead_holds_the_client_still() {
        for hour in [5.5, 6.5, 7.5, 12.0, 19.5, 20.5] {
            let sent = hour - client_lead_seconds(hour, 1.0) / 3600.0;
            let (lo, hi) = simulate(hour, sent, 12.0);
            assert!(lo > -6.0 && hi < 6.0, "{hour}: {lo}..{hi}");
        }
    }

    #[test]
    fn rate_follows_the_curve() {
        // trace 3 (2026-10-28): pinned noon left the client behind, pinned dawn and dusk ahead
        assert!((client_rate(12.0) - 9.0).abs() < 0.1, "{}", client_rate(12.0));
        assert!((client_rate(5.5) - 48.0).abs() < 0.5, "{}", client_rate(5.5));
        assert!((client_rate(20.5) - 78.8).abs() < 0.5, "{}", client_rate(20.5));
    }

    #[test]
    fn curve_round_trips_and_wraps() {
        let s = &CLIENT_TIME_CURVE;
        for h in [0.5, 6.0, 12.0, 19.0, 23.9] {
            assert!((curve(s, inverse(s, h)) - h).abs() < 1e-9, "{h}");
        }
        assert!((curve_step(s, 23.9, 0.5) - (curve(s, inverse(s, 23.9) + 0.5) - 23.9)).abs() < 1e-12);
        assert!(curve_step(s, 23.9, 0.5) > 0.1);
    }

    #[test]
    fn far_offsets_snap() {
        let mut p = PendingSync(-3600.0);
        assert_eq!(p.step(0.016), -3600.0);
        assert_eq!(p.0, 0.0);
    }
}
