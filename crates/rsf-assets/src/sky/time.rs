//! TOD_Time: the client's own clock between EnvSync updates. With `UseTimeCurve` it progresses in
//! the curve's linear time and maps it back through `TimeCurve`, so steep stretches (night) pass
//! faster. The clock maths is in `fidelity::clock`.

use crate::object::Value;

#[derive(Debug, Clone, PartialEq)]
pub struct TodTime {
    pub day_length_minutes: f32,
    pub progress_time: bool,
    pub use_time_curve: bool,
    /// (time, value, in slope, out slope) of `TimeCurve`'s keyframes.
    pub keys: Vec<[f32; 4]>,
}

impl TodTime {
    pub fn read(v: &Value<'_>) -> Self {
        let f = |v: &Value<'_>, k: &str| v.get(k).and_then(Value::as_f64).unwrap_or(0.0) as f32;
        let b = |k: &str| v.get(k).and_then(Value::as_i64).is_some_and(|i| i != 0);
        let keys = v
            .path("TimeCurve.m_Curve")
            .and_then(Value::as_array)
            .unwrap_or_default()
            .iter()
            .map(|k| [f(k, "time"), f(k, "value"), f(k, "inSlope"), f(k, "outSlope")])
            .collect();
        Self {
            day_length_minutes: f(v, "DayLengthInMinutes"),
            progress_time: b("ProgressTime"),
            use_time_curve: b("UseTimeCurve"),
            keys,
        }
    }

    /// `TimeCurve` at hours 0..=24 as TOD_Time.ApproximateCurve samples it (each at least 0.01
    /// above the last); the client interpolates these linearly.
    pub fn samples(&self) -> [f32; 25] {
        let mut out = [0.0; 25];
        let mut last = -0.01f32;
        for (i, o) in out.iter_mut().enumerate() {
            last = (last + 0.01).max(self.evaluate(i as f32));
            *o = last;
        }
        out
    }

    /// Unity's Hermite evaluation, clamped at the ends (WrapMode.Once); identity without keys.
    pub fn evaluate(&self, t: f32) -> f32 {
        let (Some(first), Some(last)) = (self.keys.first(), self.keys.last()) else { return t };
        if t <= first[0] {
            return first[1];
        }
        if t >= last[0] {
            return last[1];
        }
        let i = self.keys.partition_point(|k| k[0] <= t);
        let ([t0, v0, _, out0], [t1, v1, in1, _]) = (self.keys[i - 1], self.keys[i]);
        let dt = t1 - t0;
        if !out0.is_finite() || !in1.is_finite() {
            return v0;
        }
        let s = (t - t0) / dt;
        let (s2, s3) = (s * s, s * s * s);
        (2.0 * s3 - 3.0 * s2 + 1.0) * v0
            + (s3 - 2.0 * s2 + s) * out0 * dt
            + (-2.0 * s3 + 3.0 * s2) * v1
            + (s3 - s2) * in1 * dt
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linear_default_samples_hours() {
        let t = TodTime { day_length_minutes: 30.0, progress_time: true, use_time_curve: true, keys: vec![[0.0, 0.0, 1.0, 1.0], [24.0, 24.0, 1.0, 1.0]] };
        let s = t.samples();
        assert!((s[6] - 6.0).abs() < 1e-4 && (s[24] - 24.0).abs() < 1e-4, "{s:?}");
    }
}
