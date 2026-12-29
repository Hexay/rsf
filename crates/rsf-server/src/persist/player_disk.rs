//! `BasePlayer.Save` with `forDisk`, over the network form `entity::save` built for no viewer:
//! flags and health unredacted, every container, metabolism and modifiers, the life stories,
//! the crafting queue, `respawnId`; what a loaded sleeper's record had that the server does not
//! run comes back as `BasePlayer.Load` kept it. `ItemCrafter` both ways lives here too.

use std::collections::VecDeque;

use bevy_ecs::prelude::*;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{
    BaseCombat, BasePlayer, Entity as ProtoEntity, ItemCrafter as ProtoCrafter, ItemCrafterTask,
    PlayerLifeStory,
};

use super::Persist;
use crate::clocks::save_clock;
use crate::combat::state::CombatState;
use crate::craft::crafter::{CraftTask, ItemCrafter};
use crate::entity::inventory::PlayerInventory;
use crate::entity::life_story::LifeStory;
use crate::entity::save::SaveInfo;
use crate::entity::{NetId, NetIndex, Networkable, player::Player};
use crate::item::save::{load_item, save_item};
use crate::truth::ItemDefinitions;

/// A loaded player's `BasePlayer.Load` (fromDisk) timers: `timeUntilLoadingExpires` (a
/// `RealTimeUntil`) and `mortarCooldown` (a `TimeUntil`), as targets on realtime and `Time.time`;
/// saved as what is left of them.
#[derive(Component, Debug, Clone, Copy)]
pub struct LoadedTimers {
    pub loading_until: f32,
    pub mortar_until: f32,
    /// The saved `loadingTimeout` and the sim time it loaded at (`clocks::save_clock`'s key).
    pub loading_left: f32,
    pub loaded_at: f32,
}

impl LoadedTimers {
    pub fn of(world: &World, bp: &BasePlayer) -> Self {
        let time = crate::determinism::start::time(world);
        Self {
            loading_until: crate::sim::realtime(world) + bp.loading_timeout,
            mortar_until: time + bp.mortar_cooldown,
            loading_left: bp.loading_timeout,
            loaded_at: world.resource::<crate::sim::SimTime>().seconds(),
        }
    }

    /// port: BasePlayer.Save (forDisk) — `loadingTimeout`, `mortarCooldown.LeftFrom(Time)`. The
    /// target is vanilla's from the loaded save's record, else rebuilt from `loading_left`.
    #[crate::probe::hit]
    pub fn save(&self, world: &World, (id, userid): (u64, u64), info: SaveInfo, bp: &mut BasePlayer) {
        let target = save_clock::loading_read(world, id, userid, self.loaded_at)
            .map(|r| r.0)
            .or_else(|| Some(self.loading_left + save_clock::player_save_realtime(world, id, userid, self.loaded_at)?));
        let now = save_clock::loading_now(world, id, userid, info.time);
        bp.loading_timeout = target
            .zip(now)
            .map_or_else(|| self.loading_until - info.real_time(world), |(t, n)| t - n);
        bp.mortar_cooldown = self.mortar_until - info.game_time(world);
    }
}

/// port: BasePlayer.Save (the `forDisk` branches)
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    let Some(p) = world.get::<Player>(e) else {
        return;
    };
    let loaded = world.get::<super::disk::DiskOnly>(e).and_then(|d| d.0.base_player.as_deref());
    msg.base_combat = Some(Box::new(BaseCombat {
        state: p.lifestate,
        health: p.health,
        ..Default::default()
    }));
    // BaseEntity.Save forDisk: `transform.localRotation`, the body's yaw (not the view angles);
    // a rider's from its seat (`vehicle::mount::rider_pose`; the pose stays world: our loader
    // does not re-parent players)
    if let Some(b) = msg.base_entity.as_mut() {
        let rider = crate::vehicle::mount::rider_pose::local_rotation(world, e);
        let turned = || crate::parent::rotation::turned(world, p).map(|q| crate::math::unity::euler_angles(q).into());
        b.rot = rider.or_else(turned).unwrap_or_else(|| crate::math::Vec3::new(0.0, p.transform_yaw, 0.0)).proto();
    }
    let Some(bp) = msg.base_player.as_mut() else {
        return;
    };
    bp.player_flags = p.flags;
    bp.inventory = world
        .get::<PlayerInventory>(e)
        .map(|i| Box::new(i.save(true)));
    bp.metabolism = Some(Box::new(crate::combat::metabolism::save(world, e)));
    bp.modifiers = Some(Box::new(crate::modifiers::save(world, e, true)));
    bp.missions = None;
    let respawned = world.get::<crate::combat::respawn::RespawnId>(e).map(|r| r.0.clone());
    bp.respawn_id = Some(respawned.clone().unwrap_or_default());
    // A player of this run never sets `timeUntilLoadingExpires`: still `default`, 0.
    let id = world.get::<Networkable>(e).map_or(0, |n| n.id.0);
    let rt = save_clock::loading_now(world, id, p.userid, info.time);
    bp.loading_timeout = -rt.unwrap_or_else(|| info.real_time(world));
    if let Some(t) = world.get::<LoadedTimers>(e) {
        t.save(world, (id, p.userid), info, bp);
    }
    // On disk `forConnection` is null: only an unconnected player's cache is written.
    let cached = crate::blueprints::player::cached(world, e).cloned().map(Box::new);
    bp.persistant_data = cached.or_else(|| loaded.and_then(|l| l.persistant_data.clone())).filter(|_| p.owner.is_none());
    // Kept by BasePlayer.Load, not run here.
    if let Some(l) = loaded {
        bp.respawn_id = respawned.or_else(|| l.respawn_id.clone());
        bp.current_team = l.current_team;
        bp.tutorial_allowance = l.tutorial_allowance;
        // Modifiers tick only for active players (unported): a loaded life keeps them as loaded.
        if p.life_story.as_ref().is_some_and(|s| s.loaded.is_some()) && l.modifiers.is_some() {
            bp.modifiers = l.modifiers.clone();
        }
    }
    bp.current_life = p
        .life_story
        .as_ref()
        .map(|s| Box::new(life_story_proto(world, &crate::entity::life_story::at_save(world, e, s, info.time))));
    bp.previous_life = world
        .get::<CombatState>(e)
        .and_then(|s| s.previous_life.clone())
        .map(Box::new);
    // ItemCrafter.Save reads the live realtime, not cachedTime's
    let real = save_clock::player_save_realtime(world, id, p.userid, info.time).unwrap_or_else(|| info.real_time(world));
    bp.item_crafter = Some(Box::new(save_crafter(world, world.get::<ItemCrafter>(e), real)));
}

