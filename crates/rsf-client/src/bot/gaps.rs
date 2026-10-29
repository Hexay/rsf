//! Gap groups: the surface RPCs a bot can send, by declaring class, each with its setup routes
//! (`routes.rs`), so the scheduler steers bots to classes nothing has exercised yet — and rotates
//! which of them a scenario's bot groups favour, so a batch sweeps new ground.

use std::collections::{BTreeMap, HashSet};

use super::routes::{self, Setup};
use super::shared::Shared;
use super::surface::Surface;
use super::truth::Truth;

pub struct Group {
    pub class: String,
    /// Surface RPC indexes declared by `class`.
    pub entries: Vec<usize>,
    pub routes: Vec<Setup>,
}

#[derive(Default)]
pub struct Gaps {
    /// By class name, so a slice index means the same groups in every process.
    pub groups: Vec<Group>,
}

/// Weight per open (never exercised) entry; a group with none left keeps a trickle.
const OPEN: f32 = 8.0;
const DONE: f32 = 0.2;
/// Groups are dealt round-robin into this many slices; a bot group favours the slice picked by
/// its scenario's seed and its own index, by [`FOCUS`].
const SLICES: usize = 4;
const FOCUS: f32 = 3.0;

impl Gaps {
    pub fn build(surface: &Surface, truth: &Truth, items_json: Option<&str>) -> Self {
        let mut by: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for (i, e) in surface.rpcs.iter().enumerate().filter(|(_, e)| e.generic()) {
            by.entry(e.ty.clone()).or_default().push(i);
        }
        let classes: HashSet<String> = by.keys().cloned().collect();
        let mut routes = routes::build(truth, items_json, &classes);
        let groups = by
            .into_iter()
            .filter_map(|(class, entries)| {
                let routes = routes.remove(&class)?;
                let names: Vec<String> = routes.iter().map(|r| match r {
                    Setup::Hold { itemid } => format!("hold {itemid}"),
                    Setup::Spawn { prefab } => truth.short(*prefab),
                }).collect();
                tracing::debug!(class, entries = entries.len(), ?names, "gap group");
                Some(Group { class, entries, routes })
            })
            .collect();
        Self { groups }
    }

    pub fn keys(&self, surface: &Surface, g: usize) -> Vec<String> {
        self.groups[g].entries.iter().map(|i| surface.rpcs[*i].key()).collect()
    }

    /// Entries of group `g` no run nor this process has exercised.
    pub fn open(&self, sh: &Shared, g: usize) -> usize {
        let s = &sh.surface;
        self.groups[g].entries.iter().filter(|i| sh.times_exercised(&s.rpcs[**i].key()) == 0).count()
    }

    /// The pick weight of group `g` for a bot of `bot_group`.
    pub fn weight(&self, sh: &Shared, g: usize, bot_group: usize) -> f32 {
        let w = match self.open(sh, g) {
            0 => DONE,
            n => OPEN * n as f32,
        };
        if g % SLICES == (sh.cfg.seed as usize + bot_group) % SLICES { w * FOCUS } else { w }
    }
}
