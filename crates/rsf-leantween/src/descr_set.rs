//! LTDescr's option setters, chained as the original's are.

use crate::descr::{Curve, Ease, LtDescr, TweenAction, Vec3, lean_tween_type, sub};

const EASES: [Ease; 31] = [
    Ease::Linear, Ease::OutQuad, Ease::InQuad, Ease::InOutQuad, Ease::InCubic, Ease::OutCubic, Ease::InOutCubic, Ease::InQuart, Ease::OutQuart,
    Ease::InOutQuart, Ease::InQuint, Ease::OutQuint, Ease::InOutQuint, Ease::InSine, Ease::OutSine, Ease::InOutSine, Ease::InExpo, Ease::OutExpo,
    Ease::InOutExpo, Ease::InCirc, Ease::OutCirc, Ease::InOutCirc, Ease::InBounce, Ease::OutBounce, Ease::InOutBounce, Ease::InBack, Ease::OutBack,
    Ease::InOutBack, Ease::InElastic, Ease::OutElastic, Ease::InOutElastic,
];

impl<C> LtDescr<C> {
    /// port: LTDescr.setAxis
    pub fn set_axis(&mut self, axis: Vec3) -> &mut Self {
        self.optional.axis = axis;
        self
    }

    /// port: LTDescr.setDelay
    pub fn set_delay(&mut self, delay: f32) -> &mut Self {
        self.delay = delay;
        self
    }

    /// port: LTDescr.setEase(LeanTweenType) — `punch` / `shake`: the two static curves.
    /// port: LTDescr.setEaseLinear
    /// port: LTDescr.setEaseSpring
    /// port: LTDescr.setEaseInQuad
    /// port: LTDescr.setEaseOutQuad
    /// port: LTDescr.setEaseInOutQuad
    /// port: LTDescr.setEaseInCubic
    /// port: LTDescr.setEaseOutCubic
    /// port: LTDescr.setEaseInOutCubic
    /// port: LTDescr.setEaseInQuart
    /// port: LTDescr.setEaseOutQuart
    /// port: LTDescr.setEaseInOutQuart
    /// port: LTDescr.setEaseInQuint
    /// port: LTDescr.setEaseOutQuint
    /// port: LTDescr.setEaseInOutQuint
    /// port: LTDescr.setEaseInSine
    /// port: LTDescr.setEaseOutSine
    /// port: LTDescr.setEaseInOutSine
    /// port: LTDescr.setEaseInExpo
    /// port: LTDescr.setEaseOutExpo
    /// port: LTDescr.setEaseInOutExpo
    /// port: LTDescr.setEaseInCirc
    /// port: LTDescr.setEaseOutCirc
    /// port: LTDescr.setEaseInOutCirc
    /// port: LTDescr.setEaseInBounce
    /// port: LTDescr.setEaseOutBounce
    /// port: LTDescr.setEaseInOutBounce
    /// port: LTDescr.setEaseInBack
    /// port: LTDescr.setEaseOutBack
    /// port: LTDescr.setEaseInOutBack
    /// port: LTDescr.setEaseInElastic
    /// port: LTDescr.setEaseOutElastic
    /// port: LTDescr.setEaseInOutElastic
    pub fn set_ease(&mut self, ease_type: i32, punch: &Curve, shake: &Curve) -> &mut Self {
        match ease_type {
            lean_tween_type::PUNCH => return self.set_ease_on_static_curve(punch),
            lean_tween_type::EASE_SHAKE => return self.set_ease_on_static_curve(shake),
            lean_tween_type::EASE_SPRING => self.ease_method = Ease::Spring,
            1..=31 => self.ease_method = EASES[(ease_type - 1) as usize],
            _ => self.ease_method = Ease::Linear,
        }
        self
    }

    /// port: LTDescr.setEasePunch
    /// port: LTDescr.setEaseShake
    fn set_ease_on_static_curve(&mut self, curve: &Curve) -> &mut Self {
        self.optional.animation_curve = Some(curve.clone());
        self.to[0] += self.from[0];
        self.ease_method = Ease::OnCurve;
        self
    }

    /// port: LTDescr.setEase(AnimationCurve) — `None`: a null curve, which the original throws on at the first step.
    pub fn set_ease_curve(&mut self, ease_curve: Option<Curve>) -> &mut Self {
        self.optional.animation_curve = ease_curve;
        self.ease_method = Ease::OnCurve;
        self
    }

    /// port: LTDescr.setOvershoot
    pub fn set_overshoot(&mut self, overshoot: f32) -> &mut Self {
        self.overshoot = overshoot;
        self
    }

    /// port: LTDescr.setPeriod
    pub fn set_period(&mut self, period: f32) -> &mut Self {
        self.period = period;
        self
    }

    /// port: LTDescr.setTo(Vector3)
    pub fn set_to(&mut self, to: Vec3) -> &mut Self {
        self.to = to;
        if self.has_initialized {
            self.diff = sub(to, self.from);
        }
        self
    }

