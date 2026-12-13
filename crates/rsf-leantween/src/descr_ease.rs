//! LTDescr's ease methods: the tweened vector at `ratio_passed`. `val` is the static `LTDescr.val`, which
//! most of them leave their curve value in and some (curve, elastic, the in-out bounce halves) do not touch.

use rsf_unity::mathf::{clamp01, cos, pow, sin, sqrt};

use crate::descr::{Ease, LtDescr, Vec3};
use crate::ease::{PI, PI_DIV2, spring_curve};
use crate::ease_bounce::{ease_in_bounce, ease_in_elastic, ease_in_out_elastic, ease_out_bounce, ease_out_elastic};

fn each(f: impl Fn(usize) -> f32) -> Vec3 {
    [f(0), f(1), f(2)]
}

impl<C> LtDescr<C> {
    /// `diff * val + from`
    fn at(&self, val: f32) -> Vec3 {
        each(|i| self.diff[i] * val + self.from[i])
    }

    /// `diffDiv2 * val + from`
    fn at_half(&self, val: f32) -> Vec3 {
        each(|i| self.diff_div2[i] * val + self.from[i])
    }

    /// port: LTDescr.tweenOnCurve — a null curve throws in the original; here it evaluates to 0.
    fn tween_on_curve(&self) -> Vec3 {
        let value = self.optional.animation_curve.as_ref().map_or(0.0, |keys| rsf_farm::curve::evaluate(keys, self.ratio_passed));
        each(|i| self.from[i] + self.diff[i] * value)
    }

    /// port: LTDescr.easeOutBounce
    fn ease_out_bounce(&self, val: &mut f32) -> Vec3 {
        let overshoot = self.overshoot;
        *val = self.ratio_passed;
        let mut num = 1.0 - 1.75 * overshoot / 2.75;
        if *val < num {
            *val = 1.0 / num / num * *val * *val;
            return self.at(*val);
        }
        let num2 = 1.0 - 0.75 * overshoot / 2.75;
        if *val < num2 {
            *val -= (num + num2) / 2.0;
            *val = 7.5625 * *val * *val + 1.0 - 0.25 * overshoot * overshoot;
            return self.at(*val);
        }
        num = 1.0 - 0.25 * overshoot / 2.75;
        if *val < num {
            *val -= (num + num2) / 2.0;
            *val = 7.5625 * *val * *val + 1.0 - 0.0625 * overshoot * overshoot;
        } else {
            *val -= (num + 1.0) / 2.0;
            *val = 7.5625 * *val * *val + 1.0 - 0.015625 * overshoot * overshoot;
        }
        self.at(*val)
    }

    /// port: LTDescr.easeInOutBack
    fn ease_in_out_back(&self, val: &mut f32) -> Vec3 {
        let mut num = 1.70158 * self.overshoot;
        *val = self.ratio_passed * 2.0;
        if *val < 1.0 {
            num *= 1.525 * self.overshoot;
            let s = *val * *val * ((num + 1.0) * *val - num);
            return self.at_half(s);
        }
        *val -= 2.0;
        num *= 1.525 * self.overshoot;
        *val = *val * *val * ((num + 1.0) * *val + num) + 2.0;
        self.at_half(*val)
    }

