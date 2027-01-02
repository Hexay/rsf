//! A scientist and its allies: whom its senses know, and the rush one sends another on.

use rsf_ai::math::V3;
use rsf_ai::scientist::rush::Ally;
use rsf_ai::scientist::target::Payload;

use super::Sci2Brain;
use super::host::Host;
use crate::combat::health_port::is_dead;
use crate::entity::bounds::center_point;
use crate::entity::{NetId, NetIndex, Transform};

impl Host {
    /// `Senses.GetPerceivedAllies`, each with its place and whether it shares the owner's zone.
    pub(super) fn allies(&mut self) -> Vec<Ally> {
        let w = &self.w;
        let entity = |id: u64| w.resource::<NetIndex>().0.get(&NetId(id)).copied();
        let mut known = Vec::new();
        self.parts.sight.allies.perceived(|id| entity(id).is_some_and(|e| !is_dead(w, e)), &mut known);
        let known: Vec<_> = known.into_iter().filter_map(|id| Some((id, entity(id)?))).collect();
        let mut out = Vec::with_capacity(known.len());
        for (id, e) in known {
            let Some(p) = self.w.get::<Transform>(e).map(|t| t.position) else { continue };
            let c = center_point(&self.w, e);
            let zone = self.w.get_mut::<Sci2Brain>(e).and_then(|mut b| Some(b.parts.as_mut()?.get_mut().zone.component.zone));
            let own = &self.parts.zone;
            let same_zone = own.component.is_in_same_zone(&own.zones, zone, [c.x, c.y, c.z]);
            out.push(Ally { id, position: [p.x, p.y, p.z], same_zone });
        }
        out
    }

    pub(super) fn push(&mut self, ally: u64, payload: Payload) -> bool {
        let now = self.now;
        let Some(e) = self.w.resource::<NetIndex>().0.get(&NetId(ally)).copied() else { return false };
        let Some(mut brain) = self.w.get_mut::<Sci2Brain>(e) else { return false };
        let rush = brain.handles.rush;
        brain.fsm.trigger(now, rush, Some(payload));
        true
    }

    pub(super) fn sighted(&mut self, id: u64, at: V3) {
        let Some(me) = super::senses::owner(&self.w, self.e, &self.parts, self.sense_now) else { return };
        self.with_senses(|s, _, w, _| s.simulate_sighting(w, &me, id, at));
    }
}
