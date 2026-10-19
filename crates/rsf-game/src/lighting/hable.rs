//! John Hable's piecewise power tone curve as Unity's post stack builds it from the "Custom"
//! toe/shoulder inputs (Rust's ToneMapping mode 4): a toe and a shoulder power segment around a
//! linear middle, the shoulder mirrored, all normalised so the curve reaches 1 at the white point.

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Segment {
    pub offset: [f32; 2],
    pub scale: [f32; 2],
    pub ln_a: f32,
    pub b: f32,
}

impl Segment {
    pub fn eval(&self, x: f32) -> f32 {
        let x0 = (x - self.offset[0]) * self.scale[0];
        let y0 = if x0 > 0.0 {
            (self.ln_a + self.b * x0.ln()).exp()
        } else {
            0.0
        };
        y0 * self.scale[1] + self.offset[1]
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hable {
    pub inv_w: f32,
    /// Normalised segment boundaries.
    pub x0: f32,
    pub x1: f32,
    pub toe: Segment,
    pub mid: Segment,
    pub shoulder: Segment,
}

/// Inputs as stored on the ToneMapping volume component.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HableInputs {
    pub toe_strength: f32,
    pub toe_length: f32,
    pub shoulder_strength: f32,
    pub shoulder_length: f32,
    pub shoulder_angle: f32,
    pub gamma: f32,
}

fn solve_ab(x0: f32, y0: f32, m: f32) -> (f32, f32) {
    let b = m * x0 / y0;
    (y0.ln() - b * x0.ln(), b)
}

impl Hable {
    pub fn new(p: HableInputs) -> Self {
        let toe_length = p.toe_length.clamp(0.0, 1.0).powf(2.2);
        let toe_strength = p.toe_strength.clamp(0.0, 1.0);
        let angle = p.shoulder_angle.clamp(0.0, 1.0);
        let strength = p.shoulder_strength.clamp(1e-5, 1.0 - 1e-5);
        let length = p.shoulder_length.max(0.0);
        let g = p.gamma.max(1e-5);

        let mut x0 = toe_length * 0.5;
        let mut y0 = (1.0 - toe_strength) * x0;
        let remaining = 1.0 - y0;
        let y1_offset = (1.0 - strength) * remaining;
        let mut x1 = x0 + y1_offset;
        let mut y1 = y0 + y1_offset;
        let w = x0 + remaining + (length.exp2() - 1.0);
        let mut over_x = w * 2.0 * angle * length;
        let mut over_y = 0.5 * angle * length;

        x0 /= w;
        x1 /= w;
        over_x /= w;
        let m = if x1 - x0 == 0.0 {
            1.0
        } else {
            (y1 - y0) / (x1 - x0)
        };
        let b = y0 - x0 * m;
        let mid = Segment {
            offset: [-(b / m), 0.0],
            scale: [1.0, 1.0],
            ln_a: g * m.ln(),
            b: g,
        };
        let slope = |x: f32| g * m * (m * x + b).powf(g - 1.0);
        let (toe_m, shoulder_m) = (slope(x0), slope(x1));
        y0 = y0.powf(g).max(1e-5);
        y1 = y1.powf(g).max(1e-5);
        over_y = (1.0 + over_y).powf(g) - 1.0;

        let (ln_a, tb) = solve_ab(x0, y0, toe_m);
        let toe = Segment {
            offset: [0.0, 0.0],
            scale: [1.0, 1.0],
            ln_a,
            b: tb,
        };
        let (ln_a, sb) = solve_ab((1.0 + over_x) - x1, (1.0 + over_y) - y1, shoulder_m);
        let shoulder = Segment {
            offset: [1.0 + over_x, 1.0 + over_y],
            scale: [-1.0, -1.0],
            ln_a,
            b: sb,
        };
        let inv = 1.0 / shoulder.eval(1.0);
        let norm = |mut s: Segment| {
            s.offset[1] *= inv;
            s.scale[1] *= inv;
            s
        };
        Self {
            inv_w: 1.0 / w,
            x0,
            x1,
            toe: norm(toe),
            mid: norm(mid),
            shoulder: norm(shoulder),
        }
    }

    pub fn eval(&self, x: f32) -> f32 {
        let n = x * self.inv_w;
        if n < self.x0 {
            self.toe.eval(n)
        } else if n < self.x1 {
            self.mid.eval(n)
        } else {
            self.shoulder.eval(n)
        }
    }

    /// The input giving output `y` (bisection; the curve is monotonic up to its white point).
    pub fn invert(&self, y: f32) -> f32 {
        let (mut lo, mut hi) = (0.0f32, 1.0 / self.inv_w);
        if y >= self.eval(hi) {
            return hi;
        }
        for _ in 0..40 {
            let mid = 0.5 * (lo + hi);
            if self.eval(mid) < y {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        0.5 * (lo + hi)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub const TEMPERATE: HableInputs = HableInputs {
        toe_strength: 0.01,
        toe_length: 0.2,
        shoulder_strength: 0.4,
        shoulder_length: 1.5,
        shoulder_angle: 1.0,
        gamma: 1.0,
    };

    #[test]
    fn temperate_curve_matches_the_hand_computed_points() {
        let h = Hable::new(TEMPERATE);
        assert!((1.0 / h.inv_w - 2.828572).abs() < 1e-4);
        for (x, y) in [(0.18, 0.111), (0.5, 0.309), (1.0, 0.583), (2.0, 0.889)] {
            assert!((h.eval(x) - y).abs() < 2e-3, "{x}: {}", h.eval(x));
        }
        assert!((h.invert(h.eval(0.7)) - 0.7).abs() < 1e-4);
    }
}
