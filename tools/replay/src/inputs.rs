//! A capture's recordings, read in parallel: the string pool, `rand.jsonl`'s clock, draw and aim
//! records, and the session with its marks.

use capdiff::names::Names;
use capdiff::session::{self, Mark};
use rsf_net::tap::Record;

use crate::{aim_ticks, clock_ticks, draws};

pub struct Inputs {
    pub names: Names,
    pub clocks: Vec<clock_ticks::Rec>,
    pub rand: Vec<draws::Rec>,
    pub aim: Vec<aim_ticks::Rec>,
    pub recs: Vec<Record>,
    pub marks: Vec<Mark>,
    pub spawns: Vec<session::Spawn>,
}

/// Errors are reported in the order above, as a sequential load would.
pub fn load(capture: &str, names: &str) -> Result<Inputs, String> {
    let (names, clocks, rand, aim, session) = std::thread::scope(|s| {
        let clocks = s.spawn(|| clock_ticks::load(capture));
        let rand = s.spawn(|| draws::load(capture));
        let aim = s.spawn(|| aim_ticks::load(capture));
        let session = s.spawn(|| session::load_all(capture));
        (Names::load(names), joined(clocks), joined(rand), joined(aim), joined(session))
    });
    let (names, clocks, mut rand, aim, (recs, marks, spawns)) = (names?, clocks?, rand?, aim?, session?);
    crate::vending_draws::add_installs(&mut rand, &spawns, &names);
    Ok(Inputs { names, clocks, rand, aim, recs, marks, spawns })
}

fn joined<T>(h: std::thread::ScopedJoinHandle<'_, T>) -> T {
    h.join().unwrap_or_else(|e| std::panic::resume_unwind(e))
}
