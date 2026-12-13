//! `drop-spike <answers> [--case NAME] [--trace] [--masses] [--sweep-ground N]`: replays every
//! DropOracle case (research/physx-spike.md) in PhysX 4.1.2 under a few setup variants and compares
//! each step's pose and velocities against vanilla's, bit for bit. `--masses` prints vanilla's
//! read-back mass frame next to PhysX's computed one; `--sweep-ground N` nudges the ground rotation
//! by up to ±N ulp per component and lists offsets that move the first differing step.
//! `world@` cases build the statics from `--map` / `--library` (defaults: build 26139947's).
//! `--contacts`: per-step contact reports against the oracle's (rsf_physx::contacts);
//! `--partners N` / `--free-ids N`: scene-history knobs (rsf_physx::batch).

use rsf_physx::oracle::{self, Case, hex};
use rsf_physx::replay::{self, BASE_FLAGS, Mass, Setup, first_diff, flat};
use rsf_physx::statics::{self, TerrainOpts, WorldSrc};
use rsf_physx::{IGNORED_COUNTED, IGNORED_SUPPRESS, State, body_flag, check, contacts, local_pose, pile, scene_flag};


/// `--partners N` / `--free-ids N` (rsf_physx::batch), set once in main.
static SCENE_HISTORY: std::sync::OnceLock<(u32, u32)> = std::sync::OnceLock::new();

fn base() -> Setup {
    let (partners, free_ids) = SCENE_HISTORY.get().copied().unwrap_or_default();
    Setup { partners, free_ids, ..Setup::default() }
}

fn variants() -> Vec<(&'static str, Setup)> {
    let d = base();
    vec![
        ("pcm+ccd", d.clone()),
        ("readback-mass", Setup { mass: Mass::Readback, ..d.clone() }),
        ("unrounded", Setup { world_round: false, ..d.clone() }),
        ("unrounded+rb", Setup { world_round: false, mass: Mass::Readback, ..d.clone() }),
        ("dyn=ccd+spec", Setup { ccd_dynamic: body_flag::ENABLE_CCD | body_flag::ENABLE_SPECULATIVE_CCD, ..d.clone() }),
        ("dyn=spec", Setup { ccd_dynamic: body_flag::ENABLE_SPECULATIVE_CCD, ..d.clone() }),
        ("dyn=ccd+fric", Setup { ccd_dynamic: body_flag::ENABLE_CCD | body_flag::ENABLE_CCD_FRICTION, ..d.clone() }),
        ("dyn=none", Setup { ccd_dynamic: 0, ..d.clone() }),
        ("sat+ccd", Setup { flags: scene_flag::ENABLE_CCD, ..d.clone() }),
        ("avg-point", Setup { flags: BASE_FLAGS | scene_flag::ENABLE_AVERAGE_POINT, ..d.clone() }),
        ("no-resweep", Setup { flags: BASE_FLAGS | scene_flag::DISABLE_CCD_RESWEEP, ..d.clone() }),
        ("scale-max", Setup { scale_mode: 1, ..d.clone() }),
        ("scale-min", Setup { scale_mode: 2, ..d.clone() }),
        ("no-contact-cache", Setup { flags: BASE_FLAGS | (1 << 8), ..d.clone() }),
        ("ccdthr 1e-4", Setup { ccd_threshold: 1e-4, ..d.clone() }),
        ("ccdthr 0.01", Setup { ccd_threshold: 0.01, ..d.clone() }),
        ("ccdthr 0.05", Setup { ccd_threshold: 0.05, ..d.clone() }),
        ("ccdthr 0.1", Setup { ccd_threshold: 0.1, ..d.clone() }),
        ("ccd-passes4", Setup { ccd_max_passes: 4, ..d.clone() }),
        ("pcm+ccd+det", Setup { flags: BASE_FLAGS | scene_flag::ENABLE_ENHANCED_DETERMINISM, ..d.clone() }),
        ("fric-every-iter", Setup { flags: BASE_FLAGS | scene_flag::ENABLE_FRICTION_EVERY_ITERATION, ..d.clone() }),
        ("fot 0.01", Setup { friction: (0.01, 0.025), ..d.clone() }),
        ("fot 0.1", Setup { friction: (0.1, 0.025), ..d.clone() }),
        ("fcd 0.01", Setup { friction: (0.04, 0.01), ..d.clone() }),
        ("fcd 0.05", Setup { friction: (0.04, 0.05), ..d.clone() }),
        ("pcm+ccd+stab", Setup { flags: BASE_FLAGS | scene_flag::ENABLE_STABILIZATION, ..d }),
    ]
}

