//! A `tween` scenario's ops and descr setters (TweenOps.cs). A handle `h` names a started tween, modulo how
//! many there are; with none the op is skipped.

use std::cell::RefCell;
use std::rc::Rc;

use rsf_leantween::{Curve, TweenAction, Vec3};
use rsf_ugui::*;
use serde_json::Value;

use super::tween::{Shared, floats};
use super::{flag, float, int, node};

fn v3(a: &[f32]) -> Vec3 {
    [a[0], a[1], a[2]]
}

fn color(a: &[f32]) -> [f32; 4] {
    [a[0], a[1], a[2], a[3]]
}

fn cb(v: &Value) -> TweenCallback {
    TweenCallback::User(u32::try_from(v.as_u64().unwrap()).unwrap())
}

/// `TweenKind.Do`
pub fn do_op(ui: &mut Ui, shared: &Rc<RefCell<Shared>>, op: &Value) {
    let handle = match op.get("h") {
        Some(_) if shared.borrow().started.is_empty() => return,
        Some(h) => Some(shared.borrow().started[int(h) as usize % shared.borrow().started.len()]),
        None => None,
    };
    let (slot, id) = handle.unwrap_or((0, 0));
    let complete = || flag(&op["c"]);
    let trace = |line: String| shared.borrow_mut().trace.push(line);
    match op["op"].as_str().unwrap() {
        "start" => {
            let slot = start(ui, op).expect("the pool is full: the original throws");
            shared.borrow_mut().started.push((slot, ui.tweens.lean_tween.tweens[slot].unique_id()));
            for s in op["set"].as_array().unwrap() {
                set(ui, slot, s);
            }
        }
        "set" => {
            for s in op["set"].as_array().unwrap() {
                set(ui, slot, s);
            }
        }
        "cancel" => rsf_leantween::cancel(ui, id, complete()),
        "cancelNode" => rsf_leantween::cancel_object(ui, node(&op["n"]), complete()),
        "cancelAll" => rsf_leantween::cancel_all(ui, complete()),
        "pause" => ui.tweens.lean_tween.pause(id),
        "resume" => ui.tweens.lean_tween.resume(id),
        "pauseAll" => ui.tweens.lean_tween.pause_all(),
        "resumeAll" => ui.tweens.lean_tween.resume_all(),
        "update" => rsf_leantween::update(ui),
        "manual" => ui.tweens.lean_tween.dt_manual = float(&op["v"]),
        "tweening" => trace(format!("q{}", u8::from(ui.tweens.lean_tween.is_tweening(id)))),
        "descr" => {
            // The found descr's own id, not its slot: a slot never used answers to id 0.
            let lt = &ui.tweens.lean_tween;
            trace(format!("D{}", lt.descr(id).map_or("-".to_string(), |slot| (lt.tweens[slot].unique_id() & 0xFFFF).to_string())));
        }
        "running" => trace(format!("R{}", ui.tweens.lean_tween.tweens_running())),
        other => panic!("tween op {other}"),
    }
}

/// `TweenKind.Start`
fn start(ui: &mut Ui, op: &Value) -> Option<usize> {
    use TweenAction::*;
    let n = node(&op["n"]);
    let a = floats(&op["a"]);
    let t = float(&op["t"]);
    let lt = &mut ui.tweens.lean_tween;
    let x = |a: &[f32]| [a[0], 0.0, 0.0];
    match op["k"].as_str().unwrap() {
        "value" => lt.value(n, a[0], a[1], t),
        "value3" => lt.value3(n, v3(&a), v3(&a[3..]), t),
        "valueColor" => lt.value_color(n, color(&a), color(&a[4..]), t),
        "color" => lt.color(n, color(&a), t),
        "alpha" => lt.start(n, CanvasGroupAlpha, x(&a), t),
        "scale" => lt.start(n, Scale, v3(&a), t),
        "scaleX" => lt.start(n, ScaleX, x(&a), t),
        "scaleY" => lt.start(n, ScaleY, x(&a), t),
        "scaleZ" => lt.start(n, ScaleZ, x(&a), t),
        "moveLocal" => lt.start(n, MoveLocal, v3(&a), t),
        "moveLocalX" => lt.start(n, MoveLocalX, x(&a), t),
        "moveLocalY" => lt.start(n, MoveLocalY, x(&a), t),
        "moveLocalZ" => lt.start(n, MoveLocalZ, x(&a), t),
        "move" => lt.start(n, CanvasMove, v3(&a), t),
        "moveX" => lt.start(n, CanvasMoveX, x(&a), t),
        "moveY" => lt.start(n, CanvasMoveY, x(&a), t),
        "moveZ" => lt.start(n, CanvasMoveZ, x(&a), t),
        "canvasScale" => lt.start(n, CanvasScale, v3(&a), t),
        "size" => lt.start(n, CanvasSizeDelta, [a[0], a[1], 0.0], t),
        "delayed" => lt.delayed_call(n, t, cb(&op["cb"])),
        other => panic!("tween start {other}"),
    }
}

