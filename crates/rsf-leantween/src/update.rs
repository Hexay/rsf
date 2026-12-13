//! The managed update loop and what it reaches outside LeanTween: the host's objects, clock and callbacks.
//! Statics are host state, so every entry takes the host and reaches the pool through it: a callback may
//! start or cancel tweens while the loop runs, as in the original.

use rsf_unity::mathf;

use crate::descr::{Color, TweenAction, Vec3, lean_tween_type, scale, sub};
pub use crate::host::{Arg, Host, Property, Time};
use crate::tween::LeanTween;

/// port: LeanTween.Update
/// port: LeanTween.update
pub fn update<H: Host>(host: &mut H) {
    let time = host.time();
    let lt = host.lean_tween();
    if lt.frame_rendered == time.frame_count {
        return;
    }
    lt.init();
    lt.dt_estimated = if lt.dt_estimated < 0.0 { 0.0 } else { time.unscaled_delta_time };
    lt.dt_actual = time.delta_time;
    let mut max_tween_reached = 0;
    let mut finished = Vec::new();
    let mut i = 0;
    while i as i32 <= host.lean_tween().tween_max_search && i < host.lean_tween().max_tweens {
        if host.lean_tween().tweens[i].toggle {
            max_tween_reached = i as i32;
            if update_internal(host, i, time.frame_count) {
                finished.push((i, host.lean_tween().tweens[i].unique_id()));
            }
        }
        i += 1;
    }
    let lt = host.lean_tween();
    lt.tween_max_search = max_tween_reached;
    lt.frame_rendered = time.frame_count;
    for (j, id) in finished {
        let lt = host.lean_tween();
        if lt.tweens[j].unique_id() != id {
            continue;
        }
        lt.remove_tween(j);
        let (has_extra_on_completes, trans) = (lt.tweens[j].has_extra_on_completes, lt.tweens[j].trans);
        if has_extra_on_completes && trans.is_some_and(|trans| host.exists(trans)) {
            call_on_completes(host, j);
        }
    }
}

/// port: LTDescr.updateInternal
fn update_internal<H: Host>(host: &mut H, i: usize, frame_count: i32) -> bool {
    let lt = host.lean_tween();
    let descr = &mut lt.tweens[i];
    let num = descr.direction;
    if descr.uses_normal_dt {
        lt.dt = lt.dt_actual;
    } else if descr.use_estimated_time {
        lt.dt = lt.dt_estimated;
    } else if descr.use_frames {
        lt.dt = if descr.optional.init_frame_count != 0 { 1.0 } else { 0.0 };
        descr.optional.init_frame_count = frame_count;
    } else if descr.use_manual_time {
        lt.dt = lt.dt_manual;
    }
    if !(descr.delay <= 0.0 && num != 0.0) {
        descr.delay -= lt.dt;
        return false;
    }
    let Some(trans) = descr.trans else { return true };
    let has_initialized = descr.has_initialized;
    if !host.exists(trans) {
        return true;
    }
    if !has_initialized {
        init(host, i, trans);
    }
    let lt = host.lean_tween();
    let descr = &mut lt.tweens[i];
    lt.dt *= num;
    descr.passed += lt.dt;
    if descr.passed > descr.time {
        descr.passed = descr.time;
    }
    descr.ratio_passed = descr.passed / descr.time;
    // gotcha: onStart may have cancelled this tween and started another in its slot; the original throws on a null `trans`.
    let trans = descr.trans.unwrap_or(trans);
    ease_internal(host, i, trans);
    if host.lean_tween().tweens[i].has_update_callback {
        call_on_update(host, i);
    }
    let descr = &mut host.lean_tween().tweens[i];
    if !(if num > 0.0 { descr.passed >= descr.time } else { descr.passed <= 0.0 }) {
        return false;
    }
    descr.loop_count = descr.loop_count.wrapping_sub(1);
    if descr.loop_type == lean_tween_type::PING_PONG {
        descr.direction = 0.0 - num;
    } else {
        descr.passed = mathf::EPSILON;
    }
    if descr.loop_count == 0 {
        return true;
    }
    let done = descr.loop_type == lean_tween_type::ONCE;
    if !done && descr.on_complete_on_repeat && descr.has_extra_on_completes {
        call_on_completes(host, i);
    }
    done
}

