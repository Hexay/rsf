//! BaseCombatEntity's health fields and calls (`combat::health_port`'s components).

use super::{EcsCx, H};
use crate::combat::health_port::{self, MaxHealthState};
use crate::emit::traits::*;
use crate::entity::player::{Player, life};

impl EcsCx<'_> {
    fn max_state(&mut self, this: H) -> bevy_ecs::world::Mut<'_, MaxHealthState> {
        let e = self.e(this);
        let mut ent = self.world.entity_mut(e);
        ent.insert_if_new(MaxHealthState::default());
        ent.into_mut::<MaxHealthState>().unwrap_or_else(|| unreachable!("inserted if new"))
    }
}

impl T_BaseCombatEntity for EcsCx<'_> {
    T_BaseCombatEntity_generated!();
    fn BaseCombatEntity__Save__nv(&mut self, this: H, _: H) {
        self.base_save(this)
    }

    // a field read: not via combat::state::health, whose `#[hit]` would record a Health callee
    fn BaseCombatEntity___health(&mut self, this: H) -> f32 {
        let e = self.e(this);
        match self.world.get::<Player>(e) {
            Some(p) => p.health,
            None => self.world.get::<crate::combat::hurt::Combat>(e).map_or(0.0, |c| c.health),
        }
    }

    fn set_BaseCombatEntity___health(&mut self, this: H, v: f32) {
        let e = self.e(this);
        match self.world.get_mut::<Player>(e) {
            Some(mut p) => p.health = v,
            None => crate::combat::hurt::set_health(&mut self.world, e, v),
        }
    }

    fn BaseCombatEntity___maxHealth(&mut self, this: H) -> f32 {
        crate::combat::max_health::base_max_health(&self.world, self.e(this))
    }

    fn set_BaseCombatEntity___maxHealth(&mut self, this: H, v: f32) {
        self.max_state(this).max = Some(v);
    }

    fn BaseCombatEntity__maxHealthOverride(&mut self, this: H) -> f32 {
        crate::combat::max_health::max_health_override(&self.world, self.e(this))
    }

    fn set_BaseCombatEntity__maxHealthOverride(&mut self, this: H, v: f32) {
        self.max_state(this).max_override = v;
    }

    /// `LifeState`: Alive 0, Dead 1.
    fn BaseCombatEntity__lifestate(&mut self, this: H) -> i32 {
        let e = self.e(this);
        match self.world.get::<Player>(e) {
            Some(p) => p.lifestate,
            None => i32::from(crate::combat::state::is_dead(&self.world, e)),
        }
    }

    fn set_BaseCombatEntity__lifestate(&mut self, this: H, v: i32) {
        let e = self.e(this);
        if let Some(mut p) = self.world.get_mut::<Player>(e) {
            p.lifestate = v;
        } else if self.world.get::<crate::combat::hurt::Combat>(e).is_some() {
            crate::combat::hurt::set_dead(&mut self.world, e, v == life::DEAD);
        } else {
            rsf_emit::unbound("lifestate of an entity without Combat");
        }
    }

    fn BaseCombatEntity__get_health(&mut self, this: H) -> f32 {
        health_port::get_health(&self.world, self.e(this))
    }

    fn BaseCombatEntity__set_health(&mut self, this: H, value: f32) {
        let e = self.e(this);
        health_port::set_health(&mut self.world, e, value);
    }

    fn BaseCombatEntity__IsDead(&mut self, this: H) -> bool {
        health_port::is_dead(&self.world, self.e(this))
    }

    fn BaseCombatEntity__IsAlive(&mut self, this: H) -> bool {
        health_port::is_alive(&self.world, self.e(this))
    }

    /// `base.Heal` from BasePlayer.Heal: the emitted BaseCombatEntity body.
    fn BaseCombatEntity__Heal__nv(&mut self, this: H, amount: f32) {
        crate::emit::emitted::emit_BaseCombatEntity__Heal(self, this, amount);
    }
}
