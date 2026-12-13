//! The value types and enums a tween is described with.

use std::sync::Arc;

pub type Vec3 = [f32; 3];

/// r, g, b, a.
pub type Color = [f32; 4];

/// An AnimationCurve's keys `[time, value, inTangent, outTangent]`, in time order.
pub type Curve = Arc<[[f32; 4]]>;

/// `TweenAction`, the ones ported.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TweenAction {
    #[default]
    MoveLocalX,
    MoveLocalY,
    MoveLocalZ,
    MoveLocal,
    ScaleX,
    ScaleY,
    ScaleZ,
    Scale,
    CanvasGroupAlpha,
    Color,
    CallbackColor,
    Callback,
    Value3,
    CanvasMoveX,
    CanvasMoveY,
    CanvasMoveZ,
    CanvasMove,
    CanvasScale,
    CanvasSizeDelta,
}

/// What `easeMethod` points at.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Ease {
    #[default]
    Linear,
    OutQuad,
    InQuad,
    InOutQuad,
    InCubic,
    OutCubic,
    InOutCubic,
    InQuart,
    OutQuart,
    InOutQuart,
    InQuint,
    OutQuint,
    InOutQuint,
    InSine,
    OutSine,
    InOutSine,
    InExpo,
    OutExpo,
    InOutExpo,
    InCirc,
    OutCirc,
    InOutCirc,
    InBounce,
    OutBounce,
    InOutBounce,
    InBack,
    OutBack,
    InOutBack,
    InElastic,
    OutElastic,
    InOutElastic,
    Spring,
    /// `tweenOnCurve`: an animation curve, punch or shake.
    OnCurve,
}

/// `LeanTweenType` values as the serialized fields hold them.
pub mod lean_tween_type {
    pub const LINEAR: i32 = 1;
    pub const EASE_SPRING: i32 = 32;
    pub const EASE_SHAKE: i32 = 33;
    pub const PUNCH: i32 = 34;
    pub const ONCE: i32 = 35;
    pub const CLAMP: i32 = 36;
    pub const PING_PONG: i32 = 37;
    pub const ANIMATION_CURVE: i32 = 38;
}

