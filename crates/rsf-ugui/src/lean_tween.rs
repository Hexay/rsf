//! LeanTween's host (rsf-leantween): what its tweens read and write on this tree, the frame clock, and who
//! its callbacks reach. The transform side is a MODEL mirrored from tools/uioracle/native (`Space`, `World`):
//! docs/client/UI-PORT.md § Native model.

use std::collections::HashMap;
use std::rc::Rc;

use rsf_leantween::{Arg, Curve, Host, LeanTween, Property, Time, Vec3};

use crate::rust_button_tween::GradientTween;
use crate::tree::{CompId, Kind, NodeId, Ui};

/// What a tween calls back.
#[derive(Clone, Debug, PartialEq)]
pub enum TweenCallback {
    /// The embedder's own, or an `object` parameter: handed to [`Tweens::on_user`].
    User(u32),
    /// RustButton's `graphic.color = col`.
    GraphicColor(CompId),
    /// RustButton's gradient lerp.
    Gradient(Rc<GradientTween>),
}

/// Shared, not exclusive: a callback may cancel a tween whose completion calls back again.
pub type TweenHook = Rc<dyn Fn(&mut Ui, u32, &Arg<TweenCallback>)>;

#[derive(Default)]
pub struct Tweens {
    pub lean_tween: LeanTween<TweenCallback>,
    /// `Time.deltaTime` of the frame [`Ui::frame`] runs next.
    pub delta_time: f32,
    /// `Time.frameCount`
    pub frame_count: i32,
    /// `localScale.z` and `localPosition.z` of the nodes that had one set; 1 and 0 otherwise.
    z: HashMap<NodeId, [f32; 2]>,
    pub on_user: Option<TweenHook>,
    /// The AnimationCurves style assets name by index (`StyleAsset.Transition.Curve`).
    pub curves: Vec<Curve>,
}

impl Ui {
    /// The `~LeanTween` object's `Update`, once `LeanTween.init` has made it: after Start, before the coroutines.
    pub(crate) fn lean_tween_frame(&mut self) {
        self.tweens.frame_count += 1;
        if self.tweens.lean_tween.initialized() {
            rsf_leantween::update(self);
        }
    }

    fn z(&self, id: NodeId) -> [f32; 2] {
        self.tweens.z.get(&id).copied().unwrap_or([1.0, 0.0])
    }

    /// `Transform.localScale`
    pub fn local_scale3(&self, id: NodeId) -> Vec3 {
        let local_scale = self.nodes[id].rt.local_scale;
        [local_scale[0], local_scale[1], self.z(id)[0]]
    }

    /// `Transform.localScale = value`
    pub fn set_local_scale3(&mut self, id: NodeId, value: Vec3) {
        self.nodes[id].rt.local_scale = [value[0], value[1]];
        self.tweens.z.entry(id).or_insert([1.0, 0.0])[0] = value[2];
    }

    /// `Transform.localPosition`
    pub fn local_position3(&self, id: NodeId) -> Vec3 {
        let local_position = self.local_position(id);
        [local_position[0], local_position[1], self.z(id)[1]]
    }

    /// `Transform.localPosition = value`
    pub fn set_local_position3(&mut self, id: NodeId, value: Vec3) {
        self.set_local_position(id, [value[0], value[1]]);
        self.tweens.z.entry(id).or_insert([1.0, 0.0])[1] = value[2];
    }

    /// port: RectTransform.get_anchoredPosition3D
    pub fn anchored_position3d(&self, id: NodeId) -> Vec3 {
        let anchored_position = self.nodes[id].rt.anchored_position;
        [anchored_position[0], anchored_position[1], self.local_position3(id)[2]]
    }

    /// port: RectTransform.set_anchoredPosition3D
    pub fn set_anchored_position3d(&mut self, id: NodeId, value: Vec3) {
        self.set_anchored_position(id, [value[0], value[1]]);
        let mut local_position = self.local_position3(id);
        local_position[2] = value[2];
        self.set_local_position3(id, local_position);
    }

    fn canvas_group(&self, node: NodeId) -> CompId {
        *self.components_where(node, |kind| matches!(kind, Kind::CanvasGroup(_))).first().expect("GetComponent<CanvasGroup>() is null")
    }
}

impl Host for Ui {
    type Callback = TweenCallback;

    fn lean_tween(&mut self) -> &mut LeanTween<TweenCallback> {
        &mut self.tweens.lean_tween
    }

    // Nothing here destroys an object.
    fn exists(&self, _trans: usize) -> bool {
        true
    }

    fn time(&self) -> Time {
        Time { delta_time: self.tweens.delta_time, unscaled_delta_time: self.unscaled_delta_time, frame_count: self.tweens.frame_count }
    }

    fn get(&mut self, trans: usize, property: Property) -> Vec3 {
        match property {
            Property::LocalPosition => self.local_position3(trans),
            Property::LocalScale => self.local_scale3(trans),
            Property::AnchoredPosition3D => self.anchored_position3d(trans),
            Property::SizeDelta => {
                let size_delta = self.nodes[trans].rt.size_delta;
                [size_delta[0], size_delta[1], 0.0]
            }
            Property::CanvasGroupAlpha => [self.canvas_group_alpha(self.canvas_group(trans)), 0.0, 0.0],
        }
    }

    fn set(&mut self, trans: usize, property: Property, value: Vec3) {
        match property {
            Property::LocalPosition => self.set_local_position3(trans, value),
            Property::LocalScale => self.set_local_scale3(trans, value),
            Property::AnchoredPosition3D => self.set_anchored_position3d(trans, value),
            Property::SizeDelta => self.set_size_delta(trans, [value[0], value[1]]),
            Property::CanvasGroupAlpha => self.canvas_group_set_alpha(self.canvas_group(trans), value[0]),
        }
    }

    fn call(&mut self, callback: TweenCallback, arg: Arg<TweenCallback>) {
        match (callback, &arg) {
            (TweenCallback::User(id), _) => {
                if let Some(hook) = self.tweens.on_user.clone() {
                    hook(self, id, &arg);
                }
            }
            (TweenCallback::GraphicColor(graphic), Arg::Color(col)) => self.graphic_set_color(graphic, *col),
            (TweenCallback::Gradient(captured), Arg::Float(t)) => self.rust_button_gradient_tween_update(&captured, *t),
            (callback, _) => panic!("{callback:?} called with {arg:?}"),
        }
    }
}
