//! What LeanTween reaches outside itself: the host's objects, clock and callbacks.

use crate::descr::{Color, Vec3};
use crate::tween::LeanTween;

/// What a tween reads at its start and writes each step, on its `trans` object.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Property {
    /// `Transform.localPosition`
    LocalPosition,
    /// `Transform.localScale`
    LocalScale,
    /// `RectTransform.anchoredPosition3D`
    AnchoredPosition3D,
    /// `RectTransform.sizeDelta`; z reads 0 and is dropped on write.
    SizeDelta,
    /// `GetComponent<CanvasGroup>().alpha`, in x.
    CanvasGroupAlpha,
}

/// A callback's arguments, by the delegate slot that fired.
#[derive(Clone, Debug, PartialEq)]
pub enum Arg<C> {
    /// `onStart`, `onComplete`
    None,
    /// `onCompleteObject(onCompleteParam)`
    Object(Option<C>),
    Float(f32),
    FloatRatio(f32, f32),
    FloatObject(f32, C),
    Vector2([f32; 2]),
    Vector3(Vec3),
    Vector3Object(Vec3, C),
    Color(Color),
    ColorObject(Color, Option<C>),
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Time {
    pub delta_time: f32,
    pub unscaled_delta_time: f32,
    pub frame_count: i32,
}

pub trait Host {
    type Callback: Clone;

    fn lean_tween(&mut self) -> &mut LeanTween<Self::Callback>;

    /// `trans != null`: the object has not been destroyed.
    fn exists(&self, trans: usize) -> bool;

    fn time(&self) -> Time;

    fn get(&mut self, trans: usize, property: Property) -> Vec3;

    fn set(&mut self, trans: usize, property: Property, value: Vec3);

    fn call(&mut self, callback: Self::Callback, arg: Arg<Self::Callback>);
}

