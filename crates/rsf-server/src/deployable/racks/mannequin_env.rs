//! [`WorldEnv`] as `rsf_deploy::racks::MannequinEnv`. A mannequin keeps its pose in the auto-saved
//! sync var bytes (`PoseIndex`, weaver id 0: an i32) and its flags where every entity does.

use std::ops::Range;

use bevy_ecs::prelude::*;
use rsf_deploy::racks::{Mannequin, MannequinEnv, To};

use super::env::WorldEnv;
use crate::deployable::ctx;
use crate::entity::inventory::PlayerInventory;
use crate::entity::player::{Player, life};
use crate::entity::sync_vars;
use crate::item::moves::{MAIN, WEAR};
use crate::loot::LootInventory;
use crate::truth::items::def_flags::BACKPACK;
use crate::truth::{ItemDefinitions, StringPool};

const EQUIP_SOUND: &str = "assets/prefabs/deployable/locker/sound/equip_zipper.prefab";
const CHANGE_POSE_SOUND: &str = "assets/prefabs/deployable/mannequin/effects/mannequin-change-pose.prefab";

fn layout(b: &[u8]) -> Option<Vec<Range<usize>>> {
    // PoseIndex: one i32
    (b.len() >= 4).then(|| std::iter::once(0..4).collect())
}

fn pose(world: &World, e: Entity) -> i32 {
    sync_vars::bytes(world, e).and_then(|b| b.get(..4)?.try_into().ok()).map_or(0, i32::from_le_bytes)
}

/// `e`'s mannequin state, `None` for any other entity.
pub fn mannequin(world: &World, e: Entity) -> Option<Mannequin> {
    let poses = ctx::prefab(world, e)?.fields.base.mannequin_poses?;
    let capacity = world.get::<LootInventory>(e).map_or(0, |c| c.0.capacity);
    Some(Mannequin { id: ctx::net_id(world, e), flags: ctx::flags(world, e), pose: pose(world, e), poses, capacity })
}

/// `f` on `e`'s mannequin; a changed pose is written back to the sync var bytes.
pub fn with_mannequin<R>(world: &mut World, e: Entity, f: impl FnOnce(&mut WorldEnv, &mut Mannequin) -> R) -> Option<R> {
    let mut m = mannequin(world, e)?;
    let before = m.pose;
    let mut env = WorldEnv::new(world);
    let out = f(&mut env, &mut m);
    env.finish(e);
    if m.pose != before
        && let Some(b) = sync_vars::bytes_mut(world, e).filter(|b| b.len() >= 4)
    {
        b[..4].copy_from_slice(&m.pose.to_le_bytes());
    }
    Some(out)
}

impl WorldEnv<'_> {
    fn slot_of(&self, c: &crate::item::ItemContainer, i: i32) -> Option<(u64, i32)> {
        c.slot(i).map(|k| (c.items[k].uid, c.items[k].itemid))
    }
}

