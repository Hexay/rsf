//! `BasePlayer.Save` with `forDisk`, over the network form `entity::save` built for no viewer:
//! flags and health unredacted, every container, metabolism and modifiers, the life stories,
//! the crafting queue, `respawnId`. `ItemCrafter` both ways lives here too (Save / Load).

use std::collections::VecDeque;

use bevy_ecs::prelude::*;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{
    BaseCombat, Entity as ProtoEntity, ItemCrafter as ProtoCrafter, ItemCrafterTask,
    PlayerLifeStory, PlayerModifiers,
};

use super::Persist;
use crate::combat::state::CombatState;
use crate::craft::crafter::{CraftTask, ItemCrafter};
use crate::entity::inventory::PlayerInventory;
use crate::entity::save::SaveInfo;
use crate::entity::{NetId, NetIndex, Networkable, player::Player};
use crate::item::save::{load_item, save_item};
use crate::truth::ItemDefinitions;

/// port: BasePlayer.Save (the `forDisk` branches)
pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    let Some(p) = world.get::<Player>(e) else {
        return;
    };
    msg.base_combat = Some(Box::new(BaseCombat {
        state: p.lifestate,
        health: p.health,
        ..Default::default()
    }));
    // BaseEntity.Save forDisk: `transform.localRotation`, the body's yaw (not the view angles).
    if let Some(b) = msg.base_entity.as_mut() {
        b.rot = crate::math::Vec3::new(0.0, p.transform_yaw, 0.0).proto();
    }
    let Some(bp) = msg.base_player.as_mut() else {
        return;
    };
    bp.player_flags = p.flags;
    bp.inventory = world
        .get::<PlayerInventory>(e)
        .map(|i| Box::new(i.save(true, true)));
    bp.metabolism = Some(Box::new(crate::combat::metabolism::save(world, e)));
    bp.modifiers = Some(Box::new(PlayerModifiers::default()));
    bp.missions = None;
    bp.respawn_id = Some(String::new());
    bp.loading_timeout = 0.0;
    bp.current_life = current_life(world, p, info.time).map(Box::new);
    bp.previous_life = world
        .get::<CombatState>(e)
        .and_then(|s| s.previous_life.clone())
        .map(Box::new);
    bp.item_crafter = Some(Box::new(save_crafter(
        world,
        world.get::<ItemCrafter>(e),
        info.time,
    )));
}

/// `lifeStory` (`LifeStoryStart`'s `wipeId`; `timeBorn` in Epoch seconds).
fn current_life(world: &World, p: &Player, now: f32) -> Option<PlayerLifeStory> {
    let s = p.life_story.as_ref()?;
    let persist = world.get_resource::<Persist>();
    Some(PlayerLifeStory {
        seconds_alive: now - s.born,
        time_born: persist.map_or(0, |ps| ps.epoch_at(s.born)),
        total_damage_taken: s.total_damage_taken,
        total_healing: s.total_healing,
        killed_players: s.killed_players,
        wipe_id: persist.and_then(|ps| ps.extra.wipe_id.clone()),
        ..Default::default()
    })
}

/// port: ItemCrafter.Save — `remainingTime` of a started task, else 0.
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
pub fn load_crafter(world: &World, p: &ProtoCrafter) -> Option<ItemCrafter> {
    if p.queue.is_empty() {
        return None;
    }
    let defs = world.resource::<ItemDefinitions>();
    let now = world.resource::<crate::sim::SimTime>().seconds();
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
