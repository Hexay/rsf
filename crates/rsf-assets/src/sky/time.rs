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

    /// `TimeCurve.Evaluate` (native, clamped at the ends: WrapMode.Once); identity without keys.
    pub fn evaluate(&self, t: f32) -> f32 {
        if self.keys.is_empty() { t } else { rsf_farm::curve::evaluate(&self.keys, t) }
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

    /// 26139947's TimeCurve: the textbook Hermite missed 9 of 25 samples by 1–2 ulps, which moved
    /// vanilla's TOD steps by an ulp on a quarter of frames at noon (gatherfarm24 repro).
    #[test]
    fn native_samples_26139947() {
        let keys = vec![[0.0, 0.0, 6.5, 6.5], [3.3, 9.0, 0.46, 0.46], [21.7, 18.0, 0.46, 0.46], [24.0, 24.0, 6.5, 6.5]];
        let s = TodTime { day_length_minutes: 80.0, progress_time: true, use_time_curve: true, keys }.samples();
        assert_eq!((s[2].to_bits(), s[8].to_bits()), (0x40f6_a914, 0x4133_fc1c));
    }
}
