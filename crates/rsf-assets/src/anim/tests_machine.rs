//! The interpreter on synthetic controllers.

use super::*;
use crate::typed::{BlendNode, Condition, State, StateMachine, Transition};
use std::sync::Arc;

fn leaf(clip: u32) -> BlendNode {
    BlendNode {
        blend_type: 0,
        event: 0,
        event_y: 0,
        children: Vec::new(),
        thresholds: Vec::new(),
        blend_2d: Default::default(),
        direct_events: Vec::new(),
        direct_normalized: false,
        clip,
        duration: 1.0,
        cycle_offset: 0.0,
        mirror: false,
    }
}

fn state(name: &str, tree: Vec<BlendNode>, transitions: Vec<Transition>) -> State {
    State {
        transitions,
        blend_tree_index: vec![0],
        blend_trees: vec![tree],
        name_id: crc32(name),
        path_id: 0,
        full_path_id: crc32(&format!("Base Layer.{name}")),
        tag_id: 0,
        speed_param: 0,
        mirror_param: 0,
        cycle_offset_param: 0,
        time_param: 0,
        speed: 1.0,
        cycle_offset: 0.0,
        ik_on_feet: false,
        write_default_values: true,
        is_loop: false,
        mirror: false,
    }
}

fn to(dest: u32, exit: Option<f32>, conditions: Vec<Condition>, seconds: f32) -> Transition {
    Transition {
        conditions,
        destination: dest,
        full_path_id: 0,
        id: 0,
        user_id: 0,
        duration: seconds,
        offset: 0.0,
        exit_time: exit.unwrap_or(0.0),
        has_exit_time: exit.is_some(),
        has_fixed_duration: true,
        interruption_source: 0,
        ordered_interruption: true,
        can_transition_to_self: false,
    }
}

fn cond(mode: u32, param: &str, threshold: f32) -> Condition {
    Condition { mode, event: crc32(param), threshold, exit_time: 0.0 }
}

fn graph(states: Vec<State>, any: Vec<Transition>, clips: Vec<f32>) -> Arc<Graph> {
    let float = |n: &str| (crc32(n), ParamKind::Float, ParamValue::Float(0.0));
    Arc::new(Graph {
        name: "test".into(),
        layers: vec![LayerDef {
            machine: StateMachine {
                states,
                any_state_transitions: any,
                selectors: Vec::new(),
                default_state: 0,
                synchronized_layer_count: 1,
            },
            default_weight: 1.0,
            blending_mode: 0,
        }],
        params: vec![
            float("speed"),
            (crc32("go"), ParamKind::Trigger, ParamValue::Bool(false)),
        ],
        clip_lengths: clips,
    })
}

fn weights(a: &mut Animator) -> Vec<(u32, f32)> {
    let mut out = Vec::new();
    a.samples(&mut out);
    out.iter().map(|s| (s.clip, (s.weight * 1000.0).round() / 1000.0)).collect()
}

#[test]
fn one_d_weights_interpolate_and_clamp() {
    let w = |v| weights_1d(&[0.0, 1.0, 3.0], v).collect::<Vec<_>>();
    assert_eq!(w(-1.0), vec![(0, 1.0)]);
    assert_eq!(w(2.0), vec![(1, 0.5), (2, 0.5)]);
    assert_eq!(w(9.0), vec![(2, 1.0)]);
    assert_eq!(w(1.0), vec![(1, 1.0)]);
}

#[test]
fn blend_tree_syncs_leaves_and_scales_the_cycle() {
    let mut root = leaf(0);
    root.event = crc32("speed");
    root.children = vec![1, 2];
    root.thresholds = vec![0.0, 2.0];
    let mut slow = leaf(1);
    slow.duration = 2.0;
    let g = graph(vec![state("Loco", vec![root, leaf(0), slow], vec![])], vec![], vec![1.0, 0.5]);
    let mut a = Animator::new(g);
    a.params.set_float(crc32("speed"), 1.5);
    assert_eq!(weights(&mut a), vec![(0, 0.25), (1, 0.75)]);
    // 0.25 x 1 s + 0.75 x (0.5 s x 2) = 1 s per cycle.
    assert!((a.state_length(0, 0) - 1.0).abs() < 1e-6);
    a.step(0.5);
    let mut s = Vec::new();
    a.samples(&mut s);
    assert!((s[0].time - 0.5).abs() < 1e-6 && (s[1].time - 0.25).abs() < 1e-6, "{s:?}");
}

#[test]
fn exit_time_transition_cross_fades_then_settles() {
    let states = vec![
        state("A", vec![leaf(0)], vec![to(1, Some(0.5), vec![], 0.2)]),
        state("B", vec![leaf(1)], vec![]),
    ];
    let mut a = Animator::new(graph(states, vec![], vec![1.0, 1.0]));
    a.step(0.4);
    assert_eq!(a.current(0).map(|p| p.state), Some(0));
    a.step(0.2);
    assert!(a.in_transition(0), "crossed exit time 0.5");
    a.step(0.1);
    assert_eq!(weights(&mut a), vec![(0, 0.5), (1, 0.5)]);
    a.step(0.15);
    assert!(!a.in_transition(0));
    assert_eq!(weights(&mut a), vec![(1, 1.0)]);
}

#[test]
fn exit_times_below_one_recur_each_cycle() {
    assert!(crossed(0.8, 1.1, 0.9));
    assert!(crossed(1.8, 1.95, 0.9));
    assert!(!crossed(1.0, 1.8, 0.9));
    assert!(crossed(1.0, 1.5, 1.5) && !crossed(1.5, 2.6, 1.5), "above 1: once");
}

