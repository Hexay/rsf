//! Lockstep's one `UnityEngine.Random` stream (`+rsf.lockstep`): `Random.InitState(seed)` at
//! the start frame, as tools/tap's RSF_DETERMINISM, and every unpinned draw from it — vanilla's
//! draw order is then ours' to match (`replay randdiff <det run> …`).
//!
//! With `+rsf.detfill <det run>` each draw first takes the state vanilla had before its draw of
//! the same key in the same frame (`determinism::census`), skipping vanilla's draws in between:
//! the systems ours lacks then cost nothing downstream, and every ported draw is vanilla's
//! number. A draw vanilla doesn't make that frame keeps the stream as it is.

use std::collections::HashMap;

use bevy_ecs::prelude::*;

use super::UnityRandom;
use crate::determinism::census::Draw;
use crate::sim::SimTime;

/// The census key of draws in `ServerMgr.Update` no patched callee owns.
const SERVER_UPDATE: &str = "ServerMgr.Update";

#[derive(Resource, Debug)]
pub struct Shared {
    pub g: UnityRandom,
    /// Ours' frame that is vanilla's start frame (census frame 0).
    pub start: u64,
    fill: Vec<Draw>,
    /// The current frame's first census draw, and which of its draws ours took.
    next: usize,
    taken: Vec<bool>,
    /// Draws the census had no match for (frame, key), the first few.
    pub unmatched: Vec<(i64, String)>,
    seed: i32,
    /// tools/tap RandIsolate's per-type streams (the census sees none of their draws).
    isolated: HashMap<&'static str, UnityRandom>,
    /// Vanilla's id of the NPC whose brain draws now ([`with_owner`]; 0 = any draw of the key).
    owner: u64,
    /// The draw count of `fill[next]`'s frame, once counted.
    frame_len: Option<usize>,
    /// Per-key positions in the current span, built for spans of `index_min` draws or more (a
    /// census frame can hold 100k+ draws: a linear scan per draw is quadratic).
    index: KeyIndex,
    index_min: usize,
}

/// One frame span's draws by key; `built` = the span length it indexes (`usize::MAX` = stale).
#[derive(Debug)]
struct KeyIndex {
    built: usize,
    runs: rustc_hash::FxHashMap<Box<str>, KeyRun>,
}

/// One key's positions in the span; every position before `cur` is taken.
#[derive(Debug, Default)]
struct KeyRun {
    at: Vec<usize>,
    cur: usize,
}

impl Shared {
    pub fn new(seed: i32, start: u64, fill: Vec<Draw>) -> Self {
        let g = UnityRandom::init_state(seed);
        let index = KeyIndex { built: usize::MAX, runs: Default::default() };
        Self {
            g,
            start,
            fill,
            next: 0,
            taken: Vec::new(),
            unmatched: Vec::new(),
            seed,
            isolated: HashMap::new(),
            owner: 0,
            frame_len: None,
            index,
            index_min: 256,
        }
    }

    /// A stream at a recorded `Random.state` and no census (the vector harness's `pre.rng`).
    pub fn at_state(s: [u32; 4]) -> Self {
        let mut x = Self::new(0, 0, Vec::new());
        x.g.s = s;
        x
    }

    /// A census draw ours' current owner may take: one recorded for another NPC is not (vanilla's
    /// queue thinks NPCs ours doesn't run: their timer draws interleave the crew's).
    fn fits(d: &Draw, key: &str, owner: u64) -> bool {
        d.key == key && (owner == 0 || d.ent == 0 || d.ent == owner)
    }

    /// Positions the stream for ours' `n` draws of `key` (one call) at census frame `f`: vanilla's
    /// first draw of `key` that frame ours hasn't taken, in any order (ours' list order may
    /// differ); it and the next `n - 1` of `key` are taken.
    fn seek(&mut self, f: i64, key: &str, n_draws: usize) {
        if self.fill.is_empty() {
            return;
        }
        let n = self.frame_span(f);
        let hit = if n >= self.index_min { self.hit_indexed(key, n, n_draws) } else { self.hit_linear(key, n, n_draws) };
        match hit {
            Some((i, rest)) => {
                self.g.s = self.fill[self.next + i].s0;
                for j in rest {
                    self.taken[j] = true;
                }
            }
            None => {
                let near = self.fill.get(self.next).map(|d| (d.f, d.key.as_str()));
                tracing::debug!(target: "lockstep", "fill: no {key} at frame {f} (census next {near:?})");
                if self.unmatched.len() < 64 {
                    self.unmatched.push((f, key.to_owned()));
                }
            }
        }
    }

