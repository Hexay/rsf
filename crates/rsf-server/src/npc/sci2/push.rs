//! A scientist and its allies: whom its senses know, the rush or search one sends another on, and where the
//! others around are heading.

use rsf_ai::agent::space;
use rsf_ai::math::{self, V3};
use rsf_ai::scientist::rush::Ally;
use rsf_ai::scientist::target::Payload;

use super::Sci2Brain;
use super::host::Host;
use crate::animal::brain::sight::{ServerSight, cell};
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
        let Some(rush) = brain.handles.rush else { return false };
        brain.fsm.trigger(now, rush, Some(payload));
        true
    }

    /// `ally` searches too, when it is after `target` itself.
    pub(super) fn search_along(&mut self, ally: u64, target: u64) {
        let (now, sense_now) = (self.now, self.sense_now);
        let Some(e) = self.w.resource::<NetIndex>().0.get(&NetId(ally)).copied() else { return };
        let Some(mut parts) = self.w.get_mut::<Sci2Brain>(e).and_then(|mut b| b.parts.take()) else { return };
        let p = parts.get_mut();
        let sw = ServerSight { me: Some(e), ..ServerSight::new(&self.w, &self.ai) };
        let after = p.sight.find_target(&mut p.senses, &sw, sense_now);
        let Some(mut brain) = self.w.get_mut::<Sci2Brain>(e) else { return };
        brain.parts = Some(parts);
        if after == Some(target)
            && let Some(search) = brain.handles.search
        {
            brain.fsm.trigger(now, search, None);
        }
    }

    // TODO(exact): within a grid cell vanilla's order is its HashSet's, ours net ids'; a GetBrainsInSphere probe with 3+ guards in a cell settles it
    pub(super) fn others_heading(&mut self, centre: V3, radius: f32) -> Vec<V3> {
        let mut near = Vec::new();
        for &(id, e) in super::scientists(&mut self.w).iter() {
            let Some(p) = self.w.get::<Transform>(e).map(|t| [t.position.x, t.position.y, t.position.z]) else { continue };
            let d = math::sub(p, centre);
            if e == self.e || math::dot(d, d) > radius * radius || is_dead(&self.w, e) {
                continue;
            }
            let heading = self.w.get_mut::<Sci2Brain>(e).and_then(|mut b| {
                let a = b.parts.as_mut()?.get_mut().agent.as_ref().filter(|a| a.following)?;
                Some(space::to_world(a.space.as_ref(), *a.last_valid_path.last()?))
            });
            near.push(((cell(p[0]), cell(p[2]), id), heading.unwrap_or(p)));
        }
        near.sort_unstable_by_key(|n| n.0);
        near.into_iter().map(|n| n.1).collect()
    }

    pub(super) fn sighted(&mut self, id: u64, at: V3) {
        let Some(me) = super::senses::owner(&self.w, self.e, &self.parts, self.sense_now) else { return };
        self.with_senses(|s, _, w, _| s.simulate_sighting(w, &me, id, at));
    }
}
