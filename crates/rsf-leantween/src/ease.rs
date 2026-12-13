//! LeanTween's public easing functions `f(start, end, val)`. Every `-x` here is IL `neg`, except in
//! `closest_rot` (a true `0 - x`): docs/client/UI-PORT.md § Hazards.

use rsf_unity::mathf::{abs, clamp01, cos, pow, sin, sqrt};

pub(crate) const PI: f32 = std::f32::consts::PI;
pub(crate) const PI_DIV2: f32 = std::f32::consts::FRAC_PI_2;

/// port: LeanTween.closestRot
pub fn closest_rot(from: f32, to: f32) -> f32 {
    let num = 0.0 - (360.0 - to);
    let num2 = 360.0 + to;
    let num3 = abs(to - from);
    let num4 = abs(num - from);
    let num5 = abs(num2 - from);
    if num3 < num4 && num3 < num5 {
        return to;
    }
    if num4 < num5 {
        return num;
    }
    num2
}

/// port: LeanTween.easeOutQuadOpt
pub fn ease_out_quad_opt(start: f32, diff: f32, ratio_passed: f32) -> f32 {
    -diff * ratio_passed * (ratio_passed - 2.0) + start
}

/// port: LeanTween.easeInQuadOpt
pub fn ease_in_quad_opt(start: f32, diff: f32, ratio_passed: f32) -> f32 {
    diff * ratio_passed * ratio_passed + start
}

/// port: LeanTween.easeInOutQuadOpt(float,float,float)
pub fn ease_in_out_quad_opt(start: f32, diff: f32, mut ratio_passed: f32) -> f32 {
    ratio_passed /= 0.5;
    if ratio_passed < 1.0 {
        return diff / 2.0 * ratio_passed * ratio_passed + start;
    }
    ratio_passed -= 1.0;
    -diff / 2.0 * (ratio_passed * (ratio_passed - 2.0) - 1.0) + start
}

/// port: LeanTween.easeInOutQuadOpt2
pub fn ease_in_out_quad_opt2(start: f32, diff_by2: f32, mut val: f32, val2: f32) -> f32 {
    val /= 0.5;
    if val < 1.0 {
        return diff_by2 * val2 + start;
    }
    -diff_by2 * (val2 - 2.0 - 1.0) + start
}

/// port: LeanTween.linear
pub fn linear(start: f32, end: f32, val: f32) -> f32 {
    start + (end - start) * clamp01(val)
}

/// port: LeanTween.clerp
pub fn clerp(start: f32, end: f32, val: f32) -> f32 {
    let num = 0.0f32;
    let num2 = 360.0f32;
    let num3 = abs((num2 - num) / 2.0);
    if end - start < -num3 {
        let num5 = (num2 - start + end) * val;
        return start + num5;
    }
    if end - start > num3 {
        let num5 = -(num2 - end + start) * val;
        return start + num5;
    }
    start + (end - start) * val
}

/// The curve `spring` and `LTDescr.easeSpring` share.
pub(crate) fn spring_curve(val: f32) -> f32 {
    (sin(val * PI * (0.2 + 2.5 * val * val * val)) * pow(1.0 - val, 2.2) + val) * (1.0 + 1.2 * (1.0 - val))
}

/// port: LeanTween.spring
pub fn spring(start: f32, end: f32, val: f32) -> f32 {
    let val = spring_curve(clamp01(val));
    start + (end - start) * val
}

/// port: LeanTween.easeInQuad
pub fn ease_in_quad(start: f32, end: f32, val: f32) -> f32 {
    let end = end - start;
    end * val * val + start
}

/// port: LeanTween.easeOutQuad
pub fn ease_out_quad(start: f32, end: f32, val: f32) -> f32 {
    let end = end - start;
    -end * val * (val - 2.0) + start
}

/// port: LeanTween.easeInOutQuad
pub fn ease_in_out_quad(start: f32, end: f32, mut val: f32) -> f32 {
    val /= 0.5;
    let end = end - start;
    if val < 1.0 {
        return end / 2.0 * val * val + start;
    }
    val -= 1.0;
    -end / 2.0 * (val * (val - 2.0) - 1.0) + start
}

/// port: LeanTween.easeInCubic
pub fn ease_in_cubic(start: f32, end: f32, val: f32) -> f32 {
    let end = end - start;
    end * val * val * val + start
}

/// port: LeanTween.easeOutCubic
pub fn ease_out_cubic(start: f32, end: f32, mut val: f32) -> f32 {
    val -= 1.0;
    let end = end - start;
    end * (val * val * val + 1.0) + start
}

