//! `NPCPlayer.TryUseThrownWeapon` for [`Live`] (rsf-npc's `ThrowHost`), its `DoThrow` coroutine
//! (aim 1.5 s, then `ThrownWeapon.ServerThrow` at the target) and the scarecrows' shared
//! `NextBeanCanAllowedTime`.

use bevy_ecs::prelude::*;
use rsf_ai::math::{V3, normalized, sub};
use rsf_npc::thrown::ThrowHost;
use rsf_physics::Vec3 as PVec3;

use super::Live;
use super::host::pv;
use crate::entity::attack::{has_attack_cooldown, start_attack_cooldown};
use crate::entity::bounds::{center_point, eyes_position};
use crate::entity::inventory::PlayerInventory;
use crate::entity::{NetId, NetIndex, Networkable};
use crate::item::moves::BELT;
use crate::rand;
use crate::truth::Prefabs;
use crate::weapons::thrown::{create, spawn_thrown, thrown_fields, use_item_amount};
use crate::weapons::tumble::tumble;

/// `ScarecrowNPC.NextBeanCanAllowedTime` (a static: every scarecrow's).
#[derive(Resource, Default, Clone, Copy)]
pub struct NextBeanCan(pub f32);

/// `BaseEntity.Signal.Throw`.
const SIGNAL_THROW: i32 = 10;
const GRAVITY: f32 = -9.81;
/// `IsVisible(from, to)`'s mask.
const VISIBLE_MASK: i32 = 1_218_519_041;

fn is_thrown(world: &World, held: u64) -> Option<Entity> {
    let e = world.resource::<NetIndex>().0.get(&NetId(held)).copied()?;
    let p = world.get::<Networkable>(e)?.prefab_id;
    world.resource::<Prefabs>().get(p)?.is("ThrownWeapon").then_some(e)
}

impl ThrowHost for Live<'_> {
    fn time(&self) -> f32 {
        self.now()
    }
    fn position(&mut self) -> V3 {
        self.me()
    }
    fn center_point(&mut self) -> V3 {
        pv(center_point(self.w, self.e))
    }
    fn target_position(&mut self, target: u64) -> V3 {
        self.pos_of(target).unwrap_or_default()
    }
    /// port: NPCPlayer.FindThrownWeapon (the item's uid)
    #[crate::probe::hit]
    fn find_thrown_weapon(&mut self) -> Option<u64> {
        let inv = self.w.get::<PlayerInventory>(self.e)?;
        let mut belt: Vec<_> = inv.containers.0[BELT].items.iter().collect();
        belt.sort_by_key(|i| i.position);
        belt.into_iter().find(|i| is_thrown(self.w, i.held_entity).is_some()).map(|i| i.uid)
    }
    fn is_visible(&mut self, from: V3, to: V3) -> bool {
        let (f, t) = (rsf_physics::v3(from[0], from[1], from[2]), rsf_physics::v3(to[0], to[1], to[2]));
        crate::entity::guards::visible_specific_layers(self.w, self.e, f, t, VISIBLE_MASK)
    }
    /// port: NPCPlayer.UseThrownWeapon
    #[crate::probe::hit]
    fn use_thrown_weapon(&mut self, item: u64, target: u64) -> bool {
        crate::entity::inventory::update_active_item(self.w, self.e, item);
        let held = super::arms::held(self.w, self.e).and_then(|g| self.w.get::<Networkable>(g).map(|n| n.id.0));
        let Some(w) = held.filter(|&h| is_thrown(self.w, h).is_some()) else { return false };
        self.b.eyes.aiming = true;
        self.b.throwing = Some((w, target, self.now() + 1.5));
        true
    }
    fn is_scarecrow(&self) -> bool {
        crate::npc::is_scarecrow(self.w, self.e)
    }
    fn delay_next_bean_can(&mut self, now: f32) {
        self.w.insert_resource(NextBeanCan(now + 8.0));
    }
}

/// `DoThrow` after its 1.5 s wait: face the target, `ResetAttackCooldown`, `ServerThrow`,
/// aiming off, `Invoke(EquipTest, 0.5)`.
pub(super) fn due(h: &mut Live) {
    let Some((w, target, _)) = h.b.throwing.filter(|t| h.now() >= t.2) else { return };
    h.b.throwing = None;
    let to = h.pos_of(target);
    if let (Some(to), Some(weapon)) = (to, is_thrown(h.w, w)) {
        // a thrown weapon's ModifyAIAim is a no-op
        if let Some(q) = h.set_aim_direction(normalized(sub(to, h.me()))) {
            h.turn(q);
        }
        h.w.entity_mut(weapon).remove::<crate::entity::attack::AttackCooldown>();
        server_throw(h, weapon, to);
    }
    h.b.eyes.aiming = false;
    crate::entity::invoke_handler::invoke_randomized(h.w, h.e, "NPCPlayer.EquipTest", 0.5, -1.0, 0.0);
}

/// port: ThrownWeapon.GetThrowVelocity
#[crate::probe::hit]
fn throw_velocity(from: V3, to: V3, aim: PVec3) -> f32 {
    let v = sub(to, from);
    let flat = (v[0] * v[0] + v[2] * v[2]).sqrt();
    let aim_flat = (aim.x * aim.x + aim.z * aim.z).sqrt();
    (0.5 * GRAVITY * flat * flat / (aim_flat * (aim_flat * v[1] - aim.y * flat))).sqrt()
}

/// port: ThrownWeapon.ServerThrow
/// From the eyes along the body's forward lifted 10° (20° when that has no solution, else 5 m/s).
#[crate::probe::hit]
fn server_throw(h: &mut Live, weapon: Entity, target: V3) {
    let Some(f) = thrown_fields(h.w, weapon) else { return };
    if has_attack_cooldown(h.w, weapon) {
        return;
    }
    let eye = eyes_position(h.w, h.e);
    let fwd = crate::combat::player::body_forward(h.w, h.e);
    crate::entity::rpc::signal_broadcast(h.w, weapon, SIGNAL_THROW, "", 0);
    let lift = |deg: f32| {
        use crate::math::unity::{angle_axis, rotate};
        fwd + rotate(angle_axis(deg, rsf_physics::v3(1.0, 0.0, 0.0)), rsf_physics::Vec3::UP)
    };
    let mut aim = lift(10.0);
    let mut speed = throw_velocity(pv(eye), target, aim);
    if speed.is_nan() {
        aim = lift(20.0);
        speed = throw_velocity(pv(eye), target, aim);
        if speed.is_nan() {
            speed = 5.0;
        }
    }
    let facing = crate::weapons::world_object::look_euler(fwd * -1.0);
    let Some(e) = create(h.w, &f, eye, facing, aim * speed, h.e) else { return };
    // unpinned: nothing in a recording ties a call of this site to this NPC's throw
    let spin = tumble(h.w, e, &f, aim * speed, |w| rand::unpinned_range(w, "ThrownWeapon.ServerThrow", -1.0, 1.0));
    spawn_thrown(h.w, e, h.e, 0, spin);
    start_attack_cooldown(h.w, weapon, Some(h.e), f.repeat_delay);
    use_item_amount(h.w, weapon, 1);
}