    /// port: LTDescr.easeLinear
    /// port: LTDescr.easeSpring
    /// port: LTDescr.easeInQuad
    /// port: LTDescr.easeOutQuad
    /// port: LTDescr.easeInOutQuad
    /// port: LTDescr.easeInCubic
    /// port: LTDescr.easeOutCubic
    /// port: LTDescr.easeInOutCubic
    /// port: LTDescr.easeInQuart
    /// port: LTDescr.easeOutQuart
    /// port: LTDescr.easeInOutQuart
    /// port: LTDescr.easeInQuint
    /// port: LTDescr.easeOutQuint
    /// port: LTDescr.easeInOutQuint
    /// port: LTDescr.easeInSine
    /// port: LTDescr.easeOutSine
    /// port: LTDescr.easeInOutSine
    /// port: LTDescr.easeInExpo
    /// port: LTDescr.easeOutExpo
    /// port: LTDescr.easeInOutExpo
    /// port: LTDescr.easeInCirc
    /// port: LTDescr.easeOutCirc
    /// port: LTDescr.easeInOutCirc
    /// port: LTDescr.easeInBounce
    /// port: LTDescr.easeInOutBounce
    /// port: LTDescr.easeInBack
    /// port: LTDescr.easeOutBack
    /// port: LTDescr.easeInElastic
    /// port: LTDescr.easeOutElastic
    /// port: LTDescr.easeInOutElastic
    pub(crate) fn ease(&self, val: &mut f32) -> Vec3 {
        let r = self.ratio_passed;
        let (from, to, diff, diff_div2) = (self.from, self.to, self.diff, self.diff_div2);
        match self.ease_method {
            Ease::Linear => {
                *val = r;
                each(|i| from[i] + diff[i] * *val)
            }
            Ease::Spring => {
                *val = spring_curve(clamp01(r));
                each(|i| from[i] + diff[i] * *val)
            }
            Ease::InQuad => {
                *val = r * r;
                self.at(*val)
            }
            Ease::OutQuad => {
                *val = r;
                *val = -*val * (*val - 2.0);
                self.at(*val)
            }
            Ease::InOutQuad => {
                *val = r * 2.0;
                if *val < 1.0 {
                    *val *= *val;
                } else {
                    *val = (1.0 - *val) * (*val - 3.0) + 1.0;
                }
                self.at_half(*val)
            }
            Ease::InCubic => {
                *val = r * r * r;
                self.at(*val)
            }
            Ease::OutCubic => {
                *val = r - 1.0;
                *val = *val * *val * *val + 1.0;
                self.at(*val)
            }
            Ease::InOutCubic => {
                *val = r * 2.0;
                if *val < 1.0 {
                    *val = *val * *val * *val;
                } else {
                    *val -= 2.0;
                    *val = *val * *val * *val + 2.0;
                }
                self.at_half(*val)
            }
            Ease::InQuart => {
                *val = r * r * r * r;
                self.at(*val)
            }
            Ease::OutQuart => {
                *val = r - 1.0;
                *val = -(*val * *val * *val * *val - 1.0);
                self.at(*val)
            }
            Ease::InOutQuart => {
                *val = r * 2.0;
                if *val < 1.0 {
                    *val = *val * *val * *val * *val;
                    return self.at_half(*val);
                }
                *val -= 2.0;
                let s = *val * *val * *val * *val - 2.0;
                each(|i| -diff_div2[i] * s + from[i])
            }
            Ease::InQuint => {
                *val = r;
                *val = *val * *val * *val * *val * *val;
                self.at(*val)
            }
            Ease::OutQuint => {
                *val = r - 1.0;
                *val = *val * *val * *val * *val * *val + 1.0;
                self.at(*val)
            }
            Ease::InOutQuint => {
                *val = r * 2.0;
                if *val < 1.0 {
                    *val = *val * *val * *val * *val * *val;
                } else {
                    *val -= 2.0;
                    *val = *val * *val * *val * *val * *val + 2.0;
                }
                self.at_half(*val)
            }
            Ease::InSine => {
                *val = -cos(r * PI_DIV2);
                each(|i| diff[i] * *val + diff[i] + from[i])
            }
            Ease::OutSine => {
                *val = sin(r * PI_DIV2);
                self.at(*val)
            }
            Ease::InOutSine => {
                *val = -(cos(PI * r) - 1.0);
                self.at_half(*val)
            }
            Ease::InExpo => {
                *val = pow(2.0, 10.0 * (r - 1.0));
                self.at(*val)
            }
            Ease::OutExpo => {
                *val = -pow(2.0, -10.0 * r) + 1.0;
                self.at(*val)
            }
            Ease::InOutExpo => {
                *val = r * 2.0;
                if *val < 1.0 {
                    return self.at_half(pow(2.0, 10.0 * (*val - 1.0)));
                }
                *val -= 1.0;
                self.at_half(-pow(2.0, -10.0 * *val) + 2.0)
            }
            Ease::InCirc => {
                *val = -(sqrt(1.0 - r * r) - 1.0);
                self.at(*val)
            }
            Ease::OutCirc => {
                *val = r - 1.0;
                *val = sqrt(1.0 - *val * *val);
                self.at(*val)
            }
            Ease::InOutCirc => {
                *val = r * 2.0;
                if *val < 1.0 {
                    *val = -(sqrt(1.0 - *val * *val) - 1.0);
                } else {
                    *val -= 2.0;
                    *val = sqrt(1.0 - *val * *val) + 1.0;
                }
                self.at_half(*val)
            }
            Ease::InBounce => {
                *val = r;
                *val = 1.0 - *val;
                each(|i| diff[i] - ease_out_bounce(0.0, diff[i], *val) + from[i])
            }
            Ease::OutBounce => self.ease_out_bounce(val),
            Ease::InOutBounce => {
                *val = r * 2.0;
                if *val < 1.0 {
                    return each(|i| ease_in_bounce(0.0, diff[i], *val) * 0.5 + from[i]);
                }
                *val -= 1.0;
                each(|i| ease_out_bounce(0.0, diff[i], *val) * 0.5 + diff_div2[i] + from[i])
            }
            Ease::InBack => {
                *val = r;
                *val /= 1.0;
                let num = 1.70158 * self.overshoot;
                let s = (num + 1.0) * *val - num;
                each(|i| diff[i] * *val * *val * s + from[i])
            }
            Ease::OutBack => {
                let num = 1.70158 * self.overshoot;
                *val = r / 1.0 - 1.0;
                *val = *val * *val * ((num + 1.0) * *val + num) + 1.0;
                self.at(*val)
            }
            Ease::InOutBack => self.ease_in_out_back(val),
            Ease::InElastic => each(|i| ease_in_elastic(from[i], to[i], r, self.overshoot, self.period)),
            Ease::OutElastic => each(|i| ease_out_elastic(from[i], to[i], r, self.overshoot, self.period)),
            Ease::InOutElastic => each(|i| ease_in_out_elastic(from[i], to[i], r, self.overshoot, self.period)),
            Ease::OnCurve => self.tween_on_curve(),
        }
    }
}
