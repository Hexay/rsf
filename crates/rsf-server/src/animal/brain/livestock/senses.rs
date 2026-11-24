//! The animal's own `SenseComponent` calls from the FSM env, over the world's sense facts.

use rsf_ai::senses::Facts;
use rsf_ai::vision::SightWorld;

use super::super::Ai;
use super::super::sight::{ServerSight, target_facts_read};
use super::host::Ls;

impl Ls {
    fn sight_ai(&self) -> Option<&Ai> {
        self.world().get_resource::<Ai>().or(self.ai.as_deref())
    }

    fn facts_of(&self, id: u64) -> Option<Facts> {
        let ai = self.sight_ai()?;
        ServerSight { me: Some(self.entity), ..ServerSight::new(self.world(), ai) }.facts(id)
    }

    /// `SenseComponent.TrySetTarget(id)` (bypassCooldown true), then the tick's target facts
    /// re-read so later leaves this tick see it, as vanilla's reads of `Target` do.
    pub fn try_set_target(&mut self, id: u64) {
        let Some(f) = self.facts_of(id) else { return self.unported("SenseComponent.TrySetTarget (no Ai)") };
        let now = self.h.now;
        self.h.parts.senses.try_set_target(Some(&f), true, now);
        self.h.target = self.sight_ai().and_then(|ai| target_facts_read(self.world(), self.entity, ai, &self.h.parts.senses, now));
        self.h.target_mounted = super::super::host::mounted_of(self.world(), self.h.target.as_ref());
    }
}