/// port: LTDescr.init — `useFrames` stamps the frame the tween started on.
fn init<H: Host>(host: &mut H, i: usize, trans: usize) {
    let frame_count = host.time().frame_count;
    let descr = &mut host.lean_tween().tweens[i];
    descr.has_initialized = true;
    descr.uses_normal_dt = !descr.use_estimated_time && !descr.use_manual_time && !descr.use_frames;
    if descr.use_frames {
        descr.optional.init_frame_count = frame_count;
    }
    if descr.time <= 0.0 {
        descr.time = mathf::EPSILON;
    }
    init_internal(host, i, trans);
    let descr = &mut host.lean_tween().tweens[i];
    descr.diff = sub(descr.to, descr.from);
    descr.diff_div2 = scale(descr.diff, 0.5);
    if let Some(on_start) = descr.optional.on_start.clone() {
        host.call(on_start, Arg::None);
    }
    if host.lean_tween().tweens[i].on_complete_on_start {
        call_on_completes(host, i);
    }
    let descr = &mut host.lean_tween().tweens[i];
    if descr.speed >= 0.0 {
        descr.init_speed();
    }
}

/// port: LTDescr.setFrom(Vector3)
/// port: LTDescr.setFrom(float)
pub fn set_from<H: Host>(host: &mut H, tween: usize, from: Vec3) {
    if let Some(trans) = host.lean_tween().tweens[tween].trans.filter(|&trans| host.exists(trans)) {
        init(host, tween, trans);
    }
    host.lean_tween().tweens[tween].store_from(from);
}

/// The `initInternal` delegate each `set<Action>` installs.
fn init_internal<H: Host>(host: &mut H, i: usize, trans: usize) {
    use TweenAction::*;
    let action = host.lean_tween().tweens[i].action;
    let (property, axis) = match action {
        MoveLocalX | MoveLocalY | MoveLocalZ | MoveLocal => (Property::LocalPosition, action as usize - MoveLocalX as usize),
        ScaleX | ScaleY | ScaleZ | Scale => (Property::LocalScale, action as usize - ScaleX as usize),
        CanvasScale => (Property::LocalScale, 3),
        CanvasMoveX | CanvasMoveY | CanvasMoveZ | CanvasMove => (Property::AnchoredPosition3D, action as usize - CanvasMoveX as usize),
        CanvasSizeDelta => (Property::SizeDelta, 3),
        CanvasGroupAlpha => (Property::CanvasGroupAlpha, 0),
        // A UI object has no Renderer for `setColor`'s lookups to find.
        Color | Callback | Value3 => return,
        CallbackColor => {
            host.lean_tween().tweens[i].diff = [1.0, 0.0, 0.0];
            return;
        }
    };
    let value = host.get(trans, property);
    let descr = &mut host.lean_tween().tweens[i];
    if axis == 3 {
        descr.from = value;
    } else {
        descr.from[0] = value[axis];
    }
}

/// port: LTDescr.tweenColor
fn tween_color<C>(lt: &LeanTween<C>, i: usize, val: f32) -> Color {
    let descr = &lt.tweens[i];
    let (point, axis) = (descr.optional.point, descr.optional.axis);
    let vector = sub(point, axis);
    let num = descr.to[1] - descr.from[1];
    [axis[0] + vector[0] * val, axis[1] + vector[1] * val, axis[2] + vector[2] * val, descr.from[1] + num * val]
}

