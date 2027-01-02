//! `NpcShootingComponent` on the server (rsf-ai `scientist::shooting`): its `Update`, each frame
//! the scientist is awake and alive, over its `NpcWeapon`; after ServerMgr's whole Update
//! (tick.rs `guns`).

use bevy_ecs::prelude::*;
use rsf_ai::math::V3;
use rsf_ai::scientist::shooting::{self, Ammo, ShootEnv, Shooting, TargetPlayer, Weapon};
use rsf_ai::senses::Senses;
use rsf_ai::vision::{Sight, Status};

use super::Parts;
use crate::animal::brain::sight::{ServerSight, occluded};
use crate::animal::brain::{Ai, noise, with_ai};
use crate::entity::held_port::{UseParams, UsePose, lights_on, parent, server_use_with};
use crate::entity::{NetId, NetIndex, Networkable, bounds};
use crate::guns::magazine::{Magazine, set_ammo_count, weapon_fields};
use crate::npc::weapon::{NpcWeapon, set_lights_on};
use crate::truth::{ItemDefinitions, Prefabs, StringPool};

/// `CanShootFromAt`'s `IsLineOccluded` mask.
pub(super) const SHOT_MASK: i32 = 1_218_519_297;
/// `BaseEntity.Signal.Reload`.
const SIGNAL_RELOAD: i32 = 3;

/// The component, and its gun's `lastReloadTime` (nothing else reloads that gun).
#[derive(Debug, Clone)]
pub(crate) struct Gun {
    pub shooting: Shooting,
    last_reload_time: f32,
}

impl Gun {
    /// `toggleAttachmentLightAtNight` as the gun's rolled mod tells it.
    pub fn new(world: &World, npc: Entity, fields: Shooting) -> Self {
        let flashlight = world.get_resource::<ItemDefinitions>().and_then(|d| d.by_name("weapon.mod.flashlight")).map(|d| d.itemid);
        let mods = world.get::<NpcWeapon>(npc).and_then(|w| w.0.contents.as_ref());
        let toggle_light_at_night = mods.is_some_and(|c| c.items.iter().any(|i| Some(i.itemid) == flashlight));
        Self { shooting: Shooting { toggle_light_at_night, ..fields }, last_reload_time: f32::NEG_INFINITY }
    }
}

fn entity(world: &World, id: u64) -> Option<Entity> {
    world.resource::<NetIndex>().0.get(&NetId(id)).copied()
}

fn gun_of(world: &World, npc: Entity) -> Option<Entity> {
    entity(world, world.get::<NpcWeapon>(npc)?.0.held_entity)
}

/// port: BaseProjectile.ServerIsReloading
#[crate::probe::hit]
pub(super) fn server_is_reloading(world: &World, npc: Entity, gun: &Gun) -> bool {
    let reload = gun_of(world, npc).and_then(|g| weapon_fields(world, g)).map(|f| f.reload_time);
    reload.is_some_and(|t| crate::determinism::start::time(world) < gun.last_reload_time + t)
}

/// port: BaseProjectile.ServerReload
/// (a Gen2 guard's gun: no owner player.)
#[crate::probe::hit]
fn server_reload(world: &mut World, npc: Entity, state: &mut Gun) {
    let Some(gun) = gun_of(world, npc) else { return };
    let (Some(f), Some(m)) = (weapon_fields(world, gun), world.get::<Magazine>(gun).copied()) else { return };
    if server_is_reloading(world, npc, state) {
        return;
    }
    state.last_reload_time = crate::determinism::start::time(world);
    crate::entity::attack::start_attack_cooldown(world, gun, None, f.reload_time);
    if f.send_reload_signal_from_server {
        crate::entity::rpc::signal_broadcast_no_arg(world, gun, SIGNAL_RELOAD, 0);
    }
    set_ammo_count(world, gun, m.capacity);
}