    /// The first untaken draw of `key` the owner may take in the `n`-draw span, and the draws
    /// (from it) the call takes.
    fn hit_linear(&self, key: &str, n: usize, n_draws: usize) -> Option<(usize, Vec<usize>)> {
        let span = &self.fill[self.next..];
        let fits = |j: usize| !self.taken[j] && Self::fits(&span[j], key, self.owner);
        let i = (0..n).find(|&i| fits(i))?;
        Some((i, (i..n).filter(|&j| fits(j)).take(n_draws).collect()))
    }

    /// [`Self::hit_linear`] over the span's [`KeyIndex`].
    fn hit_indexed(&mut self, key: &str, n: usize, n_draws: usize) -> Option<(usize, Vec<usize>)> {
        let Self { fill, next, taken, owner, index, .. } = self;
        let span = &fill[*next..*next + n];
        if index.built != n {
            index.runs.clear();
            for (i, d) in span.iter().enumerate() {
                index.runs.entry(d.key.as_str().into()).or_default().at.push(i);
            }
            index.built = n;
        }
        let run = index.runs.get_mut(key)?;
        while run.at.get(run.cur).is_some_and(|&i| taken[i]) {
            run.cur += 1;
        }
        let mut picks = run.at[run.cur..].iter().copied().filter(|&j| !taken[j] && Self::fits(&span[j], key, *owner));
        let i = picks.next()?;
        Some((i, std::iter::once(i).chain(picks).take(n_draws).collect()))
    }

    /// Moves `next` to census frame `f`'s first draw; the frame's draw count.
    fn frame_span(&mut self, f: i64) -> usize {
        if self.fill.get(self.next).is_some_and(|d| d.f < f) {
            let from = self.next;
            while self.fill.get(self.next).is_some_and(|d| d.f < f) {
                self.next += 1;
            }
            self.frame_len = None;
            if tracing::enabled!(target: "lockstep", tracing::Level::DEBUG) {
                for (i, d) in self.fill[from..self.next].iter().enumerate().filter(|(i, _)| !self.taken.get(*i).copied().unwrap_or(false)) {
                    tracing::debug!(target: "lockstep", "census: ours skipped {} at frame {} (#{})", d.key, d.f, from + i);
                }
            }
            self.taken.clear();
        }
        let n = match self.fill.get(self.next) {
            Some(d) if d.f == f => *self.frame_len.get_or_insert_with(|| self.fill[self.next..].iter().take_while(|d| d.f == f).count()),
            _ => 0,
        };
        // Gotcha: another frame's call truncates `taken`, so its marks (and the index's cursors) reset.
        if self.taken.len() != n {
            self.index.built = usize::MAX;
        }
        self.taken.resize(n, false);
        n
    }

    /// The states before vanilla's `GrowableEntity.BudgetedUpdate` draws at ours' `frame`: its
    /// `TimeCachedValue.Get`s are uncensused, so the census owns them to `ServerMgr.Update`; the
    /// slot runs last of its uncensused draws (AI and turret queues' come before it), so they are
    /// the frame's last run of those. Untaken ones only; marked taken.
    pub fn queue_draws(&mut self, frame: u64) -> Vec<[u32; 4]> {
        if self.fill.is_empty() {
            return Vec::new();
        }
        let n = self.frame_span(frame as i64 - self.start as i64);
        let span = &self.fill[self.next..self.next + n];
        let mut run: Vec<usize> = Vec::new();
        for (i, _) in span.iter().enumerate().filter(|(_, d)| d.key == SERVER_UPDATE) {
            if run.last().is_some_and(|&j| j + 1 != i) {
                run.clear();
            }
            run.push(i);
        }
        run.retain(|&i| !self.taken[i]);
        for &i in &run {
            self.taken[i] = true;
        }
        run.iter().map(|&i| span[i].s0).collect()
    }

    /// [`take`] for a stream lent out of the world (`farming::draws`): `s` positioned for one
    /// draw of `key` at ours' `frame`, kept on a miss.
    pub fn seek_at(&mut self, frame: u64, key: &str, s: &mut [u32; 4]) {
        self.g.s = *s;
        self.seek(frame as i64 - self.start as i64, key, 1);
        *s = self.g.s;
    }
}

/// `f` drawing as NPC `owner`'s brain (vanilla's net id): census draws recorded for another NPC are skipped.
pub fn with_owner<R>(world: &mut World, owner: u64, f: impl FnOnce(&mut World) -> R) -> R {
    let set = |world: &mut World, o: u64| world.get_resource_mut::<Shared>().map(|mut s| std::mem::replace(&mut s.owner, o));
    let prev = set(world, owner);
    let r = f(world);
    if let Some(p) = prev {
        set(world, p);
    }
    r
}

/// The shared generator positioned for `key`'s draw, if lockstep has one.
pub fn take(world: &mut World, key: &str) -> Option<UnityRandom> {
    take_n(world, key, 1)
}