fn dist(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| (x - y).powi(2)).sum::<f32>().sqrt()
}

fn report(case: &Case, name: &str, ours: &[State], trace: bool) {
    let n = case.states.len();
    let mut max_err = 0.0f32;
    let last = first_diff(case, ours).map_or(40, |(k, _)| k + 3);
    for k in 0..n {
        let (a, b) = (case.states[k], flat(&ours[k]));
        max_err = max_err.max(dist(&a[0..3], &b[0..3]));
        if trace && k <= last && k + 8 >= last {
            println!("  {k:3} van p {:?} q {:?} v {:?} w {:?} sl {}", &a[0..3], &a[3..7], &a[7..10], &a[10..13], case.sleeping[k]);
            println!("      our p {:?} q {:?} v {:?} w {:?} sl {}", &b[0..3], &b[3..7], &b[7..10], &b[10..13], ours[k].sleeping);
        }
    }
    let vs = case.sleeping.iter().position(|&s| s);
    let os = ours.iter().position(|s| s.sleeping == 1);
    let (a, b) = (case.states[n - 1], flat(&ours[n - 1]));
    let rot = (0..4).map(|i| a[3 + i] * b[3 + i]).sum::<f32>().abs().min(1.0).acos().to_degrees() * 2.0;
    let first = first_diff(case, ours).map_or("none (bit-exact)".into(), |(k, u)| format!("step {k} (max {u} ulp)"));
    println!(
        "{:14} {:14} first diff {:24} end {:.3e} m {:6.2}°  max {:.3e} m  sleep van {:?} ours {:?}",
        case.name, name, first, dist(&a[0..3], &b[0..3]), rot, max_err, vs, os
    );
}

fn hexes(v: &[f32]) -> String {
    v.iter().map(|f| format!("{:08x}", f.to_bits())).collect::<Vec<_>>().join(" ")
}

fn masses(case: &Case, bounce: f32) -> Result<(), String> {
    let (world, id) = replay::build(case, &base(), bounce, &[])?;
    let m = world.mass_frame(id);
    let b = &case.body;
    println!("  vanilla  m {:08x} I {} com {} rot {}", b.mass.to_bits(), hexes(&b.inertia), hexes(&b.com), hexes(&b.inertia_rot));
    println!("  computed m {:08x} I {} com {} rot {}", m.mass.to_bits(), hexes(&m.inertia), hexes(&m.com_pose[..3]), hexes(&m.com_pose[3..]));
    for scale_mode in 0..3 {
        let (world, id) = replay::build(case, &Setup { scale_mode, ..base() }, bounce, &[])?;
        for (k, i) in world.inertia_candidates(id, b.mass).iter().enumerate() {
            let hit = i.iter().zip(&b.inertia).all(|(x, y)| x.to_bits() == y.to_bits());
            println!("  scale {scale_mode} candidate {k} I {}{}", hexes(i), if hit { "  == vanilla" } else { "" });
        }
    }
    Ok(())
}