impl MannequinEnv for WorldEnv<'_> {
    fn wear(&mut self, player: u64, i: i32) -> Option<(u64, i32)> {
        let inv = self.world.get::<PlayerInventory>(self.entity(player)?)?;
        self.slot_of(&inv.containers.0[WEAR], i)
    }

    fn slot(&mut self, m: u64, i: i32) -> Option<(u64, i32)> {
        let c = self.world.get::<LootInventory>(self.entity(m)?)?;
        self.slot_of(&c.0, i)
    }

    fn remove_from_container(&mut self, uid: u64) {
        if let Some((item, loc)) = self.take(uid) {
            self.loose.push((item, loc));
        }
    }

    fn move_to(&mut self, uid: u64, m: u64, player: u64, to: To, slot: i32) -> bool {
        let (Some(me), Some(p)) = (self.entity(m), self.entity(player)) else { return false };
        let Some((item, loc)) = self.take(uid) else { return false };
        let res = match to {
            To::Mannequin => self.put(item, me, slot),
            To::Wear => self.give(item, p, WEAR, slot),
            To::Main => self.give(item, p, MAIN, slot),
        };
        match res {
            Ok(()) => true,
            Err(item) => {
                self.loose.push((item, loc));
                false
            }
        }
    }

    fn drop(&mut self, m: u64, uid: u64) {
        let Some(me) = self.entity(m) else { return };
        if let Some((item, _)) = self.take(uid) {
            self.drop_from(me, item);
        }
    }

    fn is_attire(&mut self, itemid: i32) -> bool {
        self.world.resource::<ItemDefinitions>().get(itemid).is_some_and(|d| d.category == "Attire")
    }

    fn block_from_mannequin(&mut self, itemid: i32) -> bool {
        self.truth().wear.get(&itemid).is_some_and(|w| w.block_from_mannequin)
    }

    fn wearable(&mut self, itemid: i32) -> Option<(i32, i32)> {
        self.truth().wear.get(&itemid).map(|w| (w.over, w.under))
    }

    fn is_backpack(&mut self, itemid: i32) -> bool {
        self.world.resource::<ItemDefinitions>().get(itemid).is_some_and(|d| d.has_flag(BACKPACK))
    }

    /// The mannequin's `onlyAcceptCategory` is All.
    fn category_ok(&mut self, _m: u64, _itemid: i32) -> bool {
        true
    }

    /// StorageContainer.CanBeLooted (no vehicle parents, no privilege needed) and `!IsDead()`.
    fn plugin_refuses(&mut self, m: u64, player: u64, swap: bool) -> bool {
        let (Some(me), Some(p)) = (self.entity(m), self.entity(player)) else { return false };
        let hook = if swap { rsf_plugins::Hook::CanMannequinSwap } else { rsf_plugins::Hook::CanMannequinChangePose };
        crate::plugins::interact_hooks::pair(self.world, hook, me, p)
    }

    fn can_loot(&mut self, m: u64, player: u64) -> bool {
        let (Some(me), Some(p)) = (self.entity(m), self.entity(player)) else { return false };
        crate::vehicle::loot::modules_allow_loot(self.world, me, p) && self.world.get::<Player>(p).is_some_and(|p| p.lifestate != life::DEAD)
    }

    fn lock_refuses(&mut self, m: u64, player: u64) -> bool {
        let (Some(me), Some(p)) = (self.entity(m), self.entity(player)) else { return false };
        !crate::base::lock::entity_can_open(self.world, me, p)
    }

    fn toast_locked(&mut self, player: u64) {
        if let Some(p) = self.entity(player) {
            crate::base::toast(self.world, p, 5, crate::base::storage::CONTAINER_LOCKED);
        }
    }

    fn effect(&mut self, m: u64, player: u64, equip: bool) {
        if equip {
            let Some(p) = self.entity(player) else { return };
            let bone = self.world.resource::<StringPool>().get("spine3");
            let zero = crate::math::Vec3::ZERO.into();
            crate::combat::effects::run_on(self.world, EQUIP_SOUND, p, bone, zero, zero, 0, 0);
        } else if let Some(at) = self.entity(m).and_then(|e| crate::entity::bounds::position(self.world, e)) {
            crate::combat::effects::run_at(self.world, CHANGE_POSE_SOUND, at, rsf_physics::Vec3::ZERO, 0);
        }
    }

    fn set_flag(&mut self, m: &mut Mannequin, flag: i32, on: bool) {
        m.flags = if on { m.flags | flag } else { m.flags & !flag };
        if let Some(e) = self.entity(m.id) {
            ctx::set(self.world, e, flag, on);
        }
    }

    fn invoke(&mut self, m: u64, _method: &'static str, delay: f32) {
        if let Some(e) = self.entity(m) {
            ctx::invoke(self.world, e, super::timer(super::Timer::ClearEquipping), delay);
        }
    }

    fn queue_pose(&mut self, m: u64) {
        if let Some(e) = self.entity(m) {
            sync_vars::queue(self.world, e, 0, layout);
        }
    }
}
