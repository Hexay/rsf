//! Vector state paths of a conversation (`crate::watch::Field`): the NPC's `conversingPlayers`
//! and `lastActionPlayer`, the player's `activeTalkingToNpc`.

use bevy_ecs::prelude::*;

use super::{ActionPlayer, Conversing, TalkingTo, provider};
use crate::probe::V;
use crate::vector::{Cx, FromProbe, Json, Vector, net_entity};
use crate::watch::Field;

/// Both `Server_BeginTalking` overloads, told apart by the recorded arg (`msg` or `ply`).
pub fn begin_talking(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    let mut cx = Cx::new(world, v);
    let npc = Entity::from_probe(&mut cx, "npc")?;
    if v.args.contains_key("msg") {
        let (player, msg) = (Entity::from_probe(&mut cx, "player")?, crate::vector::RpcRead::from_probe(&mut cx, "msg")?);
        super::server_begin_talking(world, npc, player, msg);
    } else {
        let ply = Entity::from_probe(&mut cx, "ply")?;
        super::begin_talking(world, npc, ply);
    }
    Ok(None)
}

/// `graph::force_speech_node` with the provider's own conversation: `data` isn't recorded, and
/// every vanilla caller passes `GetConversationFor`.
pub fn force_speech_node(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    let mut cx = Cx::new(world, v);
    let (npc, player) = (Entity::from_probe(&mut cx, "npc")?, Entity::from_probe(&mut cx, "player")?);
    let index = i32::from_probe(&mut cx, "speechNodeIndex")?;
    let conv = provider::conversation_for(world, npc).ok_or("no conversation")?;
    super::graph::force_speech_node(world, npc, player, &conv, index);
    Ok(None)
}

fn set_one<C: Component>(w: &mut World, e: Entity, v: &Json, make: fn(Entity) -> C) -> Result<(), String> {
    match net_entity(w, v)? {
        Some(x) => w.entity_mut(e).insert(make(x)),
        None => w.entity_mut(e).remove::<C>(),
    };
    Ok(())
}

fn set_conversing(w: &mut World, e: Entity, v: &Json) -> Result<(), String> {
    if !provider::is_talking(w, e) {
        return Err("not an NPCTalking".into());
    }
    let ids = v.as_array().ok_or_else(|| format!("not a list: {v}"))?;
    let list = ids.iter().map(|id| net_entity(w, id)?.ok_or_else(|| "null player".to_owned())).collect::<Result<_, _>>()?;
    w.entity_mut(e).insert(Conversing(list));
    Ok(())
}

crate::probe::inventory::submit! {
    Field {
        path: "conversingPlayers",
        read: |w, e| {
            provider::is_talking(w, e).then(|| {
                let list = w.get::<Conversing>(e).map(|c| c.0.as_slice()).unwrap_or_default();
                V::Json(Json::Array(list.iter().map(|&p| V::ent(w, p).json()).collect()))
            })
        },
        set: Some(set_conversing),
    }
}

crate::probe::inventory::submit! {
    Field {
        path: "lastActionPlayer",
        read: |w, e| provider::is_talking(w, e).then(|| w.get::<ActionPlayer>(e).map_or(V::Null, |a| V::ent(w, a.0))),
        set: Some(|w, e, v| set_one(w, e, v, ActionPlayer)),
    }
}

fn player_or_talking(w: &World, e: Entity) -> bool {
    w.get::<crate::entity::player::Player>(e).is_some() || provider::is_talking(w, e)
}

// TODO missions: ours keeps no mission instances, so a BasePlayer's mission state holds the defaults
crate::probe::inventory::submit! {
    Field { path: "_activeMissionIndex", read: |w, e| player_or_talking(w, e).then_some(V::Int(-1)), set: None }
}

crate::probe::inventory::submit! {
    Field { path: "_missionsDirty", read: |w, e| player_or_talking(w, e).then_some(V::Bool(false)), set: None }
}

crate::probe::inventory::submit! {
    Field { path: "hasOpenedLoot", read: |w, e| provider::is_talking(w, e).then_some(V::Bool(false)), set: None }
}

crate::probe::inventory::submit! {
    Field {
        path: "activeTalkingToNpc",
        read: |w, e| {
            w.get::<crate::entity::player::Player>(e).map(|_| w.get::<TalkingTo>(e).map_or(V::Null, |t| V::ent(w, t.0)))
        },
        set: Some(|w, e, v| set_one(w, e, v, TalkingTo)),
    }
}
