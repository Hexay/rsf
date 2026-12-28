//! The engine side of `rsf_deploy::traps::TrapEnv`: flags, invokes, corpses, hits, the explosion.

use bevy_ecs::prelude::*;
use rsf_deploy::env::Env;
use rsf_deploy::traps::{LandmineDef, Trap, TrapEnv, damage::COUNT};
use rsf_physics::Vec3 as PVec3;

use super::Timer;
use crate::combat::hit::HitInfo;
use crate::deployable::ctx;
use crate::farming::entity_of;
use crate::weapons::radius_damage::{RadiusDamage, radius_damage};

/// `Vis.Entities`' Ragdoll layer mask (RadialResetCorpses).
const RAGDOLL: i32 = 512;
const RADIAL_RESET_RADIUS: f32 = 5.0;

/// A landmine's `LandmineDef` from its prefab fields (default for a bear trap).
pub fn landmine_def(world: &World, e: Entity) -> LandmineDef {
    let Some(f) = ctx::prefab(world, e).and_then(|p| p.fields.base.landmine.clone()) else { return LandmineDef::default() };
    LandmineDef {
        min_radius: f.min_explosion_radius,
        radius: f.explosion_radius,
        damage: f.damage_types.iter().map(|&(t, a)| (t as i32, a)).collect(),
        vibration_level: f.vibration_level,
    }
}

fn p3(v: [f32; 3]) -> PVec3 {
    rsf_physics::v3(v[0], v[1], v[2])
}

pub struct WorldEnv<'w>(pub &'w mut World);

impl WorldEnv<'_> {
    fn ent(&self, id: u64) -> Option<Entity> {
        entity_of(self.0, id)
    }

    /// `ent`'s pending trap timer `method`.
    fn timer(&mut self, ent: u64, method: &str) -> Option<(Entity, crate::deployable::Timer)> {
        Some((self.ent(ent)?, crate::deployable::Timer::Traps(Timer::of(method)?)))
    }
}

impl Env for WorldEnv<'_> {
    fn can_build(&mut self, player: u64) -> bool {
        entity_of(self.0, player).is_some_and(|p| crate::privilege::lookup::can_build(self.0, p))
    }
}

