//! uioracle's `tween` scenarios (TweenGen / TweenKind): LeanTween stepped frame by frame over a few RectTransforms.

use std::cell::RefCell;
use std::rc::Rc;

use rsf_leantween::{Arg, LtDescr, TweenAction};
use rsf_ugui::*;
use serde_json::Value;

use super::tween_ops::do_op;
use super::{float, int};

#[derive(Default)]
pub struct Shared {
    /// Pool slot and id of each tween started, by handle.
    pub started: Vec<(usize, i32)>,
    pub trace: Vec<String>,
    pub cbs: Value,
}

/// `EaseKind.Hex`: every NaN is recorded as one.
pub fn hex(values: &[f32]) -> String {
    values.iter().map(|v| format!("{:08x}", if v.is_nan() { 0x7fc0_0000 } else { v.to_bits() })).collect()
}

pub fn floats(v: &Value) -> Vec<f32> {
    v.as_array().unwrap().iter().map(float).collect()
}

fn param(p: Option<&TweenCallback>) -> String {
    match p {
        None => "-".to_string(),
        Some(TweenCallback::User(tag)) => tag.to_string(),
        Some(other) => panic!("{other:?} as a parameter"),
    }
}

/// `TweenKind.Fire`
fn fire(ui: &mut Ui, shared: &Rc<RefCell<Shared>>, cb: u32, arg: &Arg<TweenCallback>) {
    let args = match arg {
        Arg::None => String::new(),
        Arg::Object(p) => format!("O{}", param(p.as_ref())),
        Arg::Float(v) => format!("f{}", hex(&[*v])),
        Arg::FloatRatio(v, r) => format!("r{}", hex(&[*v, *r])),
        Arg::FloatObject(v, p) => format!("o{}{}", hex(&[*v]), param(Some(p))),
        Arg::Vector2(v) => format!("2{}", hex(v)),
        Arg::Vector3(v) => format!("v{}", hex(v)),
        Arg::Vector3Object(v, p) => format!("w{}{}", hex(v), param(Some(p))),
        Arg::Color(c) => format!("k{}", hex(c)),
        Arg::ColorObject(c, p) => format!("K{}{}", hex(c), param(p.as_ref())),
    };
    shared.borrow_mut().trace.push(format!("c{cb}:{args}"));
    let ops = shared.borrow().cbs.get(cb.to_string()).cloned();
    for op in ops.iter().flat_map(|ops| ops.as_array().unwrap()) {
        do_op(ui, shared, op);
    }
}

fn node(ui: &mut Ui, n: &Value) {
    let a = floats(&n["rt"]);
    let mut rt = RectTransform::default();
    (rt.anchor_min, rt.anchor_max, rt.pivot) = ([a[0], a[1]], [a[2], a[3]], [a[4], a[5]]);
    (rt.size_delta, rt.anchored_position) = ([a[6], a[7]], [a[8], a[9]]);
    let group = n.get("alpha").map(|alpha| Component::new(Kind::CanvasGroup(CanvasGroup { alpha: float(alpha), ..CanvasGroup::default() })));
    let id = ui.add(n.get("parent").map(super::node), rt, group.into_iter().collect());
    ui.set_local_scale3(id, [a[10], a[11], a[12]]);
}

fn action_name(action: TweenAction) -> &'static str {
    match action {
        TweenAction::MoveLocalX => "MOVE_LOCAL_X",
        TweenAction::MoveLocalY => "MOVE_LOCAL_Y",
        TweenAction::MoveLocalZ => "MOVE_LOCAL_Z",
        TweenAction::MoveLocal => "MOVE_LOCAL",
        TweenAction::ScaleX => "SCALE_X",
        TweenAction::ScaleY => "SCALE_Y",
        TweenAction::ScaleZ => "SCALE_Z",
        TweenAction::Scale => "SCALE",
        TweenAction::CanvasGroupAlpha => "CANVASGROUP_ALPHA",
        TweenAction::Color => "COLOR",
        TweenAction::CallbackColor => "CALLBACK_COLOR",
        TweenAction::Callback => "CALLBACK",
        TweenAction::Value3 => "VALUE3",
        TweenAction::CanvasMoveX => "CANVAS_MOVE_X",
        TweenAction::CanvasMoveY => "CANVAS_MOVE_Y",
        TweenAction::CanvasMoveZ => "CANVAS_MOVE_Z",
        TweenAction::CanvasMove => "CANVAS_MOVE",
        TweenAction::CanvasScale => "CANVAS_SCALE",
        TweenAction::CanvasSizeDelta => "CANVAS_SIZEDELTA",
    }
}

