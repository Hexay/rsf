//! Network snapshots: the `Save(SaveInfo)` chain for a viewer, and `SendAsSnapshot`.
//! Field choices are checked against a vanilla owner snapshot in docs/server/SERVER.md.

use bevy_ecs::prelude::*;
use rsf_net::Entities;
use rsf_proto::generated::global::{ItemContainerId, ModelState, NetworkableId};
use rsf_proto::generated::protobuf::{
    BaseCombat, BaseEntity, BaseNetworkable, BasePlayer, Entity as ProtoEntity, ItemContainer,
    Missions, PlayerInventory, PlayerMetabolism, PlayerModifiers,
};

use super::groups::Subscriber;
use super::player::{Player, flags, model_flags};
use super::{Networkable, Transform};
use crate::net::{ConnId, Outbox, SendInfo};
use crate::sim::SimTime;

/// The part of `SaveInfo` M1 needs: who receives it, the snapshot time and frame.
#[derive(Debug, Clone, Copy)]
pub struct SaveInfo {
    pub for_connection: ConnId,
    pub time: f32,
    pub frame: u64,
}

/// The whole `Save` chain for one networkable as `info.for_connection` sees it.
pub fn save(world: &World, e: Entity, info: SaveInfo) -> Option<ProtoEntity> {
    let net = world.get::<Networkable>(e)?;
    let mut msg = ProtoEntity::default();
    save_base_networkable(net, info, &mut msg);
    if let Some(tf) = world.get::<Transform>(e) {
        save_base_entity(tf, info, &mut msg);
    }
    if let Some(p) = world.get::<Player>(e) {
        save_base_combat(p, &mut msg);
        save_base_player(p, info, &mut msg);
    }
    Some(msg)
}

/// port: BaseNetworkable.Save
fn save_base_networkable(net: &Networkable, info: SaveInfo, msg: &mut ProtoEntity) {
    msg.base_networkable = Some(Box::new(BaseNetworkable {
        uid: NetworkableId(net.id.0),
        group: net.group.unwrap_or(0),
        prefab_id: net.prefab_id,
    }));
    msg.created_this_frame = net.creation_frame == info.frame;
}

/// port: BaseEntity.Save (network branch: no parent, slots, sync vars or owner info yet)
fn save_base_entity(tf: &Transform, info: SaveInfo, msg: &mut ProtoEntity) {
    msg.base_entity = Some(Box::new(BaseEntity {
        pos: tf.position.proto(),
        rot: tf.rotation.proto(),
        time: info.time,
        ..Default::default()
    }));
}

/// port: BaseCombatEntity.Save
fn save_base_combat(p: &Player, msg: &mut ProtoEntity) {
    msg.base_combat = Some(Box::new(BaseCombat {
        state: p.lifestate,
        health: p.health,
        ..Default::default()
    }));
}

/// port: BasePlayer.Save — owner (`net.connection == info.forConnection`) gets metabolism,
/// modifiers, the main container and the cached missions; everyone else gets the flag/health
/// redactions.
fn save_base_player(p: &Player, info: SaveInfo, msg: &mut ProtoEntity) {
    let owner = p.owner == Some(info.for_connection);
    let mut bp = BasePlayer {
        userid: p.userid,
        name: Some(p.name.clone()),
        player_flags: p.flags,
        // Not admin/developer: the skin overrides are -1 (BasePlayer.Save).
        skin_col: -1.0,
        skin_tex: -1.0,
        skin_mesh: -1.0,
        model_state: Some(Box::new(update_model_state(p))),
        inventory: Some(Box::new(save_inventory(p, owner))),
        // `mortarCooldown.LeftFrom(time)` of a never-set cooldown: minus the snapshot time.
        mortar_cooldown: -info.time,
        // Gotcha: set only for disk, but pooled protos reset strings to "" (ResetToPool), so the
        // wire always carries an empty respawnId (out/tap/25675327, every player snapshot).
        respawn_id: Some(String::new()),
        ..Default::default()
    };
    if owner {
        bp.metabolism = Some(Box::new(save_metabolism(p)));
        bp.modifiers = Some(Box::new(PlayerModifiers::default()));
        // A wiped `PlayerState.missions` (EnterGame): no active mission.
        bp.missions = p.missions.then(|| {
            Box::new(Missions {
                active_mission: -1,
                ..Default::default()
            })
        });
    } else {
        bp.player_flags &= !(flags::IS_ADMIN | flags::IS_DEVELOPER);
        if let Some(c) = msg.base_combat.as_mut() {
            c.health = 100.0;
            bp.player_flags &= !flags::SPECTATING;
        }
    }
    msg.base_player = Some(Box::new(bp));
}

/// port: BasePlayer.UpdateModelState — alive and visible: the sleeping bit follows the flag
/// (mounted, ragdoll, relaxed, crawling and loading are always off in M1).
fn update_model_state(p: &Player) -> ModelState {
    let mut ms = p.model_state.clone();
    if p.has(flags::SLEEPING) {
        ms.flags |= model_flags::SLEEPING;
    } else {
        ms.flags &= !model_flags::SLEEPING;
    }
    ms
}

/// port: PlayerInventory.Save — empty containers with the capacities and flags of a vanilla
/// player (out/tap/25675327 owner snapshot): main 24, belt 6, wear 8.
fn save_inventory(p: &Player, owner: bool) -> PlayerInventory {
    let container = |uid: super::NetId, slots, flags, volume| ItemContainer {
        uid: ItemContainerId(uid.0),
        slots,
        temperature: 15.0,
        flags,
        allowed_contents: 1,
        volume,
        ..Default::default()
    };
    let [main, belt, wear] = p.containers;
    PlayerInventory {
        inv_main: owner.then(|| Box::new(container(main, 24, 1, 0))),
        inv_belt: Some(Box::new(container(belt, 6, 5, 0))),
        inv_wear: Some(Box::new(container(wear, 8, 3, 2))),
    }
}

/// port: PlayerMetabolism.Save — M1 has no metabolism sim: fixed start values.
fn save_metabolism(p: &Player) -> PlayerMetabolism {
    PlayerMetabolism {
        health: p.health,
        calories: 100.0,
        hydration: 100.0,
        heartrate: 0.5,
        temperature: 20.0,
        oxygen: 1.0,
        ..Default::default()
    }
}

/// port: BaseNetworkable.SendAsSnapshot(Connection,bool) —`Entities` with the viewer's next ordered counter.
pub fn send_snapshot(world: &mut World, viewer: Entity, target: Entity) {
    let clock = *world.resource::<SimTime>();
    let Some(conn) = world.get::<Subscriber>(viewer).map(|s| s.conn) else {
        return;
    };
    let info = SaveInfo {
        for_connection: conn,
        time: clock.seconds(),
        frame: clock.frame,
    };
    let Some(entity) = save(world, target, info) else {
        return;
    };
    let Some(mut sub) = world.get_mut::<Subscriber>(viewer) else {
        return;
    };
    sub.entity_updates = sub.entity_updates.wrapping_add(1);
    let msg = Entities {
        num: sub.entity_updates,
        entity,
    };
    world
        .resource_mut::<Outbox>()
        .send_payload(conn, &msg, SendInfo::RELIABLE);
}
