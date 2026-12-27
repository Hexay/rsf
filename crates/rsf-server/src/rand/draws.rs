//! The recording's calls per site and the cursor between them (see the module doc of `rand`).

use std::collections::{HashMap, VecDeque};

use bevy_ecs::prelude::*;

use super::UnityRandom;

/// One recorded call: Random.State before and after.
pub type Call = ([u32; 4], [u32; 4]);

/// Calls with a tag (`rsf.pins` `draw_tags`: the loot container whose `SpawnLoot` made them, 0 =
/// none) open only inside [`super::with_scope`] of that tag, and untagged ones only outside any; a
/// site without tags opens its calls in order.
#[derive(Debug, Default)]
pub struct Site {
    /// Unopened calls by tag, never an empty queue: a boot's jitter site holds thousands, and every invoke asks.
    pub(super) calls: HashMap<u64, VecDeque<Call>>,
    pub live: Option<(UnityRandom, [u32; 4], u64)>,
    /// Calls opened so far (the live one is `opened - 1`).
    pub(super) opened: usize,
    pub(super) tagged: bool,
    /// [`Draws::label`] when each call opened.
    labels: Vec<String>,
}

/// The recording's calls per site, in order (`rsf.pins` `draws`).
#[derive(Resource, Debug, Default)]
pub struct Draws {
    pub sites: HashMap<String, Site>,
    /// A det boot's calls its boot left unmade, held for the start frame's work queues
    /// (`brain::frame`): vanilla's start-frame ServerMgr.Update runs them before its InitState.
    pub start_pass: HashMap<String, Site>,
    pub(super) cursor: Option<[u32; 4]>,
    pub(super) scope: u64,
    /// Who draws now (a SubFill's population, [`super::set_label`]): names spills.
    pub(super) label: String,
    /// The site `label` draws on: other sites' calls follow each other by design.
    pub(super) label_site: String,
    /// Calls a caller ran past the end of into the next one ([`Draws::generator`]).
    pub spills: usize,
    /// Sites whose span began but drew nothing yet ([`Draws::begin_span`]).
    pending: Vec<String>,
}

/// A draw site's key: the method with its innermost type only (`LivestockAnimalFSM+State_Rest.OnStateEnter`
/// → `State_Rest.OnStateEnter`). RandTap's rand.jsonl names nested types `Outer+Inner`, its det-rand
/// census and ours' sites `Inner`; every reader of vanilla's names keys by this so both compare
/// (no inner name maps to two outers in the det stores' rand.jsonl).
pub fn short_site(site: &str) -> &str {
    site.rsplit_once('+').map_or(site, |(_, inner)| inner)
}

/// Longest stretch of one recorded call searched for the cursor.
pub(super) const MAX_CALL_DRAWS: usize = 4096;

/// Whether `target` is reached stepping from `from` before passing `end`.
fn ahead(from: [u32; 4], target: [u32; 4], end: [u32; 4]) -> bool {
    let mut g = UnityRandom::from_state(from);
    for _ in 0..MAX_CALL_DRAWS {
        if g.s == end {
            return false;
        }
        g.next_u32();
        if g.s == target {
            return true;
        }
    }
    false
}

impl Draws {
    /// `draws`: site → `[s0 (4 words), s1 (4 words)]` per call.
    pub fn new(draws: HashMap<String, Vec<[u32; 8]>>) -> Self {
        Self::tagged(draws, &HashMap::new())
    }

    /// `new` with `tags`: site → one tag per call (missing = 0). Sites key by [`short_site`].
    pub fn tagged(draws: HashMap<String, Vec<[u32; 8]>>, tags: &HashMap<String, Vec<u64>>) -> Self {
        let mut sites = HashMap::new();
        for (site, calls) in draws {
            let t = tags.get(&site).map_or(&[][..], Vec::as_slice);
            let mut by_tag: HashMap<u64, VecDeque<Call>> = HashMap::new();
            for (i, c) in calls.into_iter().enumerate() {
                by_tag.entry(t.get(i).copied().unwrap_or(0)).or_default().push_back(([c[0], c[1], c[2], c[3]], [c[4], c[5], c[6], c[7]]));
            }
            let tagged = t.iter().any(|&x| x != 0);
            if sites.insert(short_site(&site).to_owned(), Site { calls: by_tag, live: None, opened: 0, tagged, labels: Vec::new() }).is_some() {
                tracing::error!(target: "rsf_server::rand", "pins: {site}'s short key {} names two sites; one's calls are dropped", short_site(&site));
            }
        }
        Self { sites, ..Self::default() }
    }

    /// A copy of `tag`'s unopened calls, as its own recording scoped to `tag`: a shadow host
    /// draws vanilla's calls from it while the world's stay untouched.
    pub fn tagged_copy(&self, tag: u64) -> Draws {
        let sites = self
            .sites
            .iter()
            .filter_map(|(k, s)| {
                let calls = HashMap::from([(tag, s.calls.get(&tag)?.clone())]);
                Some((k.clone(), Site { calls, live: None, opened: 0, tagged: s.tagged, labels: Vec::new() }))
            })
            .collect();
        Draws { sites, scope: tag, ..Draws::default() }
    }