/// [`take`] for a call that draws `n` times.
pub fn take_n(world: &mut World, key: &str, n: usize) -> Option<UnityRandom> {
    if !world.contains_resource::<Shared>() {
        return None;
    }
    let frame = world.resource::<SimTime>().frame;
    let mut s = world.get_resource_mut::<Shared>()?;
    let f = frame as i64 - s.start as i64;
    s.seek(f, key, n);
    Some(s.g)
}

pub fn put(world: &mut World, g: UnityRandom) {
    if let Some(mut s) = world.get_resource_mut::<Shared>() {
        s.g = g;
    }
}

/// `Random.Range(float, float)` in `site`, a method declared on `ty`: lockstep draws it from
/// `ty`'s isolated stream (tools/tap RSF_DET_ISOLATE: `BoatAI`, `Buoyancy`, …;
/// `InitState(seed ^ (int)(Phase(ty) * int.MaxValue))` at the start frame), unlogged as the
/// census has none of them; otherwise it is [`super::unpinned_range`].
pub fn isolated_range(world: &mut World, ty: &'static str, site: &str, min: f32, max: f32) -> f32 {
    if let Some(mut s) = world.get_resource_mut::<Shared>() {
        let seed = s.seed;
        let g = s.isolated.entry(ty).or_insert_with(|| UnityRandom::init_state(seed ^ isolate_key(ty)));
        return g.range(min, max);
    }
    super::unpinned_range(world, site, min, max)
}

/// C#'s `(int)(float)`: an out-of-range product (phase rounded to 1) is int.MinValue on x64.
fn isolate_key(ty: &str) -> i32 {
    let v = crate::determinism::start::phase(ty) * 2_147_483_648.0;
    if v >= 2_147_483_648.0 { i32::MIN } else { v as i32 }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draw(key: &str, n: u32) -> Draw {
        Draw { f: 0, site: key.into(), key: key.into(), s0: [n; 4], ent: 0 }
    }

    #[test]
    fn an_owner_skips_other_npcs_draws() {
        let fill = vec![Draw { ent: 7, ..draw("T", 1) }, Draw { ent: 9, ..draw("T", 2) }, draw("T", 3)];
        let mut s = Shared::new(1, 0, fill);
        s.owner = 9;
        s.seek(0, "T", 1);
        assert_eq!(s.g.s, [2; 4]);
        s.seek(0, "T", 1);
        assert_eq!(s.g.s, [3; 4], "an unowned draw fits anyone");
        s.owner = 0;
        s.seek(0, "T", 1);
        assert_eq!(s.g.s, [1; 4]);
    }

    #[test]
    fn a_call_takes_each_of_its_draws() {
        let fill = vec![draw("V", 1), draw("V", 2), draw("V", 3), draw("X", 4), draw("V", 5)];
        let mut s = Shared::new(1, 0, fill);
        s.seek(0, "V", 3);
        assert_eq!(s.g.s, [1; 4]);
        s.seek(0, "V", 1);
        assert_eq!(s.g.s, [5; 4], "the first call's three draws are taken");
    }

    #[test]
    fn the_key_index_seeks_as_the_linear_scan() {
        let mut x = 0x2545_f491_u64;
        let mut rnd = |m: u64| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x % m
        };
        let keys = ["A", "B", "C", SERVER_UPDATE];
        let fill: Vec<Draw> = (0..3000u32)
            .map(|n| Draw { f: i64::from(n / 600), ent: rnd(3), ..draw(keys[rnd(4) as usize], n) })
            .collect();
        let (mut lin, mut idx) = (Shared::new(1, 0, fill.clone()), Shared::new(1, 0, fill));
        lin.index_min = usize::MAX;
        idx.index_min = 0;
        let mut f = 0;
        for step in 0..4000 {
            f = (f + i64::from(rnd(50) == 0)).min(5);
            let call_f = if rnd(40) == 0 { f + 1 } else { f };
            let (key, n, owner, queue) = (keys[rnd(3) as usize], rnd(4) as usize, rnd(3), rnd(97) == 0);
            for s in [&mut lin, &mut idx] {
                s.owner = owner;
                if queue {
                    s.queue_draws(call_f as u64);
                } else {
                    s.seek(call_f, key, n);
                }
            }
            assert_eq!((lin.g.s, lin.next, &lin.taken), (idx.g.s, idx.next, &idx.taken), "step {step}");
        }
    }

    #[test]
    fn queue_draws_are_the_last_update_run() {
        let u = SERVER_UPDATE;
        let fill = vec![draw(u, 1), draw("AI", 2), draw(u, 3), draw(u, 4), draw("Junk", 5)];
        let mut s = Shared::new(1, 0, fill);
        assert_eq!(s.queue_draws(0), vec![[3; 4], [4; 4]]);
        assert!(s.queue_draws(0).is_empty(), "taken");
    }
}
