//! Unity `Gradient` and `Color` fields read from a type-tree `Value`, and Unity's evaluation:
//! colour and alpha keys interpolate independently; key times are u16 fractions of 65535.

use crate::object::Value;

/// RGBA as stored (gamma-space for gradients and colour fields in a linear project).
pub type Rgba = [f32; 4];

pub fn color(v: Option<&Value<'_>>) -> Rgba {
    let c = |k: &str| {
        v.and_then(|v| v.get(k))
            .and_then(Value::as_f64)
            .unwrap_or(0.0) as f32
    };
    [c("r"), c("g"), c("b"), c("a")]
}

#[derive(Debug, Clone, PartialEq)]
pub struct Gradient {
    /// (time 0..1, rgb)
    pub colors: Vec<(f32, [f32; 3])>,
    /// (time 0..1, alpha)
    pub alphas: Vec<(f32, f32)>,
    /// `m_Mode`: 0 blend, 1 fixed (step to the next key).
    pub fixed: bool,
}

impl Gradient {
    /// A gradient field; missing keys read as an opaque white constant (Unity's default).
    pub fn read(v: Option<&Value<'_>>) -> Self {
        let Some(v) = v else {
            return Self {
                colors: vec![(0.0, [1.0; 3])],
                alphas: vec![(0.0, 1.0)],
                fixed: false,
            };
        };
        let int = |k: &str| v.get(k).and_then(Value::as_i64).unwrap_or(0);
        let time = |k: String| int(&k) as f32 / 65535.0;
        let n_colors = int("m_NumColorKeys").clamp(1, 8) as usize;
        let n_alphas = int("m_NumAlphaKeys").clamp(1, 8) as usize;
        let colors = (0..n_colors)
            .map(|i| {
                let [r, g, b, _] = color(v.get(&format!("key{i}")));
                (time(format!("ctime{i}")), [r, g, b])
            })
            .collect();
        let alphas = (0..n_alphas)
            .map(|i| {
                (
                    time(format!("atime{i}")),
                    color(v.get(&format!("key{i}")))[3],
                )
            })
            .collect();
        Self {
            colors,
            alphas,
            fixed: int("m_Mode") == 1,
        }
    }

    pub fn evaluate(&self, t: f32) -> Rgba {
        let [r, g, b] = sample(&self.colors, t, self.fixed, |a, b, f| {
            [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * f)
        });
        let a = sample(&self.alphas, t, self.fixed, |a, b, f| a + (b - a) * f);
        [r, g, b, a]
    }
}

fn sample<T: Copy>(keys: &[(f32, T)], t: f32, fixed: bool, lerp: impl Fn(T, T, f32) -> T) -> T {
    let first = keys[0];
    if t <= first.0 {
        return first.1;
    }
    for w in keys.windows(2) {
        let ((t0, a), (t1, b)) = (w[0], w[1]);
        if t <= t1 {
            if fixed {
                return b;
            }
            let span = t1 - t0;
            return if span <= 0.0 {
                b
            } else {
                lerp(a, b, (t - t0) / span)
            };
        }
    }
    keys[keys.len() - 1].1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn g() -> Gradient {
        Gradient {
            colors: vec![(0.5, [1.0, 0.0, 0.0]), (1.0, [0.0, 0.0, 1.0])],
            alphas: vec![(0.0, 1.0), (1.0, 0.0)],
            fixed: false,
        }
    }

    #[test]
    fn clamps_before_and_after_keys_and_blends_between() {
        assert_eq!(g().evaluate(0.2), [1.0, 0.0, 0.0, 0.8]);
        assert_eq!(g().evaluate(0.75), [0.5, 0.0, 0.5, 0.25]);
        assert_eq!(g().evaluate(1.5), [0.0, 0.0, 1.0, 0.0]);
    }

    #[test]
    fn fixed_mode_steps_to_the_next_key() {
        let mut f = g();
        f.fixed = true;
        assert_eq!(f.evaluate(0.6)[..3], [0.0, 0.0, 1.0]);
    }
}