/// port: LeanTween.easeInOutCubic
pub fn ease_in_out_cubic(start: f32, end: f32, mut val: f32) -> f32 {
    val /= 0.5;
    let end = end - start;
    if val < 1.0 {
        return end / 2.0 * val * val * val + start;
    }
    val -= 2.0;
    end / 2.0 * (val * val * val + 2.0) + start
}

/// port: LeanTween.easeInQuart
pub fn ease_in_quart(start: f32, end: f32, val: f32) -> f32 {
    let end = end - start;
    end * val * val * val * val + start
}

/// port: LeanTween.easeOutQuart
pub fn ease_out_quart(start: f32, end: f32, mut val: f32) -> f32 {
    val -= 1.0;
    let end = end - start;
    -end * (val * val * val * val - 1.0) + start
}

/// port: LeanTween.easeInOutQuart
pub fn ease_in_out_quart(start: f32, end: f32, mut val: f32) -> f32 {
    val /= 0.5;
    let end = end - start;
    if val < 1.0 {
        return end / 2.0 * val * val * val * val + start;
    }
    val -= 2.0;
    -end / 2.0 * (val * val * val * val - 2.0) + start
}

/// port: LeanTween.easeInQuint
pub fn ease_in_quint(start: f32, end: f32, val: f32) -> f32 {
    let end = end - start;
    end * val * val * val * val * val + start
}

/// port: LeanTween.easeOutQuint
pub fn ease_out_quint(start: f32, end: f32, mut val: f32) -> f32 {
    val -= 1.0;
    let end = end - start;
    end * (val * val * val * val * val + 1.0) + start
}

/// port: LeanTween.easeInOutQuint
pub fn ease_in_out_quint(start: f32, end: f32, mut val: f32) -> f32 {
    val /= 0.5;
    let end = end - start;
    if val < 1.0 {
        return end / 2.0 * val * val * val * val * val + start;
    }
    val -= 2.0;
    end / 2.0 * (val * val * val * val * val + 2.0) + start
}

/// port: LeanTween.easeInSine
pub fn ease_in_sine(start: f32, end: f32, val: f32) -> f32 {
    let end = end - start;
    -end * cos(val / 1.0 * PI_DIV2) + end + start
}

/// port: LeanTween.easeOutSine
pub fn ease_out_sine(start: f32, end: f32, val: f32) -> f32 {
    let end = end - start;
    end * sin(val / 1.0 * PI_DIV2) + start
}

/// port: LeanTween.easeInOutSine
pub fn ease_in_out_sine(start: f32, end: f32, val: f32) -> f32 {
    let end = end - start;
    -end / 2.0 * (cos(PI * val / 1.0) - 1.0) + start
}

/// port: LeanTween.easeInExpo
pub fn ease_in_expo(start: f32, end: f32, val: f32) -> f32 {
    let end = end - start;
    end * pow(2.0, 10.0 * (val / 1.0 - 1.0)) + start
}

/// port: LeanTween.easeOutExpo
pub fn ease_out_expo(start: f32, end: f32, val: f32) -> f32 {
    let end = end - start;
    end * (-pow(2.0, -10.0 * val / 1.0) + 1.0) + start
}

/// port: LeanTween.easeInOutExpo
pub fn ease_in_out_expo(start: f32, end: f32, mut val: f32) -> f32 {
    val /= 0.5;
    let end = end - start;
    if val < 1.0 {
        return end / 2.0 * pow(2.0, 10.0 * (val - 1.0)) + start;
    }
    val -= 1.0;
    end / 2.0 * (-pow(2.0, -10.0 * val) + 2.0) + start
}

/// port: LeanTween.easeInCirc
pub fn ease_in_circ(start: f32, end: f32, val: f32) -> f32 {
    let end = end - start;
    -end * (sqrt(1.0 - val * val) - 1.0) + start
}

/// port: LeanTween.easeOutCirc
pub fn ease_out_circ(start: f32, end: f32, mut val: f32) -> f32 {
    val -= 1.0;
    let end = end - start;
    end * sqrt(1.0 - val * val) + start
}

/// port: LeanTween.easeInOutCirc
pub fn ease_in_out_circ(start: f32, end: f32, mut val: f32) -> f32 {
    val /= 0.5;
    let end = end - start;
    if val < 1.0 {
        return -end / 2.0 * (sqrt(1.0 - val * val) - 1.0) + start;
    }
    val -= 2.0;
    end / 2.0 * (sqrt(1.0 - val * val) + 1.0) + start
}