/// `TweenKind.Set`
fn set(ui: &mut Ui, slot: usize, s: &Value) {
    let f = || float(&s[1]);
    let i = || int(&s[1]);
    let b = || flag(&s[1]);
    let v = || v3(&floats(&s[1]));
    let p = || s.get(2).map(cb);
    let null_or = |v: &Value| if v.is_null() { None } else { Some(cb(v)) };
    let name = s[0].as_str().unwrap();
    match name {
        "ease" => return ui.tweens.lean_tween.set_ease(slot, i()),
        "from" => return rsf_leantween::set_from(ui, slot, v()),
        "fromF" => return rsf_leantween::set_from(ui, slot, [f(), 0.0, 0.0]),
        _ => {}
    }
    let d = &mut ui.tweens.lean_tween.tweens[slot];
    match name {
        "curve" => {
            let keys: Curve = s[1].as_array().unwrap().iter().map(|k| <[f32; 4]>::try_from(floats(k)).unwrap()).collect();
            d.set_ease_curve(Some(keys))
        }
        "delay" => d.set_delay(f()),
        "overshoot" => d.set_overshoot(f()),
        "period" => d.set_period(f()),
        "to" => d.set_to(v()),
        "diff" => d.set_diff(v()),
        "passed" => d.set_passed(f()),
        "time" => d.set_time(f()),
        "speed" => d.set_speed(f()),
        "repeat" => d.set_repeat(i()),
        "loopType" => d.set_loop_type(i()),
        "loopCount" => d.set_loop_count(i()),
        "loopOnce" => d.set_loop_once(),
        "loopClamp" => d.set_loop_clamp(),
        "loopClampN" => d.set_loop_clamp_count(i()),
        "loopPingPong" => d.set_loop_ping_pong(),
        "loopPingPongN" => d.set_loop_ping_pong_count(i()),
        "ignoreTimeScale" | "estimated" => d.set_use_estimated_time(b()),
        "frames" => d.set_use_frames(b()),
        "manual" => d.set_use_manual_time(b()),
        "onCompleteOnRepeat" => d.set_on_complete_on_repeat(b()),
        "onCompleteOnStart" => d.set_on_complete_on_start(b()),
        "hasInitialized" => d.set_has_initialized(b()),
        "point" => d.set_point(v()),
        "axis" => d.set_axis(v()),
        "direction" => {
            assert!(d.set_direction(f()), "the original logs a warning here");
            d
        }
        "fromColor" => d.set_from_color(color(&floats(&s[1]))),
        "pause" => d.pause(),
        "resume" => d.resume(),
        "onUpdate" => d.set_on_update(cb(&s[1])),
        "onUpdateRatio" => d.set_on_update_ratio(cb(&s[1])),
        "onUpdateObject" => d.set_on_update_object(cb(&s[1]), p()),
        "onUpdateVector2" => d.set_on_update_vector2(cb(&s[1]), p()),
        "onUpdateVector3" => d.set_on_update_vector3(cb(&s[1]), p()),
        "onUpdateVector3Object" => d.set_on_update_vector3_object(cb(&s[1]), p()),
        "onUpdateColor" => d.set_on_update_color(cb(&s[1])),
        "onUpdateColorObject" => d.set_on_update_color_object(cb(&s[1])),
        "onUpdateParam" => d.set_on_update_param(null_or(&s[1])),
        "onComplete" => d.set_on_complete(cb(&s[1])),
        "onCompleteObject" => d.set_on_complete_object(cb(&s[1]), p()),
        "onCompleteParam" => d.set_on_complete_param(null_or(&s[1])),
        "onStart" => d.set_on_start(cb(&s[1])),
        "none" => d,
        other => panic!("descr setter {other}"),
    };
}