/// `lifeStory` — the save's `currentLife`, `LifeStoryEnd`'s `previousLife` (`LifeStoryStart`'s
/// `wipeId`; `timeBorn` in Epoch seconds); a loaded life keeps its record (born, wipe, the stats
/// the server does not count) under the tracked fields.
pub(crate) fn life_story_proto(world: &World, s: &LifeStory) -> PlayerLifeStory {
    let persist = world.get_resource::<Persist>();
    let mut l = match &s.loaded {
        Some(l) => l.as_ref().clone(),
        None => PlayerLifeStory {
            time_born: s.time_born,
            wipe_id: persist.and_then(|ps| ps.extra.wipe_id.clone()),
            ..Default::default()
        },
    };
    l.seconds_alive = s.seconds_alive;
    l.seconds_sleeping = s.seconds_sleeping;
    l.seconds_wilderness = s.seconds_wilderness;
    l.seconds_in_base = s.seconds_in_base;
    l.seconds_in_monument = s.seconds_in_monument;
    l.seconds_swimming = s.seconds_swimming;
    l.meters_walked = s.meters_walked;
    l.meters_run = s.meters_run;
    l.seconds_flying = s.seconds_flying;
    l.seconds_boating = s.seconds_boating;
    l.seconds_driving = s.seconds_driving;
    l.total_damage_taken = s.total_damage_taken;
    l.total_healing = s.total_healing;
    l.killed_players = s.killed_players;
    l.killed_scientists = s.killed_scientists;
    l.killed_animals = s.killed_animals;
    l.weapon_stats = s.weapon_stats.clone();
    l.generic_stats = s.generic_stats.clone();
    l
}

/// port: ItemCrafter.Save — `remainingTime` of a started task, else 0.
#[crate::probe::hit]
fn save_crafter(world: &World, c: Option<&ItemCrafter>, now: f32) -> ProtoCrafter {
    let id = |b: Option<Entity>| {
        b.and_then(|b| world.get::<Networkable>(b))
            .map_or(0, |n| n.id.0)
    };
    ProtoCrafter {
        queue: c
            .map(|c| &c.queue)
            .into_iter()
            .flatten()
            .map(|t| ItemCrafterTask {
                item_id: t.itemid,
                remaining_time: if t.end_time > 0.0 {
                    t.end_time - now
                } else {
                    0.0
                },
                task_uid: t.task_uid,
                cancelled: t.cancelled,
                amount: t.amount,
                skin_id: t.skin_id,
                taken_items: t.taken.iter().map(save_item).collect(),
                num_crafted: t.num_crafted,
                condition_scale: t.condition_scale,
                workbench_entity: NetworkableId(id(t.workbench)),
                instance_data: t.instance_data.clone(),
            })
            .collect(),
    }
}

/// port: ItemCrafter.Load — tasks of unknown items skipped; `taskUID` follows the highest. A
/// running server's save (`SpawnPins::live_save`) keeps an overdue task's negative
/// `remainingTime`: vanilla never reloaded it, so the task stays started and finishes at the next
/// `ServerUpdate` instead of starting over.
#[crate::probe::hit]
pub fn load_crafter(world: &World, p: &ProtoCrafter) -> Option<ItemCrafter> {
    if p.queue.is_empty() {
        return None;
    }
    let defs = world.resource::<ItemDefinitions>();
    let now = crate::sim::realtime(world);
    let live = world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|s| s.live_save);
    let started = |r: f32| r > 0.0 || (live && r < 0.0);
    let mut c = ItemCrafter::default();
    let mut queue = VecDeque::new();
    for t in &p.queue {
        if defs.get(t.item_id).is_none() {
            continue;
        }
        c.task_uid = c.task_uid.max(t.task_uid);
        queue.push_back(CraftTask {
            itemid: t.item_id,
            // Gotcha: 0 means unstarted, so an overdue end that lands on 0 moves just off it.
            end_time: if started(t.remaining_time) {
                let end = now + t.remaining_time;
                if end == 0.0 { -f32::EPSILON } else { end }
            } else {
                0.0
            },
            task_uid: t.task_uid,
            cancelled: t.cancelled,
            amount: t.amount,
            skin_id: t.skin_id,
            taken: t
                .taken_items
                .iter()
                .filter_map(|i| load_item(i, defs))
                .collect(),
            num_crafted: t.num_crafted,
            condition_scale: t.condition_scale,
            instance_data: t.instance_data.clone(),
            workbench: world
                .resource::<NetIndex>()
                .0
                .get(&NetId(t.workbench_entity.0))
                .copied(),
            attachment_id: 0,
        });
    }
    c.queue = queue;
    Some(c)
}
