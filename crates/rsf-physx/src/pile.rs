//! Multi-body DropOracle cases (tools/truth/src/DropPile.cs): the case's body plus extras joining
//! after their step, each compared with vanilla per step.

use crate::oracle::Case;
use crate::replay::{self, Setup, flat, ulps};
use crate::statics::StaticActor;
use crate::{Pair, State};

/// One body's run: when it joined, our states from then on, our pairs after each step.
pub struct Track {
    pub at: usize,
    pub ours: Vec<State>,
    pub pairs: Vec<(u32, Vec<Pair>)>,
}

/// Steps the case with its extras joining as vanilla's did; the first track is the case's body.
pub fn run(case: &Case, setup: &Setup, bounce: f32, dt: f32, statics: &[StaticActor]) -> Result<Vec<Track>, String> {
    let (mut world, id) = replay::build(case, setup, bounce, statics)?;
    let mut ids = vec![Some(id)];
    ids.extend(case.extras.iter().map(|_| None));
    let mut tracks = vec![Track { at: 0, ours: vec![world.state(id)], pairs: vec![world.pairs(id)] }];
    tracks.extend(case.extras.iter().map(|x| Track { at: x.at, ours: Vec::new(), pairs: Vec::new() }));
    let core = crate::core_probe::on();
    for k in 1..case.states.len() {
        if core && case.extras.iter().any(|x| x.at == k - 1) {
            crate::core_probe::print(&world, &format!("pre {}", k - 1), &ids);
        }
        for (i, x) in case.extras.iter().enumerate().filter(|(_, x)| x.at == k - 1) {
            resync_sleeping(&mut world, &ids);
            crate::ids::force_vanilla(&mut world, case, i + 1, setup);
            let xid = replay::add_body(&mut world, &x.body, &x.colliders, x.states[0], setup)?;
            ids[i + 1] = Some(xid);
            tracks[i + 1].ours.push(world.state(xid));
            tracks[i + 1].pairs.push(world.pairs(xid));
        }
        world.step(dt);
        if std::env::var_os("RSF_PX_CONTACTS").is_some_and(|v| v == "1") {
            print_touches(&world, &ids, k);
        }
        for (t, id) in tracks.iter_mut().zip(&ids) {
            if let Some(id) = *id {
                t.ours.push(world.state(id));
                t.pairs.push(world.pairs(id));
            }
        }
        // Vanilla's merge (DroppedItem.OnDroppedOn) killed it in this step's contact callbacks.
        let gone = std::iter::once(case.gone).chain(case.extras.iter().map(|x| x.gone));
        for (slot, _) in ids.iter_mut().zip(gone).filter(|(_, g)| *g == Some(k)) {
            if let Some(id) = slot.take() {
                world.remove_dynamic(id);
            }
        }
        if core {
            crate::core_probe::print(&world, &format!("step {k}"), &ids);
        }
    }
    Ok(tracks)
}

/// `touch <step> <slot a> <slot b>`: each dynamic pair whose touch began, in PhysX's actor order
/// (slot 0 = the case's body; who absorbs whom in a merge follows this order).
fn print_touches(world: &crate::World, ids: &[Option<u32>], k: usize) {
    let slot = |a: i32| u32::try_from(a).ok().and_then(|a| ids.iter().position(|id| *id == Some(a)));
    for r in world.contacts().iter().filter(|r| r.events & crate::contacts::TOUCH_FOUND != 0) {
        if let (Some(a), Some(b)) = (slot(r.a), slot(r.b)) {
            println!("touch {k} {a} {b}");
        }
    }
}

/// `RSF_RESYNC=1`: DropPile's Physics.SyncTransforms before a spawn, as a setGlobalPose of each
/// sleeping body to its own pose (docs/archive/physx/physx-stage11.md § Separation).
pub fn resync_sleeping(world: &mut crate::World, ids: &[Option<u32>]) {
    if std::env::var_os("RSF_RESYNC").is_none() {
        return;
    }
    // `RSF_RESYNC=2`: the rotation renormalized in f32 first; `3`: awake bodies too.
    let mode = std::env::var("RSF_RESYNC").unwrap_or_default();
    for id in ids.iter().flatten() {
        let s = world.state(*id);
        if s.sleeping == 1 || mode == "3" {
            let mut q = s.q;
            if mode != "1" {
                let n = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
                q = q.map(|c| c / n);
            }
            world.set_body_pose(*id, [s.p[0], s.p[1], s.p[2], q[0], q[1], q[2], q[3]], false);
        }
    }
}

/// Vanilla's states and sleep flags of body `i` (0 = the case's own).
fn vanilla(case: &Case, i: usize) -> (&[[f32; 13]], &[bool]) {
    if i == 0 { (&case.states, &case.sleeping) } else { (&case.extras[i - 1].states, &case.extras[i - 1].sleeping) }
}

/// Per body: first differing step (case step numbers) and its worst ulp, the end distance, and
/// around the split both states and our pairs (`names` labels a partner; 0 = a dynamic body).
pub fn report(case: &Case, tracks: &[Track], names: &dyn Fn(u32) -> String) {
    for (i, t) in tracks.iter().enumerate() {
        let (van, sleep) = vanilla(case, i);
        let n = van.len().min(t.ours.len());
        let split = (0..n).find(|&j| (0..13).any(|c| van[j][c].to_bits() != flat(&t.ours[j])[c].to_bits()));
        let end = n.checked_sub(1).map_or(f32::NAN, |j| (0..3).map(|c| (van[j][c] - t.ours[j].p[c]).powi(2)).sum::<f32>().sqrt());
        let vs = sleep.iter().position(|&s| s).map(|j| j + t.at);
        let os = t.ours.iter().position(|s| s.sleeping == 1).map(|j| j + t.at);
        let what = if i == 0 { case.body_spec.as_str() } else { case.extras[i - 1].spec.as_str() };
        if crate::core_probe::on() {
            let mut last = String::new();
            for (j, (counted, ps)) in t.pairs.iter().enumerate() {
                let now = format!("{counted}: {}", ps.iter().map(|p| names(p.partner)).collect::<Vec<_>>().join(", "));
                if now != last {
                    println!("  pairs body {i} step {}: {now}", j + t.at);
                    last = now;
                }
            }
        }
        let Some(j) = split else {
            println!("  body {i} {what} (from {}): bit-exact over {n} steps, sleep van {vs:?} ours {os:?}", t.at);
            continue;
        };
        let u = (0..13).map(|c| ulps(van[j][c], flat(&t.ours[j])[c])).max().unwrap_or(0);
        println!("  body {i} {what} (from {}): first diff step {} ({u} ulp), end {end:.3e} m, sleep van {vs:?} ours {os:?}", t.at, j + t.at);
        for jj in j.saturating_sub(1)..=(j + 1).min(n - 1) {
            let (a, b) = (van[jj], flat(&t.ours[jj]));
            println!("    {:3} van p {:?} v {:?} w {:?}", jj + t.at, &a[0..3], &a[7..10], &a[10..13]);
            println!("        our p {:?} v {:?} w {:?}", &b[0..3], &b[7..10], &b[10..13]);
            let (counted, ps) = &t.pairs[jj];
            println!("        pairs {counted}: {}", ps.iter().map(|p| names(p.partner)).collect::<Vec<_>>().join(", "));
        }
    }
}