/// The component's `Update` for scientist `e`, its parts lent out.
pub(super) fn update(world: &mut World, ai: &mut Ai, e: Entity, parts: &mut Parts, now: f64) {
    let mut shooting = parts.gun.shooting.clone();
    shooting::update(&mut shooting, &mut Trigger { w: world, ai, e, parts, now });
    parts.gun.shooting = shooting;
}

/// port: Rust.Ai.Gen2.Trans_IsMuzzleClear_Slow.EvaluateAtInterval
#[crate::probe::hit]
pub(super) fn is_muzzle_clear(world: &mut World, ai: &mut Ai, e: Entity, parts: &mut Parts, now: f64) -> bool {
    let shooting = parts.gun.shooting.clone();
    let mut env = Trigger { w: world, ai, e, parts, now };
    let Some(target) = env.find_target() else { return false };
    let Some(lkp) = env.find_lkp(target, false, false, true) else { return false };
    let muzzle = shooting.get_muzzle_estimated_position_on_server(&env, lkp, false);
    let point = shooting::get_entity_point_to_shoot_at(env.bounds_extents(target), lkp);
    shooting.can_shoot_from_at(&mut env, muzzle, point)
}

struct Trigger<'a> {
    w: &'a mut World,
    ai: &'a mut Ai,
    e: Entity,
    parts: &'a mut Parts,
    now: f64,
}

impl Trigger<'_> {
    fn gun(&self) -> Option<Entity> {
        gun_of(self.w, self.e)
    }

    fn senses<R>(&mut self, f: impl FnOnce(&mut Sight, &mut Senses, &ServerSight, f64) -> R) -> R {
        let sw = ServerSight { me: Some(self.e), ..ServerSight::new(self.w, self.ai) };
        f(&mut self.parts.sight, &mut self.parts.senses, &sw, self.now)
    }
}

