//! `Arms` for [`Live`]: the held weapon (`AttackEntity` + magazine or flamethrower fuel), range,
//! reloads and the trigger. The 0.01 s `TriggerDown` repeat runs once per frame while held:
//! lockstep's invoke (its `curList` slot; a world check's census gives vanilla's), else the brain
//! frame.

use bevy_ecs::prelude::*;
use rsf_ai::math::{V3, distance};
use rsf_npc::reload::{HeldReload, ReloadHost};
use rsf_npc::weapons::{Arms, Fire, Weapon, WeaponKind};

use super::Live;
use super::host::pv;
use crate::entity::attack::AttackCooldown;
use crate::entity::inventory::PlayerInventory;
use crate::entity::invoke_handler::{InvokeHandler, cancel_invoke, invoke_randomized};
use crate::entity::{NetId, NetIndex, Networkable};
use crate::guns::magazine::Magazine;
use crate::item::moves::BELT;
use crate::truth::Prefabs;
use crate::truth::npc_fields::AiAttack;

/// The NPC's active item's held entity.
pub(super) fn held(world: &World, npc: Entity) -> Option<Entity> {
    let inv = world.get::<PlayerInventory>(npc)?;
    let item = inv.containers.0[BELT].items.iter().find(|i| i.uid == inv.active_item)?;
    world.resource::<NetIndex>().0.get(&NetId(item.held_entity)).copied()
}

fn ai_attack(world: &World, gun: Entity) -> Option<AiAttack> {
    world.resource::<Prefabs>().get(world.get::<Networkable>(gun)?.prefab_id)?.fields.npc.ai_attack
}

/// `HumanNPC`'s fire fields (shortRange, damageScale, …) at InitializeAI.
pub(super) fn fire_of(world: &World, npc: Entity) -> Fire {
    let h = world.get::<Networkable>(npc).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id)?.fields.npc.human);
    Fire {
        short_range: h.map_or(10.0, |h| h.short_range),
        attack_length_max_short_range_scale: h.map_or(1.0, |h| h.attack_length_max_short_range_scale),
        damage_scale: h.map_or(1.0, |h| h.damage_scale),
        last_gun_shot_time: f32::NEG_INFINITY,
        ..Fire::default()
    }
}

/// `HumanNPC.AmmoFractionRemaining` (`AmmoFraction`: BaseProjectile's or FlameThrower's).
pub(super) fn ammo_fraction(world: &World, npc: Entity) -> f32 {
    let Some(g) = held(world, npc) else { return 0.0 };
    if let Some((ammo, max)) = flame_ammo(world, g) {
        return ammo as f32 / max as f32;
    }
    world.get::<Magazine>(g).map_or(0.0, |m| if m.capacity > 0 { m.contents as f32 / m.capacity as f32 } else { 0.0 })
}

/// A flamethrower's `ammo` and `maxAmmo`.
fn flame_ammo(world: &World, gun: Entity) -> Option<(i32, i32)> {
    Some((crate::weapons::flamethrower::ammo(world, gun)?, crate::weapons::flamethrower::fields(world, gun)?.max_ammo))
}

/// `NPCPlayer.AttemptReload` (rsf-npc's port over [`ReloadHost`]).
pub(super) fn attempt_reload(h: &mut Live) {
    rsf_npc::reload::attempt_reload(h);
}

impl ReloadHost for Live<'_> {
    fn attack_entity(&mut self) -> Option<HeldReload> {
        let g = held(self.w, self.e)?;
        ai_attack(self.w, g)?;
        if let Some((ammo, max_ammo)) = flame_ammo(self.w, g) {
            return Some(HeldReload::FlameThrower { ammo, max_ammo });
        }
        Some(match self.w.get::<Magazine>(g) {
            Some(m) => HeldReload::Projectile { contents: m.contents, capacity: m.capacity },
            None => HeldReload::Other,
        })
    }
    fn server_reload(&mut self) {
        if let Some(g) = held(self.w, self.e) {
            any_server_reload(self, g);
        }
    }
}

/// `attackEntity.ServerReload()`: FlameThrower's or BaseProjectile's.
fn any_server_reload(h: &mut Live, gun: Entity) {
    if h.w.get::<crate::weapons::flamethrower::FlameThrower>(gun).is_some() {
        crate::weapons::flamethrower::server_reload(h.w, gun);
    } else {
        server_reload(h, gun);
    }
}

/// port: BaseProjectile.ServerReload (an NPC's: infinite ammo)
#[crate::probe::hit]
fn server_reload(h: &mut Live, gun: Entity) {
    let reload = crate::guns::magazine::weapon_fields(h.w, gun).map_or(1.0, |f| f.reload_time);
    let next_attack_time = h.now() + reload;
    h.w.entity_mut(gun).insert(AttackCooldown { next_attack_time });
    if let Some(c) = h.w.get::<Magazine>(gun).map(|m| m.capacity) {
        crate::guns::magazine::set_ammo_count(h.w, gun, c);
    }
}