/// `TweenKind.Descr`
fn descr(d: &LtDescr<TweenCallback>) -> String {
    let flags = [
        d.toggle, d.use_estimated_time, d.use_frames, d.use_manual_time, d.uses_normal_dt, d.has_initialized, d.has_extra_on_completes, d.on_complete_on_repeat,
        d.on_complete_on_start, d.has_update_callback,
    ];
    let flags: String = flags.iter().map(|&f| if f { '1' } else { '0' }).collect();
    let action = if d.trans.is_some() { action_name(d.action) } else { "-" };
    let scalars = hex(&[d.passed, d.ratio_passed, d.delay, d.time, d.speed, d.direction, d.direction_last, d.overshoot, d.period]);
    let vectors: String = [d.from, d.to, d.diff, d.diff_div2, d.optional.point, d.optional.axis].iter().map(|v| hex(v)).collect();
    format!("{flags}:{}:{action}:{}:{}:{}:{scalars}{vectors}", d.unique_id(), d.loop_type, d.loop_count, d.optional.init_frame_count)
}

/// `TweenKind.Snapshot`
fn snapshot(ui: &Ui, shared: &Rc<RefCell<Shared>>) -> Vec<String> {
    let lt = &ui.tweens.lean_tween;
    let mut pass = vec![format!(
        "s:{}:{}:{}:{}:{}{}",
        lt.tween_max_search,
        lt.start_search,
        lt.global_counter,
        lt.frame_rendered,
        hex(&[lt.dt_estimated, lt.dt_actual, lt.val, lt.dt]),
        hex(&lt.new_vect)
    )];
    for (i, d) in lt.tweens.iter().enumerate().take_while(|&(i, _)| i as i32 <= lt.tween_max_search) {
        pass.push(format!("d{i}:{}", descr(d)));
    }
    for id in 0..ui.nodes.len() {
        let rt = &ui.nodes[id].rt;
        let alpha = ui.nodes[id].components.iter().find_map(|c| if let Kind::CanvasGroup(g) = &c.kind { Some(hex(&[g.alpha])) } else { None });
        let flat = [rt.anchored_position[0], rt.anchored_position[1], rt.size_delta[0], rt.size_delta[1]];
        pass.push(format!("n{id}:{}{}{}{}", hex(&ui.local_scale3(id)), hex(&ui.local_position3(id)), hex(&flat), alpha.unwrap_or_default()));
    }
    pass.append(&mut shared.borrow_mut().trace);
    pass
}

pub fn replay(scenario: &Value) -> Vec<Vec<String>> {
    let pre = &scenario["pre"];
    let mut ui = Ui::new();
    let shared = Rc::new(RefCell::new(Shared { cbs: pre["cbs"].clone(), ..Shared::default() }));
    let hook = Rc::clone(&shared);
    ui.tweens.on_user = Some(Rc::new(move |ui, cb, arg| fire(ui, &hook, cb, arg)));
    if let Some(counter) = pre.get("counter") {
        ui.tweens.lean_tween.global_counter = u32::try_from(counter.as_u64().unwrap()).unwrap();
    }
    for n in pre["nodes"].as_array().unwrap() {
        node(&mut ui, n);
    }
    if let Some(max) = pre.get("max") {
        ui.tweens.lean_tween.init_with(int(max) as usize);
    }
    let mut post = Vec::new();
    for step in scenario["steps"].as_array().unwrap() {
        ui.unscaled_delta_time = float(&step["dt"]);
        ui.tweens.delta_time = step.get("sdt").map_or(ui.unscaled_delta_time, float);
        for op in step["ops"].as_array().unwrap() {
            do_op(&mut ui, &shared, op);
        }
        ui.frame();
        post.push(snapshot(&ui, &shared));
    }
    ui.tweens.on_user = None;
    post
}
