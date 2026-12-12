//! Controller interpreter against the install's animal controllers (`--ignored`); each test
//! returns early without an install.

use super::tests_install::{TestResult, rig};
use super::*;
use crate::typed::{AnimationClip, Animator, AnimatorController, Transition};
use crate::{Library, Located, Resolver, catalog, install};
use std::sync::Arc;

const ANIMALS: [&str; 6] = [
    "agents/bear/bear.prefab",
    "agents/wolf/wolf2.prefab",
    "agents/boar/boar.prefab",
    "agents/stag/stag.prefab",
    "agents/chicken/chicken.prefab",
    "agents/bear/polarbear.prefab",
];

fn with_controllers(
    f: &mut dyn FnMut(&str, &Resolver<'_>, Located<'_>, &AnimatorController<'_>) -> TestResult,
) -> TestResult {
    let Some(dir) = install::client_bundles() else {
        eprintln!("skipped: no client install");
        return Ok(());
    };
    let lib = Library::open_dir(&dir)?;
    let res = Resolver::new(&lib);
    let cat = catalog::build(&res);
    for s in ANIMALS {
        let Some((path, at)) = cat.entries.iter().find(|(p, _)| p.ends_with(s)) else {
            eprintln!("{s}: not in the catalog");
            continue;
        };
        let r = rig(&res, *at)?;
        let a: Animator = res.typed(r.animator)?;
        let ctl_at = res.resolve(r.animator.section, a.controller)?.ok_or("controller")?;
        let ctl: AnimatorController = res.typed(ctl_at)?;
        f(path, &res, ctl_at, &ctl)?;
    }
    Ok(())
}

fn clip_names(res: &Resolver<'_>, at: Located<'_>, ctl: &AnimatorController<'_>) -> Vec<String> {
    ctl.clips
        .iter()
        .map(|c| match res.resolve(at.section, *c).ok().flatten() {
            Some(a) => res.typed::<AnimationClip>(a).map_or("?".into(), |c| {
                format!("{} {:.2}s{}", c.name, c.muscle.stop_time - c.muscle.start_time,
                    if c.muscle.loop_time { " loop" } else { "" })
            }),
            None => "?".into(),
        })
        .collect()
}

fn describe(ctl: &AnimatorController<'_>, names: &[u32], t: &Transition) -> String {
    let name = |id: u32| ctl.name_of(id).map_or(format!("#{id:08x}"), str::to_string);
    let dest = names.get(t.destination as usize).map_or(format!("dest {}", t.destination), |&n| name(n));
    let conds: Vec<String> = t
        .conditions
        .iter()
        .map(|c| format!("{} m{} {}", name(c.event), c.mode, c.threshold))
        .collect();
    format!(
        "-> {dest} [{}] exit {}{} dur {}{} off {} int {}{}{}",
        conds.join(", "),
        t.exit_time,
        if t.has_exit_time { "" } else { "(off)" },
        t.duration,
        if t.has_fixed_duration { "s" } else { "n" },
        t.offset,
        t.interruption_source,
        if t.ordered_interruption { " ordered" } else { "" },
        if t.can_transition_to_self { " self" } else { "" },
    )
}

fn clip_lengths(res: &Resolver<'_>, at: Located<'_>, ctl: &AnimatorController<'_>) -> Vec<f32> {
    ctl.clips
        .iter()
        .map(|c| {
            let clip = res.resolve(at.section, *c).ok().flatten();
            clip.and_then(|a| res.typed::<AnimationClip>(a).ok())
                .map_or(0.0, |c| c.muscle.stop_time - c.muscle.start_time)
        })
        .collect()
}

fn total_weight(a: &mut super::Animator) -> f32 {
    let mut s = Vec::new();
    a.samples(&mut s);
    s.iter().map(|s| s.weight).sum()
}

/// Locomotion blends by walkSpeed; every other state, cross-faded into as a montage, plays
/// out and returns to Locomotion through its exit-time transition.
#[test]
#[ignore = "needs the Rust client install"]
fn animal_controllers_run() -> TestResult {
    with_controllers(&mut |path, res, at, ctl| {
        let graph = Arc::new(Graph::from_typed(ctl, clip_lengths(res, at, ctl)));
        let loco = graph.find_state(0, crc32("Locomotion")).ok_or("no Locomotion")?;
        let mut a = super::Animator::new(graph.clone());
        assert_eq!(a.current(0).map(|p| p.state), Some(loco), "{path}");
        for v in [0.0, 0.5, 1.5, 3.0, 9.0] {
            a.params.set_float(crc32("walkSpeed"), v);
            a.step(0.1);
            assert!((total_weight(&mut a) - 1.0).abs() < 1e-4, "{path} walkSpeed {v}");
        }
        let states = graph.layers[0].machine.states.len();
        let mut longest: f32 = 0.0;
        for s in (0..states).filter(|&s| s != loco) {
            let mut a = super::Animator::new(graph.clone());
            a.cross_fade(0, s, 0.1, 0.0, true);
            let speed = graph.state(0, s).speed;
            let limit = a.state_length(0, s) / speed + 1.0;
            let mut t = 0.0;
            while t < limit && !(a.current(0).map(|p| p.state) == Some(loco) && !a.in_transition(0)) {
                a.step(1.0 / 30.0);
                assert!((total_weight(&mut a) - 1.0).abs() < 1e-4, "{path} state {s} at {t}");
                t += 1.0 / 30.0;
            }
            assert_eq!(a.current(0).map(|p| p.state), Some(loco), "{path}: state {s} never returned");
            longest = longest.max(t);
        }
        eprintln!("{path}: {states} states, every montage back in Locomotion within {longest:.2}s");
        Ok(())
    })
}

/// Prints each animal controller's parameters, states, trees and transitions.
#[test]
#[ignore = "needs the Rust client install"]
fn dump_animal_controllers() -> TestResult {
    with_controllers(&mut |path, res, at, ctl| {
        let clips = clip_names(res, at, ctl);
        let name = |id: u32| ctl.name_of(id).map_or(format!("#{id:08x}"), str::to_string);
        eprintln!("{path}: {} layers {}", ctl.name, ctl.layers.len());
        for v in &ctl.values {
            eprintln!("  param {} kind {} idx {}", name(v.id), v.kind, v.index);
        }
        eprintln!("  defaults floats {:?} bools {:?} ints {:?}", ctl.defaults.floats, ctl.defaults.bools, ctl.defaults.ints);
        for (li, l) in ctl.layers.iter().enumerate() {
            let sm = &ctl.state_machines[l.state_machine as usize];
            let ids: Vec<u32> = sm.states.iter().map(|s| s.name_id).collect();
            eprintln!("  layer {li} default state {} selectors {}", sm.default_state, sm.selectors.len());
            for t in &sm.any_state_transitions {
                eprintln!("    ANY {}", describe(ctl, &ids, t));
            }
            for (si, s) in sm.states.iter().enumerate() {
                eprintln!(
                    "    [{si}] {} full #{:08x} speed {}{} loop {} wd {} cyc {} tree {:?}",
                    name(s.name_id), s.full_path_id, s.speed,
                    if s.speed_param != 0 { format!(" x{}", name(s.speed_param)) } else { String::new() },
                    s.is_loop, s.write_default_values, s.cycle_offset, s.blend_tree_index
                );
                for tree in &s.blend_trees {
                    for (ni, n) in tree.iter().enumerate() {
                        if n.children.is_empty() {
                            eprintln!("        n{ni} leaf {} dur {}", clips.get(n.clip as usize).map_or("-", |s| s.as_str()), n.duration);
                        } else {
                            eprintln!("        n{ni} type {} by {} kids {:?} thr {:?}", n.blend_type, name(n.event), n.children, n.thresholds);
                        }
                    }
                }
                for t in &s.transitions {
                    eprintln!("      {}", describe(ctl, &ids, t));
                }
            }
        }
        Ok(())
    })
}