impl Live<'_> {
    /// port: HumanNPC.IsTargetInRange
    /// (`EngagementRange` = effectiveRange × (aiOnlyInRange ? 1 : 2) × the brain's AttackRangeMultiplier,
    /// SenseRange unarmed.)
    #[crate::probe::hit]
    pub(super) fn target_in_range(&self, target: u64) -> (bool, f32) {
        let Some(t) = self.pos_of(target) else { return (false, 0.0) };
        let d = distance(t, self.me());
        let p = &self.b.class.prefab;
        let range = held(self.w, self.e)
            .and_then(|g| ai_attack(self.w, g))
            .map_or(p.senses.max_range, |a| a.effective_range * if a.ai_only_in_range { 1.0 } else { 2.0 } * p.attack_range_multiplier);
        (d <= range, d)
    }
}

impl Arms for Live<'_> {
    fn time(&self) -> f32 {
        self.now()
    }
    fn eyes_position(&mut self) -> V3 {
        self.eyes()
    }
    fn eyes_forward(&mut self) -> V3 {
        self.b.eyes.forward()
    }
    fn center_point(&mut self, target: u64) -> V3 {
        self.ent(target).map_or([0.0; 3], |t| pv(crate::entity::bounds::center_point(self.w, t)))
    }
    fn is_target_in_range(&mut self, target: u64) -> (bool, f32) {
        self.target_in_range(target)
    }
    fn weapon(&mut self) -> Option<Weapon> {
        let g = held(self.w, self.e)?;
        let a = ai_attack(self.w, g)?;
        let kind = match (self.w.get::<Magazine>(g), crate::weapons::flamethrower::ammo(self.w, g)) {
            (Some(m), _) => WeaponKind::Projectile { contents: m.contents, next_attack_time: self.w.get::<AttackCooldown>(g).map_or(f32::NEG_INFINITY, |c| c.next_attack_time) },
            (None, Some(ammo)) => WeaponKind::FlameThrower { ammo },
            (None, None) => WeaponKind::Other,
        };
        Some(Weapon { kind, attack_length_min: a.attack_length_min, attack_length_max: a.attack_length_max, attack_spacing: a.attack_spacing })
    }
    fn server_reload(&mut self) {
        if let Some(g) = held(self.w, self.e) {
            any_server_reload(self, g);
        }
    }
    /// `attackEntity.ServerUse(new HeldEntityServerUseParams(damageScale, 1f, null))`
    fn server_use(&mut self, damage_scale: f32) {
        use crate::entity::held_port::{UseParams, UsePose, server_use_with};
        let Some(g) = held(self.w, self.e) else { return };
        let eyes = self.eyes();
        let fwd = self.b.eyes.forward();
        let pose = UsePose { eyes: Some((rsf_physics::v3(eyes[0], eyes[1], eyes[2]), rsf_physics::v3(fwd[0], fwd[1], fwd[2]))), ..Default::default() };
        server_use_with(self.w, g, &UseParams { damage_modifier: damage_scale, ..UseParams::DEFAULT }, pose);
    }
    fn is_invoking_trigger_down(&mut self) -> bool {
        self.b.trigger_held
    }
    fn invoke_trigger_down(&mut self) {
        self.b.trigger_held = true;
        invoke_randomized(self.w, self.e, TRIGGER_DOWN, 0.0, 0.01, 0.0);
    }
    fn cancel_trigger_down(&mut self) {
        self.b.trigger_held = false;
        cancel_invoke(self.w, self.e, TRIGGER_DOWN);
    }
    fn range(&mut self, min: f32, max: f32) -> f32 {
        crate::rand::range(self.w, "NPCPlayer.ShotTest", min, max)
    }
}

pub const TRIGGER_DOWN: &str = "NPCPlayer.TriggerDown";

/// The repeating `TriggerDown` invoke's run for this frame when no lockstep invoke handler runs it.
pub(super) fn trigger_repeat(h: &mut Live) {
    if h.w.get_resource::<InvokeHandler>().is_none() {
        trigger_once(h);
    }
}

/// `NPCPlayer.TriggerDown` (its 0.01 s invoke under lockstep).
pub fn trigger_down(world: &mut World, e: Entity) {
    super::with_brain(world, e, trigger_once);
}

fn trigger_once(h: &mut Live) {
    if h.b.trigger_held {
        let mut f = h.b.fire;
        f.trigger_down(h);
        h.b.fire = f;
    }
}
