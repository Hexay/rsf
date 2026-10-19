//! When a frame is worth capturing: nothing loading, no prefab pending, streaming settled.

use crate::load::LoaderLink;
use crate::load::receive::LoadStats;
use crate::perf::{LoadGate, Perf, loading_idle};
use crate::spawn::PendingPrefab;
use crate::stream::Residency;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

#[derive(SystemParam)]
pub struct Readiness<'w, 's> {
    perf: Res<'w, Perf>,
    link: Res<'w, LoaderLink>,
    pending: Query<'w, 's, (), With<PendingPrefab>>,
    gate: Res<'w, LoadGate>,
    stats: Res<'w, LoadStats>,
    residency: Res<'w, Residency>,
}

impl Readiness<'_, '_> {
    /// Loading idle and texture streaming settled right now.
    pub fn idle(&self) -> bool {
        loading_idle(&self.link, self.pending.is_empty(), &self.gate, &self.stats)
            && self.residency.settled()
    }

    /// [`Self::idle`] and the first full load has happened.
    pub fn ready(&self) -> bool {
        self.perf.loaded.is_some() && self.idle()
    }
}