    /// Whether a call tagged `tag` is still unopened.
    pub fn tag_open(&self, tag: u64) -> bool {
        self.sites.values().any(|s| s.calls.contains_key(&tag))
    }

    /// The generator for `site`'s current call and that call's index, opening the next one (of
    /// this scope's) when the last is done or another scope's. A labelled caller that drew its
    /// call to the end is a spill (ours draws more than vanilla's call did): it draws on past the
    /// call's end, so the next caller (a SubFill's next population) still opens its own call.
    pub(super) fn generator(&mut self, site: &str) -> Option<(&mut UnityRandom, usize)> {
        for p in std::mem::take(&mut self.pending) {
            if p != site {
                let _ = self.generator(&p);
            }
        }
        let (cursor, scope) = (self.cursor, self.scope);
        let s = self.sites.get_mut(site)?;
        let want = if s.tagged { scope } else { 0 };
        let ran_out = s.live.as_ref().is_some_and(|(g, end, _)| g.s == *end);
        let spill = ran_out && self.label_site == site && !self.label.is_empty() && s.labels.last() == Some(&self.label);
        if spill && let Some((_, end, _)) = s.live.as_mut() {
            self.spills += 1;
            tracing::warn!(target: "rsf_server::rand", "spill: {site} call {} ({}) drawn to its end; its caller draws on past it (not vanilla's draws) until the next opens", s.opened - 1, self.label);
            // no xorshift state is all zeros: the call stays live until its caller's next `enter`
            *end = [0; 4];
        } else if s.live.as_ref().is_none_or(|(g, end, tag)| g.s == *end || (s.tagged && *tag != want)) {
            let queue = s.calls.get_mut(&want)?;
            let (s0, s1) = queue.pop_front()?;
            if queue.is_empty() {
                s.calls.remove(&want);
            }
            s.live = Some((UnityRandom::from_state(s0), s1, want));
            s.opened += 1;
            if self.label_site == site {
                tracing::debug!(target: "subfill", "open {site} call {} for {}", s.opened - 1, self.label);
            }
            s.labels.push(self.label.clone());
        }
        let call = s.opened - 1;
        let (g, end, _) = s.live.as_mut()?;
        if let Some(c) = cursor.filter(|&c| c != g.s && ahead(g.s, c, *end)) {
            g.s = c;
        }
        Some((g, call))
    }

    /// `f`'s result, the call's index, and the state before and after.
    pub(super) fn draw<R>(&mut self, site: &str, f: impl FnOnce(&mut UnityRandom) -> R) -> Option<(R, usize, [u32; 4], [u32; 4])> {
        let (g, call) = self.generator(site)?;
        let s0 = g.s;
        let r = f(g);
        let s1 = g.s;
        self.cursor = Some(s1);
        Some((r, call, s0, s1))
    }

    /// `site`'s current call and its state, for a holder that draws on a generator of its own and
    /// hands the state back with [`Draws::store`].
    pub fn open(&mut self, site: &str) -> Option<(usize, [u32; 4])> {
        self.generator(site).map(|(g, call)| (call, g.s))
    }

    pub fn store(&mut self, site: &str, state: [u32; 4]) {
        if let Some((g, ..)) = self.sites.get_mut(site).and_then(|s| s.live.as_mut()) {
            g.s = state;
            self.cursor = Some(state);
        }
    }

    /// A vanilla call of `site` begins (untagged sites only): the recorder writes it
    /// iff any draw lands in its span, its own or a nested call's, so the first such draw opens
    /// its next call ([`Draws::generator`]); [`Draws::end_span`] drops it when none did.
    pub(super) fn begin_span(&mut self, site: &str) {
        if self.sites.get(site).is_some_and(|s| !s.tagged) {
            self.end_call(site);
            self.pending.push(site.to_owned());
        }
    }

    pub(super) fn end_span(&mut self, site: &str) {
        self.pending.retain(|p| p != site);
    }

    pub(super) fn end_call(&mut self, site: &str) {
        if let Some(s) = self.sites.get_mut(site) {
            s.live = None;
        }
    }

    /// Cursor to `state` only inside an open call of `outer` (fresh boots: the nested scope's
    /// SubFill or SpawnInitial; SubFill without one). Gotcha: windows' next loot call starts at
    /// the old cursor (vehicles3-deepsea SpawnIntoContainer call 19).
    pub(super) fn advance_within_live(&mut self, outer: Option<&str>, state: [u32; 4]) {
        let site = outer.unwrap_or("DensitySpawnPopulation.SubFill");
        if self.sites.get(site).and_then(|s| s.live.as_ref()).is_some_and(|(g, end, _)| g.s != *end && ahead(g.s, state, *end)) {
            self.cursor = Some(state);
        }
    }
}