/// Per `local_pose::Compose`: the computed mass frame against vanilla's read-back.
fn coms(case: &Case, bounce: f32) -> Result<(), String> {
    let b = &case.body;
    println!("  vanilla  com {} I {} rot {} wcom {}", hexes(&b.com), hexes(&b.inertia), hexes(&b.inertia_rot), b.world_com.map_or("-".into(), |w| hexes(&w)));
    let s0 = case.states[0];
    let (p, q) = ([s0[0], s0[1], s0[2]], [s0[3], s0[4], s0[5], s0[6]]);
    for how in local_pose::ALL {
        let meshes = replay::meshes(&case.colliders)?;
        let mut shapes = replay::shapes(&case.colliders, &meshes, None, 0)?;
        for s in &mut shapes {
            let c = local_pose::candidate(how, p, q, [s.pose[0], s.pose[1], s.pose[2]]);
            s.pose[..3].copy_from_slice(&c);
        }
        let (mut world, _) = replay::build(case, &base(), bounce, &[])?;
        let body = rsf_physx::Body { mass: b.mass, compute_mass: 1, ..rsf_physx::Body::kinematic() };
        let id = world.add_dynamic([p[0], p[1], p[2], q[0], q[1], q[2], q[3]], &shapes, &rsf_physx::Body { body_flags: 0, ..body })?;
        let m = world.mass_frame(id);
        let eq = |a: &[f32], v: &[f32]| a.iter().zip(v).all(|(x, y)| x.to_bits() == y.to_bits());
        let (c, i, r) = (eq(&m.com_pose[..3], &b.com), eq(&m.inertia, &b.inertia), eq(&m.com_pose[3..], &b.inertia_rot));
        println!(
            "  {:10} com {} I {} rot {}  {}{}{}",
            format!("{how:?}"), hexes(&m.com_pose[..3]), hexes(&m.inertia), hexes(&m.com_pose[3..]),
            if c { "com==" } else { "com!=" }, if i { " I==" } else { " I!=" }, if r { " rot==" } else { " rot!=" }
        );
    }
    Ok(())
}

fn step_ulp(x: f32, d: i32) -> f32 {
    let mut v = x;
    for _ in 0..d.abs() {
        v = if d > 0 { v.next_up() } else { v.next_down() };
    }
    v
}

fn sweep_ground(case: &Case, n: i32, bounce: f32, dt: f32) -> Result<(), String> {
    let start = replay::run(case, &base(), bounce, dt, &[])?;
    let k0 = first_diff(case, &start).map_or(usize::MAX, |d| d.0);
    let q = case.ground.q;
    for d in 0..(2 * n + 1).pow(4) {
        let off: Vec<i32> = (0..4).map(|i| (d / (2 * n + 1).pow(i)) % (2 * n + 1) - n).collect();
        let gq = [0, 1, 2, 3].map(|i| step_ulp(q[i], off[i]));
        let ours = replay::run(case, &Setup { ground_q: Some(gq), ..base() }, bounce, dt, &[])?;
        let k = first_diff(case, &ours).map_or(usize::MAX, |d| d.0);
        if k > k0 {
            println!("  ground q {:?} ulp -> first diff {}", off, if k == usize::MAX { "none".into() } else { k.to_string() });
        }
    }
    Ok(())
}

/// A `prefab:` ground: the box plus the entity's colliders from the library (kinematic where
/// vanilla's `nrb` says so; none were, 2026-11-10).
fn prefab_case(case: &Case, src: &WorldSrc, collides: [u32; 32], bounce: f32, dt: f32, trace: bool) -> Result<(), String> {
    println!("  rigidbodies (has, kinematic) {:?}", case.ncol_rb);
    check::entities(case, src);
    let mut st = vec![statics::ground_box(case, None)];
    st.extend(statics::entity_actors(case, src, &|_| true));
    let ours = replay::run(case, &Setup { collides, ..base() }, bounce, dt, &st)?;
    report(case, "prefab", &ours, trace);
    Ok(())
}