#[test]
fn trigger_conditions_fire_once_and_are_consumed() {
    let go = vec![cond(1, "go", 0.0)];
    let states = vec![
        state("A", vec![leaf(0)], vec![to(1, None, go.clone(), 0.0)]),
        state("B", vec![leaf(1)], vec![to(0, None, go, 0.0)]),
    ];
    let mut a = Animator::new(graph(states, vec![], vec![1.0, 1.0]));
    a.step(0.1);
    assert_eq!(a.current(0).map(|p| p.state), Some(0));
    a.params.set_trigger(crc32("go"));
    a.step(0.1);
    assert_eq!(a.current(0).map(|p| p.state), Some(1));
    a.step(0.1);
    assert_eq!(a.current(0).map(|p| p.state), Some(1), "trigger consumed");
}

#[test]
fn any_state_transitions_skip_self_and_float_conditions_compare() {
    let states = vec![state("A", vec![leaf(0)], vec![]), state("B", vec![leaf(1)], vec![])];
    let any = vec![to(1, None, vec![cond(3, "speed", 1.0)], 0.0)];
    let mut a = Animator::new(graph(states, any, vec![1.0, 1.0]));
    a.params.set_float(crc32("speed"), 0.5);
    a.step(0.1);
    assert_eq!(a.current(0).map(|p| p.state), Some(0));
    a.params.set_float(crc32("speed"), 2.0);
    a.step(0.1);
    let b = a.current(0);
    a.step(0.1);
    assert_eq!(b.map(|p| p.state), Some(1));
    assert!(a.current(0).map(|p| p.time) > b.map(|p| p.time), "not restarted: no self transition");
}

#[test]
fn script_cross_fade_interrupting_a_fade_freezes_its_blend() {
    let states = (0..3).map(|i| state(["A", "B", "C"][i], vec![leaf(i as u32)], vec![])).collect();
    let g = graph(states, vec![], vec![1.0; 3]);
    let c = g.find_state(0, crc32("C"));
    assert_eq!(c, Some(2));
    assert_eq!(g.find_state(0, crc32("Base Layer.B")), Some(1), "full path hash");
    let mut a = Animator::new(g);
    a.cross_fade(0, 1, 1.0, 0.0, true);
    a.step(0.5);
    a.cross_fade(0, 2, 1.0, 0.25, true);
    a.step(0.5);
    let mut s = Vec::new();
    a.samples(&mut s);
    let total: f32 = s.iter().map(|x| x.weight).sum();
    assert!((total - 1.0).abs() < 1e-5, "{s:?}");
    assert_eq!(s.len(), 3, "A and B frozen at half each, C fading in: {s:?}");
    assert!((s[2].weight - 0.5).abs() < 1e-5 && (s[2].time - 0.75).abs() < 1e-5, "{s:?}");
    a.step(0.6);
    assert_eq!(a.current(0).map(|p| p.state), Some(2));
    assert!(!a.in_transition(0));
}

#[test]
fn deterministic_for_equal_steps() {
    let run = || {
        let states = vec![
            state("A", vec![leaf(0)], vec![to(1, Some(0.9), vec![], 0.25)]),
            state("B", vec![leaf(1)], vec![to(0, Some(0.9), vec![], 0.25)]),
        ];
        let mut a = Animator::new(graph(states, vec![], vec![1.3, 0.7]));
        let mut out = Vec::new();
        for i in 0..500 {
            a.step(1.0 / 60.0 + (i % 7) as f32 * 1e-3);
            a.samples(&mut out);
        }
        out
    };
    assert_eq!(run(), run());
}

#[test]
fn damped_floats_approach_without_overshoot() {
    let (mut v, mut vel) = (0.0, 0.0);
    let mut prev = 0.0;
    for _ in 0..60 {
        v = smooth_damp(v, 2.0, &mut vel, 0.1, 1.0 / 60.0);
        assert!(v >= prev && v <= 2.0, "monotone, no overshoot: {v}");
        prev = v;
    }
    assert!((v - 2.0).abs() < 1e-3, "settled within a second: {v}");
    let mut p = Params::new(&[(7, ParamKind::Float, ParamValue::Float(0.0))]);
    let mut vel = 0.0;
    assert!(p.set_float_damped(7, 1.0, 0.1, 0.05, &mut vel));
    assert!(p.float(7) > 0.0 && p.float(7) < 1.0);
}

#[test]
fn mixer_normalizes_weights_and_aligns_quaternion_signs() {
    let mut m = Mixer::default();
    m.add(3, Property::Position, [2.0, 0.0, 0.0, 0.0], 0.25);
    m.add(3, Property::Position, [6.0, 0.0, 0.0, 0.0], 0.25);
    m.add(3, Property::Rotation, [0.0, 0.0, 0.0, 1.0], 0.5);
    m.add(3, Property::Rotation, [0.0, 0.0, 0.0, -1.0], 0.5);
    assert_eq!(m.get(3, Property::Position), Some(([4.0, 0.0, 0.0, 0.0], 0.5)));
    assert_eq!(m.get(3, Property::Rotation), Some(([0.0, 0.0, 0.0, 1.0], 1.0)));
    assert_eq!(m.get(3, Property::Scale), None);
    m.clear();
    assert_eq!(m.get(3, Property::Position), None);
}