impl TrapEnv for WorldEnv<'_> {
    fn set_flag(&mut self, t: &mut Trap, flag: i32, on: bool) {
        let Some(e) = self.ent(t.id) else { return };
        ctx::set_local(self.0, e, flag, on);
        t.flags = ctx::flags(self.0, e);
    }

    fn send_network_update(&mut self, ent: u64) {
        if let Some(e) = self.ent(ent) {
            ctx::update(self.0, e);
        }
    }

    fn invoke(&mut self, ent: u64, method: &'static str, delay: f32) {
        let Some((e, timer)) = self.timer(ent, method) else { return };
        let step = self.0.get_resource::<crate::clocks::fixed::FixedSteps>().and_then(|s| s.now);
        match step.filter(|_| !crate::entity::invoke_lockstep::on_handler(self.0)) {
            // a trigger callback's `Time.time` is the step's, not the frame's
            Some(now) => crate::entity::invoke::schedule_from(self.0, e, crate::entity::invoke::Invoke::Deployable(timer), now, delay),
            None => ctx::invoke(self.0, e, timer, delay),
        }
    }

    fn cancel_invoke(&mut self, ent: u64, method: &'static str) {
        if let Some((e, timer)) = self.timer(ent, method) {
            ctx::cancel(self.0, e, timer);
        }
    }

    /// The engine part of `BearTrap.RadialResetCorpses`: `BaseCorpse.ResetRemovalTime(duration)`.
    fn reset_corpses(&mut self, t: &Trap, duration: f32) {
        let near = crate::weapons::explosive::radius::vis_entities(self.0, p3(t.pos), RADIAL_RESET_RADIUS, RAGDOLL);
        for c in near {
            let corpse = self.0.get::<crate::combat::corpse::PlayerCorpse>(c).is_some()
                || self.0.get::<crate::animal::corpse::AnimalCorpse>(c).is_some();
            if corpse {
                crate::combat::corpse::reset_removal_time_for(self.0, c, duration);
            }
        }
    }

    fn alive(&mut self, ent: u64) -> bool {
        self.ent(ent).is_some()
    }

    fn on_attacked_fn(&mut self, ent: u64) -> String {
        let player = self.ent(ent).is_some_and(|e| self.0.get::<crate::entity::player::Player>(e).is_some());
        if player { "BasePlayer.OnAttacked" } else { "BaseCombatEntity.OnAttacked" }.into()
    }

    /// `new HitInfo(trap, target, Bite, 50, position)` + Stab → `target.OnAttacked`.
    fn attack(&mut self, target: u64, trap: u64, types: &[f32; COUNT], pos: [f32; 3]) {
        let (Some(t), Some(src)) = (self.ent(target), self.ent(trap)) else { return };
        let mut h = HitInfo { initiator: Some(src), hit_entity: Some(t), hit_position_world: p3(pos), point_start: p3(pos), ..Default::default() };
        h.damage_types.0 = *types;
        crate::melee::on_attacked(self.0, t, &mut h);
    }

    /// `Hurt(amount)`: `BaseCombatEntity.Hurt` (no OnAttacked), then its death.
    fn hurt(&mut self, ent: u64, amount: f32) {
        let Some(e) = self.ent(ent) else { return };
        let at = crate::entity::bounds::position(self.0, e).unwrap_or_default();
        let mut info = HitInfo::new_damage(None, e, rsf_deploy::traps::damage::GENERIC, amount, at, at);
        info.use_protection = true;
        if let Some(dead) = crate::combat::structure::hurt(self.0, e, &mut info).killed(e) {
            crate::melee::on_died(self.0, dead, &info);
        }
    }

    /// The caller's: `melee::on_attacked` goes on to `BaseCombatEntity.OnAttacked`.
    fn base_on_attacked(&mut self, _ent: u64) {}

    fn center_point(&mut self, t: &Trap) -> [f32; 3] {
        let c = self.ent(t.id).map_or(p3(t.pos), |e| crate::entity::bounds::center_point(self.0, e));
        [c.x, c.y, c.z]
    }

    /// `health = +∞` (clamped to max), the effect at `PivotPoint` along `transform.up`, RadiusDamage.
    fn radius_damage(&mut self, t: &Trap, def: &LandmineDef, center: [f32; 3]) {
        let Some(e) = self.ent(t.id) else { return };
        let max = ctx::prefab(self.0, e).and_then(|p| p.start_health).unwrap_or(100.0);
        crate::combat::hurt::set_health(self.0, e, max);
        let effect = ctx::prefab(self.0, e).and_then(|p| p.fields.base.landmine.as_ref()).and_then(|f| f.explosion_effect.clone());
        if let Some(fx) = effect {
            let up = crate::entity::bounds::rotation_of(self.0, e).rotate(rsf_physics::v3(0.0, 1.0, 0.0));
            crate::weapons::effects::run_broadcast(self.0, &fx, p3(t.pos), up);
        }
        let p = RadiusDamage {
            attacker: Some(e),
            weapon: Some(e),
            pos: p3(center),
            min_radius: def.min_radius,
            radius: def.radius,
            damage: def.damage.iter().map(|&(ty, a)| (ty as usize, a)).collect(),
            layers: rsf_deploy::traps::EXPLOSION_LAYERS,
            ..Default::default()
        };
        radius_damage(self.0, &p);
    }

    fn seismic_notify(&mut self, center: [f32; 3], vibration: i32) {
        crate::io::device::seismic_notify(self.0, center, vibration);
    }

    fn is_destroyed(&mut self, ent: u64) -> bool {
        self.ent(ent).is_none()
    }

    fn kill(&mut self, ent: u64) {
        if let Some(e) = self.ent(ent) {
            crate::entity::kill::kill(self.0, e);
        }
    }

    fn give_landmine(&mut self, player: u64) {
        let Some(p) = self.ent(player) else { return };
        let id = self.0.resource::<crate::truth::ItemDefinitions>().by_name("trap.landmine").map(|d| d.itemid);
        if let Some(item) = id.and_then(|id| crate::item_create::create(self.0, id, 1)) {
            crate::gather::give::give_item(self.0, p, item, crate::gather::give::GiveReason::PickedUp);
        }
    }

    fn random_range_int(&mut self, min: i32, max: i32) -> i32 {
        crate::rand::range_int(self.0, "Landmine.RPC_Disarm", min, max)
    }

    fn random_range(&mut self, min: f32, max: f32) -> f32 {
        crate::rand::range(self.0, "Landmine.OnDied", min, max)
    }

    fn on_trigger(&mut self, trap: u64, ent: u64) -> bool {
        let (Some(t), Some(e)) = (self.ent(trap), self.ent(ent)) else { return false };
        crate::plugins::interact_hooks::pair(self.0, rsf_plugins::Hook::OnTrapTrigger, t, e)
    }
}