/// Each step where the body's pair set changes: counted number, then partners (`kind` 1 trigger,
/// 2 suppressed marker).
fn print_pairs(trail: &[(u32, Vec<rsf_physx::Pair>)], st: &[statics::StaticActor]) {
    let mut last = None;
    for (k, (counted, ps)) in trail.iter().enumerate() {
        let names: Vec<String> = ps
            .iter()
            .map(|p| {
                let what = st.get(p.partner.wrapping_sub(1) as usize).map_or("dynamic", |a| a.what.as_str());
                if p.kind == 0 { what.to_string() } else { format!("[{}] {what}", ["", "trigger", "marker"][p.kind as usize % 3]) }
            })
            .collect();
        if last.as_ref() != Some(&(*counted, names.clone())) {
            println!("    step {k:3} counted {counted}: {}", names.join("; "));
            last = Some((*counted, names));
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "--layout") {
        let mut l = rsf_physx::ids::layout();
        l.extend(rsf_physx::core_probe::layout());
        println!("{}", l.iter().map(|o| o.to_string()).collect::<Vec<_>>().join(","));
        return;
    }
    // --constraint-layout: tools/truth/src/PxIds.cs RSF_PX_CLAYOUT (cpp/constraint_ids.cpp order)
    if args.first().is_some_and(|a| a == "--constraint-layout") {
        println!("{}", rsf_physx::ids::constraint_layout().iter().map(|o| o.to_string()).collect::<Vec<_>>().join(","));
        return;
    }
    let path = args.first().expect("usage: drop-spike <answers> [--case NAME] [--trace] [--masses] [--sweep-ground N]");
    let opt = |k: &str| args.iter().position(|a| a == k).map(|i| args.get(i + 1).cloned().unwrap_or_default());
    let num = |k: &str| opt(k).map_or(0, |v| v.parse().expect("a count"));
    SCENE_HISTORY.set((num("--partners"), num("--free-ids"))).unwrap();
    let only = opt("--case");
    let trace = args.iter().any(|a| a == "--trace");
    let text = std::fs::read_to_string(path).expect("read answers");
    let answers = oracle::parse(&text).expect("parse answers");
    let setting = |k: &str| answers.settings.get(k).cloned().unwrap_or_default();
    let float = |k: &str| hex(setting(k).split('(').next().unwrap_or("")).unwrap_or(f32::NAN);
    let (bounce, dt) = (float("Physics.bounceThreshold"), float("Time.fixedDeltaTime"));
    println!("bounceThreshold {bounce} fixedDeltaTime {dt} gravity {}", setting("Physics.gravity"));
    let mut world: Option<WorldSrc> = None;
    for case in answers.cases.iter().filter(|c| only.as_ref().is_none_or(|o| *o == c.name)) {
        let b = &case.body;
        println!(
            "== {} {} on {} ({}): mass {} com {:?} damp {}/{} {} colliders {}",
            case.name, case.body_spec, case.ground_spec, case.prefab, b.mass, b.com, b.linear_damping, b.angular_damping, b.ccd,
            case.colliders.iter().map(|c| format!("{}{}", c.kind, if c.enabled && !c.trigger { "" } else { "(off)" })).collect::<Vec<_>>().join(",")
        );
        let r = if args.iter().any(|a| a == "--contacts") {
            // Needs RSF_PX_CONTACTS=1 and an oracle run with RSF_DROP_CONTACTS=1 (rsf_physx::contacts).
            if case.surface.is_some() {
                let src = world.get_or_insert_with(|| {
                    let (map, lib) = (opt("--map").unwrap_or(statics::MAP.into()), opt("--library").unwrap_or(statics::LIBRARY.into()));
                    WorldSrc::load(&map, &lib, &opt("--stringpool").unwrap_or(statics::STRINGPOOL.into())).expect("load the world")
                });
                let setup = Setup { collides: statics::matrix(&answers.settings), ignored: IGNORED_SUPPRESS, ..base() };
                statics::for_case(case, src, u32::MAX, TerrainOpts::default()).and_then(|st| contacts::run(case, &setup, bounce, dt, &st))
            } else {
                contacts::run(case, &base(), bounce, dt, &[])
            }
        } else if args.iter().any(|a| a == "--masses") {
            masses(case, bounce)
        } else if args.iter().any(|a| a == "--com") {
            coms(case, bounce)
        } else if let Some(n) = opt("--sweep-ground") {
            sweep_ground(case, n.parse().expect("--sweep-ground N"), bounce, dt)
        } else if case.surface.is_some() {
            let src = world.get_or_insert_with(|| {
                let (map, lib) = (opt("--map").unwrap_or(statics::MAP.into()), opt("--library").unwrap_or(statics::LIBRARY.into()));
                WorldSrc::load(&map, &lib, &opt("--stringpool").unwrap_or(statics::STRINGPOOL.into())).expect("load the world")
            });
            check::world(case, src);
            if let (true, Some((.., b))) = (args.iter().any(|a| a == "--pairs"), case.near.iter().find(|n| n.1.starts_with("rsf-drop"))) {
                let (lo, hi) = ([b[0] - 0.03, b[1] - 0.03, b[2] - 0.03], [b[3] + 0.03, b[4] + 0.03, b[5] + 0.03]);
                println!("  ours overlapping the body's last bounds: {:?}", statics::overlapping(case, src, lo, hi));
            }
            // Default: every layer's statics, Unity's matrix in the filter (ignored-layer pairs
            // kept without contacts); "no-pairs" drops ignored layers from the scene instead.
            let (all, matrix) = (u32::MAX, statics::matrix(&answers.settings));
            let mask = statics::collides(&answers.settings, case.body.layer);
            let tess = TerrainOpts::default();
            if !case.extras.is_empty() {
                let r = (|| {
                    let st = statics::for_case(case, src, all, tess)?;
                    // `--variant NAME`: one of `variants()` (its flags and body knobs) under the scene matrix.
                    let base = opt("--variant").and_then(|v| variants().into_iter().find(|(n, _)| *n == v)).map_or_else(base, |(_, s)| Setup { partners: base().partners, free_ids: base().free_ids, ..s });
                    let setup = Setup { collides: matrix, ignored: IGNORED_SUPPRESS, ..base };
                    let tracks = pile::run(case, &setup, bounce, dt, &st)?;
                    let names = |p: u32| st.get(p.wrapping_sub(1) as usize).map_or("dynamic".into(), |a| a.what.clone());
                    pile::report(case, &tracks, &names);
                    Ok::<_, String>(())
                })();
                if let Err(e) = r {
                    println!("{:14} skipped: {e}", case.name);
                }
                continue;
            }
            let pairs = args.iter().any(|a| a == "--pairs");
            [("counted", all, tess, matrix, IGNORED_COUNTED), ("suppress", all, tess, matrix, IGNORED_SUPPRESS), ("no-pairs", mask, tess, [u32::MAX; 32], IGNORED_COUNTED)]
                .iter()
                .try_for_each(|(name, m, t, collides, ignored)| {
                    let st = statics::for_case(case, src, *m, *t)?;
                    if *name == "counted" {
                        println!("  ours: {}", st.iter().map(|a| a.what.as_str()).collect::<Vec<_>>().join(", "));
                    }
                    let setup = Setup { collides: *collides, ignored: *ignored, ..base() };
                    let (ours, trail) = replay::run_traced(case, &setup, bounce, dt, &st)?;
                    report(case, name, &ours, trace && *name == "counted");
                    if pairs && *name != "no-pairs" {
                        print_pairs(&trail, &st);
                    }
                    Ok::<_, String>(())
                })
        } else if case.ground_spec.starts_with("prefab:") {
            let src = world.get_or_insert_with(|| WorldSrc::load(statics::MAP, statics::LIBRARY, statics::STRINGPOOL).expect("load the library"));
            prefab_case(case, src, statics::matrix(&answers.settings), bounce, dt, trace)
        } else {
            variants().iter().try_for_each(|(name, s)| {
                replay::run(case, s, bounce, dt, &[]).map(|ours| report(case, name, &ours, trace && *name == "pcm+ccd"))
            })
        };
        if let Err(e) = r {
            println!("{:14} skipped: {e}", case.name);
        }
    }
}
