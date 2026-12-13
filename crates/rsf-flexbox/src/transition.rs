//! Facepunch.Flexbox's FlexTransition over LeanTween (rsf-leantween), for the transitions whose object is a
//! FlexElement (padding, gap, min / max size, the element's scale) or a FlexText (its colour). Not ported: the
//! ones on an Image, a CanvasGroup, a Transform or a FlexGraphicTransform (this tree holds none of those; they
//! return no tween, as the original does for an object of another type), PlayPop (FacepunchBehaviour.Invoke).

use std::collections::HashMap;

use rsf_leantween::lean_tween_type::ANIMATION_CURVE;
use rsf_leantween::{Color, Curve, LeanTween, Time, TweenAction, Vec3};

use crate::tree::{Kind, NodeId, Tree, Vec2};

/// `FlexTransition.TransitionProperty`
pub mod transition_property {
    pub const PADDING_LEFT: i32 = 0;
    pub const PADDING_RIGHT: i32 = 1;
    pub const PADDING_TOP: i32 = 2;
    pub const PADDING_BOTTOM: i32 = 3;
    pub const GAP: i32 = 4;
    pub const MIN_WIDTH: i32 = 5;
    pub const MIN_HEIGHT: i32 = 6;
    pub const MAX_WIDTH: i32 = 7;
    pub const MAX_HEIGHT: i32 = 8;
    pub const SCALE_X: i32 = 100;
    pub const SCALE_Y: i32 = 101;
    pub const IMAGE_COLOR: i32 = 102;
    pub const TEXT_COLOR: i32 = 103;
    pub const ROTATION_Z: i32 = 105;
    pub const SCALE_XY: i32 = 106;
    pub const TRANSFORM_TRANSLATE_X: i32 = 200;
    pub const TRANSLATE_Y: i32 = 206;
}

use transition_property::*;

/// `FlexTransition.Definition`
#[derive(Clone, Debug, Default)]
pub struct Definition {
    pub property: i32,
    pub object: Option<NodeId>,
    pub from_float: f32,
    pub to_float: f32,
    pub from_color: Color,
    pub to_color: Color,
    pub duration: f32,
    /// A `LeanTweenType`.
    pub ease: i32,
    pub curve: Option<Curve>,
}

#[derive(Clone, Debug, Default)]
pub struct FlexTransition {
    pub transitions: Vec<Definition>,
    pub play_on_awake: bool,
    pub pending_ids: Vec<i32>,
    pub current_state: bool,
    pub has_switched_state: bool,
}

/// What FlexTransition hands LeanTween: its delegates, and the `object` each is called with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransitionCallback {
    /// The scale tweens' `SetLayoutDirty` on their parameter.
    LayoutDirty,
    Element(NodeId),
    /// `Property(element, property) = newValue; element.SetLayoutDirty()`
    Property(NodeId, i32),
    /// The FlexTransition itself, as the unused parameter.
    This,
    /// `text.color = value` on its parameter.
    TextColor,
    Text(NodeId),
}

/// A flex tree with the FlexTransitions and the LeanTween pool that drive it.
pub struct Transitions {
    pub tree: Tree,
    pub lean_tween: LeanTween<TransitionCallback>,
    pub time: Time,
    pub list: Vec<FlexTransition>,
    scale_z: HashMap<NodeId, f32>,
    text_colors: HashMap<NodeId, Color>,
}

/// port: Color.op_Equality
pub(crate) fn color_eq(lhs: Color, rhs: Color) -> bool {
    let [num, num2, num3, num4] = [0, 1, 2, 3].map(|i| lhs[i] - rhs[i]);
    num * num + num2 * num2 + num3 * num3 + num4 * num4 < 9.999_999_4e-11
}

impl Transitions {
    pub fn new(tree: Tree) -> Self {
        Self { tree, lean_tween: LeanTween::new(), time: Time::default(), list: Vec::new(), scale_z: HashMap::new(), text_colors: HashMap::new() }
    }