/// The `easeInternal` delegate each `set<Action>` installs.
/// port: LTDescr.setMoveLocalX
/// port: LTDescr.setMoveLocalY
/// port: LTDescr.setMoveLocalZ
/// port: LTDescr.setMoveLocal
/// port: LTDescr.setScaleX
/// port: LTDescr.setScaleY
/// port: LTDescr.setScaleZ
/// port: LTDescr.setScale()
/// port: LTDescr.setCanvasGroupAlpha
/// port: LTDescr.setColor — the Renderer and SpriteRenderer writes: a UI object has neither.
/// port: LTDescr.setCallbackColor
/// port: LTDescr.setCallback
/// port: LTDescr.callback
/// port: LTDescr.setValue3
/// port: LTDescr.setCanvasMoveX
/// port: LTDescr.setCanvasMoveY
/// port: LTDescr.setCanvasMoveZ
/// port: LTDescr.setCanvasMove
/// port: LTDescr.setCanvasScale
/// port: LTDescr.setCanvasSizeDelta
fn ease_internal<H: Host>(host: &mut H, i: usize, trans: usize) {
    use TweenAction::*;
    let lt = host.lean_tween();
    let eased = lt.tweens[i].ease(&mut lt.val);
    let action = lt.tweens[i].action;
    let (property, axis) = match action {
        MoveLocalX | MoveLocalY | MoveLocalZ => (Property::LocalPosition, action as usize - MoveLocalX as usize),
        ScaleX | ScaleY | ScaleZ => (Property::LocalScale, action as usize - ScaleX as usize),
        CanvasMoveX | CanvasMoveY | CanvasMoveZ => (Property::AnchoredPosition3D, action as usize - CanvasMoveX as usize),
        MoveLocal | Scale => {
            lt.new_vect = eased;
            return host.set(trans, if action == MoveLocal { Property::LocalPosition } else { Property::LocalScale }, eased);
        }
        CanvasMove => return host.set(trans, Property::AnchoredPosition3D, eased),
        CanvasScale => return host.set(trans, Property::LocalScale, eased),
        CanvasSizeDelta => return host.set(trans, Property::SizeDelta, eased),
        CanvasGroupAlpha => return host.set(trans, Property::CanvasGroupAlpha, [eased[0], 0.0, 0.0]),
        Callback | Value3 => {
            lt.new_vect = eased;
            lt.val = eased[0];
            return;
        }
        Color | CallbackColor => {
            lt.new_vect = eased;
            lt.val = eased[0];
            let color = tween_color(lt, i, lt.val);
            let optional = &lt.tweens[i].optional;
            if lt.dt != 0.0 && let Some(on_update_color) = optional.on_update_color.clone() {
                host.call(on_update_color, Arg::Color(color));
            } else if lt.dt != 0.0 && let Some(on_update_color_object) = optional.on_update_color_object.clone() {
                let param = optional.on_update_param.clone();
                host.call(on_update_color_object, Arg::ColorObject(color, param));
            }
            return;
        }
    };
    let mut value = host.get(trans, property);
    value[axis] = eased[0];
    host.set(trans, property, value);
}

/// port: LTDescrOptional.callOnUpdate
fn call_on_update<H: Host>(host: &mut H, i: usize) {
    let lt = host.lean_tween();
    let (val, ratio_passed) = (lt.val, lt.tweens[i].ratio_passed);
    if let Some(on_update_float) = lt.tweens[i].optional.on_update_float.clone() {
        host.call(on_update_float, Arg::Float(val));
    }
    let lt = host.lean_tween();
    let (optional, new_vect) = (lt.tweens[i].optional.clone(), lt.new_vect);
    if let Some(on_update_float_ratio) = optional.on_update_float_ratio {
        host.call(on_update_float_ratio, Arg::FloatRatio(val, ratio_passed));
    } else if let Some(on_update_float_object) = optional.on_update_float_object {
        if let Some(param) = optional.on_update_param {
            host.call(on_update_float_object, Arg::FloatObject(val, param));
        }
    } else if let Some(on_update_vector3_object) = optional.on_update_vector3_object {
        if let Some(param) = optional.on_update_param {
            host.call(on_update_vector3_object, Arg::Vector3Object(new_vect, param));
        }
    } else if let Some(on_update_vector3) = optional.on_update_vector3 {
        host.call(on_update_vector3, Arg::Vector3(new_vect));
    } else if let Some(on_update_vector2) = optional.on_update_vector2 {
        host.call(on_update_vector2, Arg::Vector2([new_vect[0], new_vect[1]]));
    }
}

/// port: LTDescr.callOnCompletes
pub(crate) fn call_on_completes<H: Host>(host: &mut H, i: usize) {
    let optional = &host.lean_tween().tweens[i].optional;
    if let Some(on_complete) = optional.on_complete.clone() {
        host.call(on_complete, Arg::None);
    } else if let Some(on_complete_object) = optional.on_complete_object.clone() {
        let param = optional.on_complete_param.clone();
        host.call(on_complete_object, Arg::Object(param));
    }
}
