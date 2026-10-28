//! Shrinks a failing case while it keeps failing with the same signature: ddmin over the op
//! list (halving chunks down to single ops), then smaller floods and shorter waits. Budgeted in
//! time, since every try is a fresh server.

use std::time::{Duration, Instant};

use crate::campaign::replay;
use crate::case::{Case, Op};
use crate::world::World0;

pub struct Outcome {
    pub case: Case,
    pub reproduced: bool,
    pub tries: usize,
}

/// The smallest sub-list (by removing chunks) for which `fails` still holds; `items` must fail.
pub fn ddmin<T: Clone>(items: &[T], budget: Duration, mut fails: impl FnMut(&[T]) -> bool) -> Vec<T> {
    let start = Instant::now();
    let mut best = items.to_vec();
    let mut chunk = best.len().div_ceil(2).max(1);
    loop {
        let mut i = 0;
        let mut removed = false;
        while i < best.len() && start.elapsed() < budget {
            let mut c = best.clone();
            c.drain(i..(i + chunk).min(best.len()));
            if !c.is_empty() && fails(&c) {
                best = c;
                removed = true;
            } else {
                i += chunk;
            }
        }
        if start.elapsed() >= budget || (!removed && chunk == 1) {
            return best;
        }
        if !removed {
            chunk = chunk.div_ceil(2);
        }
    }
}

pub fn minimize(w: &World0, case: &Case, sig: &str, slow_ms: u128, budget: Duration) -> Outcome {
    let start = Instant::now();
    let mut tries = 0;
    let mut fails = |ops: &[Op]| {
        tries += 1;
        let c = Case { ops: ops.to_vec(), ..case.clone() };
        replay(w, &c, slow_ms).is_some_and(|f| f.signature() == sig)
    };
    if !fails(&case.ops) {
        return Outcome { case: case.clone(), reproduced: false, tries: 1 };
    }
    let mut ops = ddmin(&case.ops, budget, &mut fails);
    for i in 0..ops.len() {
        while start.elapsed() < budget {
            let mut c = ops.clone();
            let smaller = match &mut c[i] {
                Op::Flood { n, .. } if *n > 1 => {
                    *n /= 2;
                    true
                }
                Op::Advance { ms } if *ms > 10 => {
                    *ms /= 2;
                    true
                }
                _ => false,
            };
            if smaller && fails(&c) {
                ops = c;
            } else {
                break;
            }
        }
    }
    Outcome { case: Case { ops, ..case.clone() }, reproduced: true, tries }
}