    /// The `~LeanTween` object's `Update` for one frame, once `LeanTween.init` has made it.
    pub fn frame(&mut self) {
        self.time.frame_count += 1;
        if self.lean_tween.initialized() {
            rsf_leantween::update(self);
        }
    }

    /// `Transform.localScale`
    pub fn local_scale(&self, id: NodeId) -> Vec3 {
        let local_scale = self.tree.nodes[id].rt.local_scale;
        [local_scale.x, local_scale.y, self.scale_z.get(&id).copied().unwrap_or(1.0)]
    }

    pub(crate) fn set_local_scale(&mut self, id: NodeId, value: Vec3) {
        self.tree.nodes[id].rt.local_scale = Vec2::new(value[0], value[1]);
        self.scale_z.insert(id, value[2]);
    }

    /// `TMP_Text.color` of a FlexText.
    pub fn text_color(&self, id: NodeId) -> Color {
        self.text_colors.get(&id).copied().unwrap_or([1.0; 4])
    }

    /// `TMP_Text.color = value`, as far as the colour: an equal one is not stored.
    pub(crate) fn set_text_color(&mut self, id: NodeId, value: Color) {
        if !color_eq(self.text_color(id), value) {
            self.text_colors.insert(id, value);
        }
    }

    /// `transition.Object as FlexElement`
    fn flex_element(&self, object: Option<NodeId>) -> Option<NodeId> {
        object.filter(|&id| matches!(self.tree.nodes[id].flex.as_ref().map(|flex| &flex.kind), Some(Kind::Element(..))))
    }

    /// port: FlexTransition.Property — None where the original throws NotSupportedException.
    pub(crate) fn property(&mut self, element: NodeId, property: i32) -> Option<&mut f32> {
        let flex = self.tree.nodes[element].flex.as_mut()?;
        let Kind::Element(_, el) = &mut flex.kind else { return None };
        Some(match property {
            PADDING_LEFT => &mut el.padding.left,
            PADDING_RIGHT => &mut el.padding.right,
            PADDING_TOP => &mut el.padding.top,
            PADDING_BOTTOM => &mut el.padding.bottom,
            GAP => &mut el.gap,
            MIN_WIDTH => &mut flex.item.min_width.value,
            MIN_HEIGHT => &mut flex.item.min_height.value,
            MAX_WIDTH => &mut flex.item.max_width.value,
            MAX_HEIGHT => &mut flex.item.max_height.value,
            _ => return None,
        })
    }

    /// port: FlexTransition.Awake
    pub fn awake(&mut self, t: usize) {
        if !self.list[t].has_switched_state {
            self.switch_state(t, false, false);
        }
    }

    /// port: FlexTransition.OnEnable
    pub fn on_enable(&mut self, t: usize) {
        if self.list[t].play_on_awake {
            self.switch_state(t, true, true);
        }
    }

    /// port: FlexTransition.OnDisable
    pub fn on_disable(&mut self, t: usize) {
        if self.list[t].play_on_awake {
            self.switch_state(t, false, false);
        }
    }

    /// port: FlexTransition.SwitchState(bool,bool)
    pub fn switch_state(&mut self, t: usize, enabled: bool, animate: bool) {
        self.list[t].current_state = enabled;
        self.list[t].has_switched_state = true;
        self.run_transitions(t, animate);
    }

    /// port: FlexTransition.SwitchState(bool)
    pub fn switch_state_animated(&mut self, t: usize, enabled: bool) {
        self.switch_state(t, enabled, true);
    }

    /// port: FlexTransition.ToggleState
    pub fn toggle_state(&mut self, t: usize) {
        self.switch_state_animated(t, !self.list[t].current_state);
    }

    /// port: FlexTransition.PlayOneOff
    pub fn play_one_off(&mut self, t: usize) {
        self.list[t].current_state = true;
        self.list[t].has_switched_state = true;
        self.run_transitions(t, true);
    }