/// A draw site as `rand` names it.
fn site(s: &'static str) -> &'static str {
    s.strip_prefix("Rust.Ai.Gen2.").unwrap_or(s)
}

impl ShootEnv for Trigger<'_> {
    fn now(&self) -> f64 {
        self.now
    }
    fn is_server(&self) -> bool {
        true
    }
    fn weapon_parented(&self) -> bool {
        self.gun().is_some_and(|g| parent(self.w, g) == Some(self.e))
    }
    fn log_issues(&self) -> bool {
        false
    }
    fn log_error(&mut self, msg: String) {
        tracing::error!("{msg}");
    }
    fn dead(&self) -> bool {
        self.w.get::<crate::combat::hurt::Combat>(self.e).is_some_and(|c| c.dead)
    }
    // TODO(exact): a FlameThrower (every scientist2 prefab's weaponItemDefinition is an mp5)
    fn weapon(&self) -> Option<Weapon> {
        let g = self.gun()?;
        let attack = self.w.resource::<Prefabs>().get(self.w.get::<Networkable>(g)?.prefab_id)?.fields.npc.ai_attack?;
        let f = weapon_fields(self.w, g)?;
        let contents = self.w.get::<Magazine>(g)?.contents;
        let ammo = Ammo::Projectile { contents, built_in_size: f.magazine.built_in_size };
        Some(Weapon { ammo, effective_range: attack.effective_range, repeat_delay: f.repeat_delay })
    }
    fn server_is_reloading(&self) -> bool {
        server_is_reloading(self.w, self.e, &self.parts.gun)
    }
    fn has_attack_cooldown(&self) -> bool {
        self.gun().is_some_and(|g| crate::entity::attack::has_attack_cooldown(self.w, g))
    }
    fn lights_on(&self) -> bool {
        self.gun().is_some_and(|g| lights_on(self.w, g))
    }
    fn set_lights_on(&mut self, on: bool) {
        if let Some(g) = self.gun() {
            set_lights_on(self.w, g, on);
        }
    }
    fn is_night(&self) -> bool {
        crate::metabolism::sun::is_night(self.w)
    }
    fn is_day(&self) -> bool {
        !self.is_night()
    }
    fn find_target(&mut self) -> Option<u64> {
        self.senses(|s, senses, w, now| s.find_target(senses, w, now))
    }
    fn visibility_status(&mut self, target: u64) -> Option<Status> {
        self.senses(|s, senses, w, now| s.visibility_status(senses, w, target, now).cloned())
    }
    fn find_lkp(&mut self, target: u64, height_offset: bool, predict: bool, ignore_crouch: bool) -> Option<V3> {
        self.senses(|s, senses, w, now| s.find_lkp(senses, w, target, height_offset, predict, ignore_crouch, now))
    }
    fn agent_sprinting(&self) -> bool {
        self.parts.agent.as_ref().is_some_and(super::senses::sprinting)
    }
    fn position(&self) -> V3 {
        self.parts.agent.as_ref().map(|a| a.position).or_else(|| super::pose(self.w, self.e).map(|p| p.0)).unwrap_or_default()
    }
    fn rotation(&self) -> [f32; 4] {
        self.parts.agent.as_ref().map(|a| a.rotation).or_else(|| super::pose(self.w, self.e).map(|p| p.1)).unwrap_or([0.0, 0.0, 0.0, 1.0])
    }
    fn scale(&self) -> V3 {
        let s = bounds::scale_of(self.w, self.e);
        [s.x, s.y, s.z]
    }
    fn eye_position(&self) -> V3 {
        super::eye_position(self.w, self.e, self.position())
    }
    fn bounds_extents(&self, target: u64) -> V3 {
        let n = entity(self.w, target).and_then(|e| self.w.get::<Networkable>(e));
        let b = n.and_then(|n| self.w.resource::<Prefabs>().get(n.prefab_id)?.bounds);
        b.map_or([0.0; 3], |b| [b.extents.x, b.extents.y, b.extents.z])
    }
    fn target_player(&self, target: u64) -> Option<TargetPlayer> {
        let e = entity(self.w, target).filter(|&e| self.w.get::<crate::entity::player::Player>(e).is_some() && !crate::npc::is(self.w, e))?;
        let v = crate::emit::live::player::estimated_velocity(self.w, e);
        Some(TargetPlayer {
            running: crate::entity::player_move::is_running(self.w, e),
            estimated_velocity: [v.x, v.y, v.z],
            estimated_speed: crate::emit::live::player::estimated_speed(self.w, e),
        })
    }
    fn line_occluded(&mut self, a: V3, b: V3) -> bool {
        occluded(self.w, a, b, SHOT_MASK)
    }
    fn range_int(&mut self, s: &'static str, min: i32, max: i32) -> i32 {
        crate::rand::range_int(self.w, site(s), min, max)
    }
    fn range(&mut self, s: &'static str, min: f32, max: f32) -> f32 {
        crate::rand::range(self.w, site(s), min, max)
    }
    fn value(&mut self, s: &'static str) -> f32 {
        crate::rand::value(self.w, site(s))
    }
    fn server_use(&mut self, damage_modifier: f32, origin: V3, forward: V3) {
        let Some(g) = self.gun() else { return };
        let v = |p: V3| rsf_physics::v3(p[0], p[1], p[2]);
        let p = UseParams { damage_modifier, speed_modifier: 1.0, origin_override: Some((v(origin), v(forward))), use_bullet_thickness: false, use_protection_for_npcs: true };
        with_ai(self.w, self.ai, |w| server_use_with(w, g, &p, UsePose::default()));
    }
    fn server_reload(&mut self) {
        server_reload(self.w, self.e, &mut self.parts.gun);
    }
    fn client_rpc(&mut self, name: &'static str) {
        let id = self.w.resource::<StringPool>().get(name);
        crate::entity::rpc::rpc_to_group(self.w, self.e, id, Vec::new());
    }
    fn on_npc_weapon_shot(&mut self, target: u64, aim: V3) {
        noise::npc_weapon_shot(self.w, target, aim);
    }
}
