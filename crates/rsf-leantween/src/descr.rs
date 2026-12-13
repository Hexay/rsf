//! LTDescr: one pooled tween's state and the setters that need nothing but it. A callback is a host value
//! `C` (update.rs); `setFrom`, which may run the tween's init, is `update::set_from`.

use rsf_unity::mathf;

pub use crate::types::{Color, Curve, Ease, TweenAction, Vec3, lean_tween_type};

/// `LTDescrOptional`. gotcha: `reset` leaves `axis`, `on_update_color_object` and `on_update_param` as the
/// slot's last tween had them.
#[derive(Clone, Debug)]
pub struct Optional<C> {
    pub animation_curve: Option<Curve>,
    pub init_frame_count: i32,
    pub point: Vec3,
    pub axis: Vec3,
    pub on_update_float: Option<C>,
    pub on_update_float_ratio: Option<C>,
    pub on_update_float_object: Option<C>,
    pub on_update_vector2: Option<C>,
    pub on_update_vector3: Option<C>,
    pub on_update_vector3_object: Option<C>,
    pub on_update_color: Option<C>,
    pub on_update_color_object: Option<C>,
    pub on_complete: Option<C>,
    pub on_complete_object: Option<C>,
    pub on_complete_param: Option<C>,
    pub on_update_param: Option<C>,
    pub on_start: Option<C>,
}

impl<C> Default for Optional<C> {
    fn default() -> Self {
        Self {
            animation_curve: None,
            init_frame_count: 0,
            point: [0.0; 3],
            axis: [0.0; 3],
            on_update_float: None,
            on_update_float_ratio: None,
            on_update_float_object: None,
            on_update_vector2: None,
            on_update_vector3: None,
            on_update_vector3_object: None,
            on_update_color: None,
            on_update_color_object: None,
            on_complete: None,
            on_complete_object: None,
            on_complete_param: None,
            on_update_param: None,
            on_start: None,
        }
    }
}

impl<C> Optional<C> {
    /// port: LTDescrOptional.reset
    fn reset(&mut self) {
        self.animation_curve = None;
        self.on_update_float = None;
        self.on_update_float_ratio = None;
        self.on_update_vector2 = None;
        self.on_update_vector3 = None;
        self.on_update_float_object = None;
        self.on_update_vector3_object = None;
        self.on_update_color = None;
        self.on_complete = None;
        self.on_complete_object = None;
        self.on_complete_param = None;
        self.on_start = None;
        self.point = [0.0; 3];
        self.init_frame_count = 0;
    }
}

/// `LTDescr`. Not held: `useRecursion`, `spriteRen`, `destroyOnComplete`, `lastVal`, `scale`, the GUI / path
/// / sprite fields (their tween types are not ported).
#[derive(Clone, Debug)]
pub struct LtDescr<C> {
    pub toggle: bool,
    pub use_estimated_time: bool,
    pub use_frames: bool,
    pub use_manual_time: bool,
    pub uses_normal_dt: bool,
    pub has_initialized: bool,
    pub has_extra_on_completes: bool,
    pub on_complete_on_repeat: bool,
    pub on_complete_on_start: bool,
    pub ratio_passed: f32,
    pub passed: f32,
    pub delay: f32,
    pub time: f32,
    pub speed: f32,
    pub(crate) id: u32,
    pub loop_count: i32,
    pub counter: u32,
    pub direction: f32,
    pub direction_last: f32,
    pub overshoot: f32,
    pub period: f32,
    pub trans: Option<usize>,
    pub from: Vec3,
    pub to: Vec3,
    pub diff: Vec3,
    pub diff_div2: Vec3,
    pub action: TweenAction,
    /// A `LeanTweenType`: `once`, `clamp` and `pingPong` are the ones read.
    pub loop_type: i32,
    pub has_update_callback: bool,
    pub ease_method: Ease,
    pub optional: Optional<C>,
}

impl<C> Default for LtDescr<C> {
    fn default() -> Self {
        Self {
            toggle: false,
            use_estimated_time: false,
            use_frames: false,
            use_manual_time: false,
            uses_normal_dt: false,
            has_initialized: false,
            has_extra_on_completes: false,
            on_complete_on_repeat: false,
            on_complete_on_start: false,
            ratio_passed: 0.0,
            passed: 0.0,
            delay: 0.0,
            time: 0.0,
            speed: 0.0,
            id: 0,
            loop_count: 0,
            counter: 0,
            direction: 0.0,
            direction_last: 0.0,
            overshoot: 0.0,
            period: 0.0,
            trans: None,
            from: [0.0; 3],
            to: [0.0; 3],
            diff: [0.0; 3],
            diff_div2: [0.0; 3],
            action: TweenAction::default(),
            loop_type: 0,
            has_update_callback: false,
            ease_method: Ease::Linear,
            optional: Optional::default(),
        }
    }
}

pub(crate) fn sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub(crate) fn scale(a: Vec3, d: f32) -> Vec3 {
    [a[0] * d, a[1] * d, a[2] * d]
}

impl<C> LtDescr<C> {
    /// port: LTDescr.get_uniqueId
    /// port: LTDescr.get_id
    pub fn unique_id(&self) -> i32 {
        (self.id | (self.counter << 16)) as i32
    }

    /// port: LTDescr.reset
    pub fn reset(&mut self) {
        self.toggle = true;
        self.uses_normal_dt = true;
        self.trans = None;
        (self.passed, self.delay) = (0.0, 0.0);
        self.has_update_callback = false;
        self.use_estimated_time = false;
        self.use_frames = false;
        self.has_initialized = false;
        self.on_complete_on_repeat = false;
        self.on_complete_on_start = false;
        self.use_manual_time = false;
        self.has_extra_on_completes = false;
        self.loop_type = lean_tween_type::ONCE;
        self.loop_count = 0;
        (self.direction, self.direction_last, self.overshoot) = (1.0, 1.0, 1.0);
        self.period = 0.3;
        self.speed = -1.0;
        self.ease_method = Ease::Linear;
        (self.from, self.to) = ([0.0; 3], [0.0; 3]);
        self.optional.reset();
    }

    /// port: LTDescr.setFromColor
    pub fn set_from_color(&mut self, col: Color) -> &mut Self {
        self.from = [0.0, col[3], 0.0];
        self.diff = [1.0, 0.0, 0.0];
        self.optional.axis = [col[0], col[1], col[2]];
        self
    }

    /// port: LTDescr.pause
    pub fn pause(&mut self) -> &mut Self {
        if self.direction != 0.0 {
            self.direction_last = self.direction;
            self.direction = 0.0;
        }
        self
    }

    /// port: LTDescr.resume
    pub fn resume(&mut self) -> &mut Self {
        self.direction = self.direction_last;
        self
    }

    /// `setFrom` past its init: update::set_from.
    pub(crate) fn store_from(&mut self, from: Vec3) {
        self.from = from;
        self.diff = sub(self.to, self.from);
        self.diff_div2 = scale(self.diff, 0.5);
    }

    /// port: LTDescr.initSpeed — the path and spline tweens are not ported.
    pub(crate) fn init_speed(&mut self) {
        let d = sub(self.to, self.from);
        self.time = mathf::sqrt(d[0] * d[0] + d[1] * d[1] + d[2] * d[2]) / self.speed;
    }
}