    /// The tail SwitchState and PlayOneOff share: cancel what is pending, run every definition.
    fn run_transitions(&mut self, t: usize, animate: bool) {
        if self.list[t].transitions.is_empty() {
            return;
        }
        for pending_id in std::mem::take(&mut self.list[t].pending_ids) {
            rsf_leantween::cancel(self, pending_id, false);
        }
        for i in 0..self.list[t].transitions.len() {
            if let Some(tween) = self.run_transition_impl(t, i, animate) {
                let unique_id = self.lean_tween.tweens[tween].unique_id();
                self.list[t].pending_ids.push(unique_id);
            }
        }
    }

    /// port: FlexTransition.RunTransitionImpl
    fn run_transition_impl(&mut self, t: usize, i: usize, animate: bool) -> Option<usize> {
        let transition = self.list[t].transitions[i].clone();
        let value = if self.list[t].current_state { transition.to_float } else { transition.from_float };
        let tween = match transition.property {
            SCALE_X | SCALE_Y | SCALE_XY => {
                let flex_element = self.flex_element(transition.object)?;
                let mut local_scale = self.local_scale(flex_element);
                if !animate {
                    match transition.property {
                        SCALE_X => local_scale[0] = value,
                        SCALE_Y => local_scale[1] = value,
                        _ => (local_scale[0], local_scale[1]) = (value, value),
                    }
                    self.set_local_scale(flex_element, local_scale);
                    self.tree.set_layout_dirty(flex_element, false);
                    return None;
                }
                let param = Some(TransitionCallback::Element(flex_element));
                match transition.property {
                    SCALE_X | SCALE_Y => {
                        let action = if transition.property == SCALE_X { TweenAction::ScaleX } else { TweenAction::ScaleY };
                        let tween = self.lean_tween.start(flex_element, action, [value, 0.0, 0.0], transition.duration)?;
                        self.lean_tween.tweens[tween].set_on_update_object(TransitionCallback::LayoutDirty, param);
                        tween
                    }
                    _ => {
                        let tween = self.lean_tween.start(flex_element, TweenAction::Scale, [value, value, local_scale[2]], transition.duration)?;
                        self.lean_tween.tweens[tween].set_on_update_vector3_object(TransitionCallback::LayoutDirty, param);
                        tween
                    }
                }
            }
            TEXT_COLOR => {
                let text = transition.object.filter(|&id| matches!(self.tree.nodes[id].flex.as_ref().map(|flex| &flex.kind), Some(Kind::Text(..))))?;
                let color = self.text_color(text);
                let color2 = if self.list[t].current_state { transition.to_color } else { transition.from_color };
                if !animate {
                    self.set_text_color(text, color2);
                    return None;
                }
                let tween = self.lean_tween.value_color(text, color, color2, transition.duration)?;
                self.lean_tween.tweens[tween].set_on_update_param(Some(TransitionCallback::Text(text))).set_on_update_color_object(TransitionCallback::TextColor);
                tween
            }
            IMAGE_COLOR..=ROTATION_Z | TRANSFORM_TRANSLATE_X..=TRANSLATE_Y => return None,
            property => {
                let element = self.flex_element(transition.object)?;
                if !animate {
                    *self.property(element, property)? = value;
                    self.tree.set_layout_dirty(element, false);
                    return None;
                }
                let from = *self.property(element, property)?;
                let tween = self.lean_tween.value(element, from, value, transition.duration)?;
                self.lean_tween.tweens[tween].set_on_update_object(TransitionCallback::Property(element, property), Some(TransitionCallback::This));
                tween
            }
        };
        if transition.ease == ANIMATION_CURVE {
            self.lean_tween.tweens[tween].set_ease_curve(transition.curve);
        } else {
            self.lean_tween.set_ease(tween, transition.ease);
        }
        Some(tween)
    }

    /// port: FlexTransition.GetTransitionTime
    pub fn transition_time(&self, t: usize) -> f32 {
        let mut num = 0.0;
        for definition in &self.list[t].transitions {
            if definition.duration > num {
                num = definition.duration;
            }
        }
        num
    }
}