    /// port: LTDescr.setDiff
    pub fn set_diff(&mut self, diff: Vec3) -> &mut Self {
        self.diff = diff;
        self
    }

    /// port: LTDescr.setHasInitialized
    pub fn set_has_initialized(&mut self, has: bool) -> &mut Self {
        self.has_initialized = has;
        self
    }

    /// port: LTDescr.setId
    pub(crate) fn set_id(&mut self, id: u32, global_counter: u32) -> &mut Self {
        self.id = id;
        self.counter = global_counter;
        self
    }

    /// port: LTDescr.setPassed
    pub fn set_passed(&mut self, passed: f32) -> &mut Self {
        self.passed = passed;
        self
    }

    /// port: LTDescr.setTime
    pub fn set_time(&mut self, time: f32) -> &mut Self {
        let num = self.passed / self.time;
        self.passed = time * num;
        self.time = time;
        self
    }

    /// port: LTDescr.setSpeed
    pub fn set_speed(&mut self, speed: f32) -> &mut Self {
        self.speed = speed;
        if self.has_initialized {
            self.init_speed();
        }
        self
    }

    /// port: LTDescr.setRepeat
    pub fn set_repeat(&mut self, repeat: i32) -> &mut Self {
        self.loop_count = repeat;
        if (repeat > 1 && self.loop_type == lean_tween_type::ONCE) || (repeat < 0 && self.loop_type == lean_tween_type::ONCE) {
            self.loop_type = lean_tween_type::CLAMP;
        }
        if matches!(self.action, TweenAction::Callback | TweenAction::CallbackColor) {
            self.set_on_complete_on_repeat(true);
        }
        self
    }

    /// port: LTDescr.setLoopType
    pub fn set_loop_type(&mut self, loop_type: i32) -> &mut Self {
        self.loop_type = loop_type;
        self
    }

    /// port: LTDescr.setUseEstimatedTime
    /// port: LTDescr.setIgnoreTimeScale
    pub fn set_use_estimated_time(&mut self, use_estimated_time: bool) -> &mut Self {
        self.use_estimated_time = use_estimated_time;
        self.uses_normal_dt = false;
        self
    }

    /// port: LTDescr.setUseFrames
    pub fn set_use_frames(&mut self, use_frames: bool) -> &mut Self {
        self.use_frames = use_frames;
        self.uses_normal_dt = false;
        self
    }

    /// port: LTDescr.setUseManualTime
    pub fn set_use_manual_time(&mut self, use_manual_time: bool) -> &mut Self {
        self.use_manual_time = use_manual_time;
        self.uses_normal_dt = false;
        self
    }

    /// port: LTDescr.setLoopCount
    pub fn set_loop_count(&mut self, loop_count: i32) -> &mut Self {
        self.loop_type = lean_tween_type::CLAMP;
        self.loop_count = loop_count;
        self
    }

    /// port: LTDescr.setLoopOnce
    pub fn set_loop_once(&mut self) -> &mut Self {
        self.loop_type = lean_tween_type::ONCE;
        self
    }

    /// port: LTDescr.setLoopClamp()
    pub fn set_loop_clamp(&mut self) -> &mut Self {
        self.loop_type = lean_tween_type::CLAMP;
        if self.loop_count == 0 {
            self.loop_count = -1;
        }
        self
    }

    /// port: LTDescr.setLoopClamp(int) — gotcha: the count alone; the loop type stays.
    pub fn set_loop_clamp_count(&mut self, loops: i32) -> &mut Self {
        self.loop_count = loops;
        self
    }

    /// port: LTDescr.setLoopPingPong()
    pub fn set_loop_ping_pong(&mut self) -> &mut Self {
        self.loop_type = lean_tween_type::PING_PONG;
        if self.loop_count == 0 {
            self.loop_count = -1;
        }
        self
    }

    /// port: LTDescr.setLoopPingPong(int)
    pub fn set_loop_ping_pong_count(&mut self, loops: i32) -> &mut Self {
        self.loop_type = lean_tween_type::PING_PONG;
        self.loop_count = if loops == -1 { loops } else { loops.wrapping_mul(2) };
        self
    }

    /// port: LTDescr.setPoint
    pub fn set_point(&mut self, point: Vec3) -> &mut Self {
        self.optional.point = point;
        self
    }

    /// port: LTDescr.setOnCompleteOnRepeat
    pub fn set_on_complete_on_repeat(&mut self, is_on: bool) -> &mut Self {
        self.on_complete_on_repeat = is_on;
        self
    }

    /// port: LTDescr.setOnCompleteOnStart
    pub fn set_on_complete_on_start(&mut self, is_on: bool) -> &mut Self {
        self.on_complete_on_start = is_on;
        self
    }

    /// port: LTDescr.setDirection — gotcha: the guard reads the tween's own direction, so a paused tween only
    /// warns (`false`: the original logged that warning).
    pub fn set_direction(&mut self, direction: f32) -> bool {
        if self.direction != -1.0 && self.direction != 1.0 {
            return false;
        }
        if self.direction != direction && self.has_initialized {
            self.direction = direction;
        }
        true
    }
}
