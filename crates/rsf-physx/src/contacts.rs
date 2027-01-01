//! Contact reports against vanilla's (`drop-spike --contacts`; the shim's need
//! `RSF_PX_CONTACTS=1`, the oracle's `RSF_DROP_CONTACTS=1`, tools/truth/src/DropContacts.cs).

use std::ffi::c_void;

use crate::World;
use crate::oracle::{Case, hex};
use crate::replay::{self, Setup, flat, ulps};
use crate::statics::StaticActor;

/// One contact point: position, normal, separation, impulse (10 floats). An empty pair
/// (touch lost) has no points.
pub type Point = [f32; 10];

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct Raw {
    a: i32,
    b: i32,
    events: u32,
    pt: Point,
}

unsafe extern "C" {
    fn rsfpx_contacts(w: *mut c_void, out: *mut Raw, cap: u32) -> u32;
    fn rsfpx_load(w: *mut c_void, out: *mut u32);
}

/// One reported pair of a step: actor ids (ours: dynamic index or −(static index + 1); vanilla:
/// 0 the case body, i extra i, −1 a static) and its points.
#[derive(Debug, Default)]
pub struct PairReport {
    pub a: i32,
    pub b: i32,
    pub points: Vec<Point>,
    /// PxPairFlag touch bits (ours only).
    pub events: u32,
}

/// PxPairFlag::eNOTIFY_TOUCH_FOUND.
pub const TOUCH_FOUND: u32 = 1 << 2;

impl World {
    /// The last step's awake dynamic bodies, contact pairs, and those of them that touch.
    pub fn load(&self) -> [u32; 3] {
        let mut out = [0; 3];
        unsafe { rsfpx_load(self.0, out.as_mut_ptr()) };
        out
    }

    /// The pairs PhysX reported in the last step(s), in report order.
    pub fn contacts(&self) -> Vec<PairReport> {
        let mut buf = vec![Raw::default(); 4096];
        let n = unsafe { rsfpx_contacts(self.0, buf.as_mut_ptr(), buf.len() as u32) } as usize;
        let mut out: Vec<PairReport> = Vec::new();
        for r in &buf[..n] {
            let empty = r.pt == Point::default();
            match out.last_mut() {
                Some(p) if p.a == r.a && p.b == r.b && !empty => p.points.push(r.pt),
                _ => out.push(PairReport { a: r.a, b: r.b, points: if empty { Vec::new() } else { vec![r.pt] }, events: r.events }),
            }
        }
        out
    }
}

/// Vanilla's reports per step (index = step), from the case's `ct` lines.
pub fn vanilla(case: &Case) -> Vec<Vec<PairReport>> {
    let mut out: Vec<Vec<PairReport>> = (0..case.states.len()).map(|_| Vec::new()).collect();
    for line in &case.contacts {
        let t: Vec<&str> = line.split_whitespace().collect();
        let (Ok(k), Ok(a), Ok(b), Ok(n)) = (t[1].parse::<usize>(), t[2].parse(), t[3].parse(), t[6].parse::<usize>()) else { continue };
        let f = |i: usize| t.get(i).and_then(|w| hex(w).ok()).unwrap_or(f32::NAN);
        let points = (0..n).map(|j| std::array::from_fn(|c| f(7 + j * 10 + c))).collect();
        if let Some(s) = out.get_mut(k) {
            s.push(PairReport { a, b, points, events: 0 });
        }
    }
    out
}

/// Replays the case body alone (no extras) and prints both sides' reports per step, from the
/// first step with a report through the first differing state + 1.
pub fn run(case: &Case, setup: &Setup, bounce: f32, dt: f32, statics: &[StaticActor]) -> Result<(), String> {
    let (mut world, id) = replay::build(case, setup, bounce, statics)?;
    let van = vanilla(case);
    let until = case.states.len();
    let mut ours = vec![world.state(id)];
    let mut added = vec![Some(id)];
    let mut split = None;
    for k in 1..until {
        for x in case.extras.iter().filter(|x| x.at == k - 1) {
            crate::pile::resync_sleeping(&mut world, &added);
            added.push(Some(replay::add_body(&mut world, &x.body, &x.colliders, x.states[0], setup)?));
        }
        world.step(dt);
        ours.push(world.state(id));
        let s = flat(&ours[k]);
        if split.is_none() && (0..13).any(|c| s[c].to_bits() != case.states[k][c].to_bits()) {
            split = Some(k);
            println!("  state {k} differs: van w {:?} ours w {:?}", &case.states[k][10..13], &s[10..13]);
        }
        print_step(k, &van[k], &world.contacts(), 0, id as i32);
        if split.is_some_and(|s| k > s) {
            break;
        }
    }
    Ok(())
}

