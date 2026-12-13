//! LeanTween's bounce, back and elastic easing functions (the rest: ease.rs).

use rsf_unity::mathf::{abs, asin, pow, sin};

const TAU: f32 = std::f32::consts::TAU;

/// port: LeanTween.easeInBounce
pub fn ease_in_bounce(start: f32, end: f32, val: f32) -> f32 {
    let end = end - start;
    let num = 1.0;
    end - ease_out_bounce(0.0, end, num - val) + start
}

/// port: LeanTween.easeOutBounce
pub fn ease_out_bounce(start: f32, end: f32, mut val: f32) -> f32 {
    val /= 1.0;
    let end = end - start;
    if val < 0.363_636_37 {
        return end * (7.5625 * val * val) + start;
    }
    if val < 0.727_272_75 {
        val -= 0.545_454_56;
        return end * (7.5625 * val * val + 0.75) + start;
    }
    // gotcha: this one threshold is compared in double.
    if f64::from(val) < 0.909_090_909_090_909_1 {
        val -= 0.818_181_8;
        return end * (7.5625 * val * val + 0.9375) + start;
    }
    val -= 0.954_545_44;
    end * (7.5625 * val * val + 0.984_375) + start
}

/// port: LeanTween.easeInOutBounce
pub fn ease_in_out_bounce(start: f32, end: f32, val: f32) -> f32 {
    let end = end - start;
    let num = 1.0f32;
    if val < num / 2.0 {
        return ease_in_bounce(0.0, end, val * 2.0) * 0.5 + start;
    }
    ease_out_bounce(0.0, end, val * 2.0 - num) * 0.5 + end * 0.5 + start
}

/// port: LeanTween.easeInBack
pub fn ease_in_back(start: f32, end: f32, mut val: f32, overshoot: f32) -> f32 {
    let end = end - start;
    val /= 1.0;
    let num = 1.70158 * overshoot;
    end * val * val * ((num + 1.0) * val - num) + start
}

/// port: LeanTween.easeOutBack
pub fn ease_out_back(start: f32, end: f32, val: f32, overshoot: f32) -> f32 {
    let num = 1.70158 * overshoot;
    let end = end - start;
    let val = val / 1.0 - 1.0;
    end * (val * val * ((num + 1.0) * val + num) + 1.0) + start
}

/// port: LeanTween.easeInOutBack
pub fn ease_in_out_back(start: f32, end: f32, mut val: f32, overshoot: f32) -> f32 {
    let mut num = 1.70158 * overshoot;
    let end = end - start;
    val /= 0.5;
    if val < 1.0 {
        num *= 1.525 * overshoot;
        return end / 2.0 * (val * val * ((num + 1.0) * val - num)) + start;
    }
    val -= 2.0;
    num *= 1.525 * overshoot;
    end / 2.0 * (val * val * ((num + 1.0) * val + num) + 2.0) + start
}

/// The amplitude and phase shift the elastic eases start from: the amplitude local is 0 on entry, so the
/// `asin` branch is dead in the original too.
fn elastic_amplitude(end: f32, period: f32) -> (f32, f32) {
    let num2 = 0.0f32;
    if num2 == 0.0 || num2 < abs(end) {
        return (end, period / 4.0);
    }
    (num2, period / TAU * asin(end / num2))
}

/// port: LeanTween.easeInElastic
pub fn ease_in_elastic(start: f32, end: f32, mut val: f32, mut overshoot: f32, period: f32) -> f32 {
    let end = end - start;
    if val == 0.0 {
        return start;
    }
    if val == 1.0 {
        return start + end;
    }
    let (num2, num) = elastic_amplitude(end, period);
    if overshoot > 1.0 && val > 0.6 {
        overshoot = 1.0 + (1.0 - val) / 0.4 * (overshoot - 1.0);
    }
    val -= 1.0;
    start - num2 * pow(2.0, 10.0 * val) * sin((val - num) * TAU / period) * overshoot
}

/// port: LeanTween.easeOutElastic
pub fn ease_out_elastic(start: f32, end: f32, val: f32, mut overshoot: f32, period: f32) -> f32 {
    let end = end - start;
    if val == 0.0 {
        return start;
    }
    if val == 1.0 {
        return start + end;
    }
    let (num2, num) = elastic_amplitude(end, period);
    if overshoot > 1.0 && val < 0.4 {
        overshoot = 1.0 + val / 0.4 * (overshoot - 1.0);
    }
    start + end + num2 * pow(2.0, -10.0 * val) * sin((val - num) * TAU / period) * overshoot
}

/// port: LeanTween.easeInOutElastic
pub fn ease_in_out_elastic(start: f32, end: f32, mut val: f32, mut overshoot: f32, period: f32) -> f32 {
    let end = end - start;
    if val == 0.0 {
        return start;
    }
    val /= 0.5;
    if val == 2.0 {
        return start + end;
    }
    let (num2, num) = elastic_amplitude(end, period);
    if overshoot > 1.0 {
        if val < 0.2 {
            overshoot = 1.0 + val / 0.2 * (overshoot - 1.0);
        } else if val > 0.8 {
            overshoot = 1.0 + (1.0 - val) / 0.2 * (overshoot - 1.0);
        }
    }
    if val < 1.0 {
        val -= 1.0;
        return start - 0.5 * (num2 * pow(2.0, 10.0 * val) * sin((val - num) * TAU / period)) * overshoot;
    }
    val -= 1.0;
    end + start + num2 * pow(2.0, -10.0 * val) * sin((val - num) * TAU / period) * 0.5 * overshoot
}