/// Each vanilla point beside our nearest (position distance + normal mismatch), then ours unmatched.
fn print_matched(k: usize, van: &[Point], ours: &[Point]) {
    let cost = |a: &Point, b: &Point| (0..3).map(|c| (a[c] - b[c]).powi(2)).sum::<f32>().sqrt() + (0..3).map(|c| (a[3 + c] - b[3 + c]).abs()).sum::<f32>();
    let mut used = vec![false; ours.len()];
    println!("  ct {k:3} van {} pts, ours {} pts", van.len(), ours.len());
    for (j, a) in van.iter().enumerate() {
        let best = (0..ours.len()).filter(|&i| !used[i]).min_by(|&x, &y| cost(a, &ours[x]).total_cmp(&cost(a, &ours[y])));
        match best {
            Some(i) => {
                used[i] = true;
                let b = &ours[i];
                println!(
                    "     {j:2}<->{i:2} d {:.1e} n {:?} sep van {:.4} our {:.4} imp van {:?} our {:?}",
                    cost(a, b), &a[3..6], a[6], b[6], &a[7..10], &b[7..10]
                );
            }
            None => println!("     {j:2} van {} (ours none)", fmt(a)),
        }
    }
    for (i, b) in ours.iter().enumerate().filter(|(i, _)| !used[*i]) {
        println!("     {i:2} our {} (van none)", fmt(b));
    }
}

fn fmt(p: &Point) -> String {
    format!("p {:?} n {:?} sep {:e} imp {:?}", &p[0..3], &p[3..6], p[6], &p[7..10])
}

/// Prints vanilla's and our pairs of body `id` (ours) / tag `tag` (vanilla) for `steps`, each of
/// our points as its per-field ulp distance from vanilla's point of the same index.
pub fn print_step(k: usize, van: &[PairReport], ours: &[PairReport], tag: i32, id: i32) {
    let v: Vec<_> = van.iter().filter(|p| p.a == tag || p.b == tag).collect();
    let o: Vec<_> = ours.iter().filter(|p| p.a == id || p.b == id).collect();
    // `RSF_CT_FLAT=1`: all points per side, each vanilla point matched to our nearest (ours group
    // by actor, vanilla by shape, and report order differs).
    if std::env::var_os("RSF_CT_FLAT").is_some() {
        let all = |ps: &[&PairReport]| ps.iter().flat_map(|p| p.points.iter().copied()).collect::<Vec<Point>>();
        print_matched(k, &all(&v), &all(&o));
        return;
    }
    if v.is_empty() && o.is_empty() {
        return;
    }
    for i in 0..v.len().max(o.len()) {
        let (vp, op) = (v.get(i), o.get(i));
        println!(
            "  ct {k:3} pair {i}: van ({:?}, {:?}) {} pts, ours ({:?}, {:?}) {} pts",
            vp.map(|p| p.a), vp.map(|p| p.b), vp.map_or(0, |p| p.points.len()),
            op.map(|p| p.a), op.map(|p| p.b), op.map_or(0, |p| p.points.len())
        );
        let (vs, os) = (vp.map_or(&[][..], |p| &p.points[..]), op.map_or(&[][..], |p| &p.points[..]));
        for j in 0..vs.len().max(os.len()) {
            match (vs.get(j), os.get(j)) {
                (Some(a), Some(b)) => {
                    let d: Vec<u64> = (0..10).map(|c| ulps(a[c], b[c])).collect();
                    let tag = if d.iter().all(|&u| u == 0) { "exact".to_string() } else { format!("ulps p{:?} n{:?} s{} i{:?} (our sep {:e})", &d[0..3], &d[3..6], d[6], &d[7..10], b[6]) };
                    println!("     {j} van {}\n       {tag}", fmt(a));
                }
                (Some(a), None) => println!("     {j} van {} (ours none)", fmt(a)),
                (None, Some(b)) => println!("     {j} our {} (van none)", fmt(b)),
                (None, None) => {}
            }
        }
    }
}
