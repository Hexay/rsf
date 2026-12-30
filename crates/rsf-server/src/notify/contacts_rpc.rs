//! RelationshipManager's contact RPCs (guards from surface.json run first) and the contacts part
//! of looting a player.

use bevy_ecs::prelude::*;
use rsf_net::{NetReader, RpcMessage};

use super::contacts::{Contacts, get_relations, kind, send_relationships_for, set_seen};
use super::contacts_seen::set_relationship;
use crate::entity::player::{Player, flags};
use crate::entity::rpc_server::RpcError;

/// A client RPC on the relationship manager this module ports; `false` when not one.
pub fn on_rpc(world: &mut World, player: Entity, target: Entity, msg: &RpcMessage) -> Result<bool, RpcError> {
    let Some(decl) = crate::rpc_surface::dispatch::decl_for(world, target, msg.name_id).filter(|d| d.class == "RelationshipManager")
    else {
        return Ok(false);
    };
    let run: fn(&mut World, Entity, &mut NetReader) -> Result<(), RpcError> = match decl.method {
        "SERVER_SendFreshContacts" => send_fresh_contacts,
        "SERVER_ChangeRelationship" => change_relationship,
        "SERVER_UpdatePlayerNote" => update_player_note,
        "SERVER_ReceiveMugshot" => super::mugshots::receive_mugshot,
        _ => return Ok(false),
    };
    if crate::rpc_surface::dispatch::conditions(world, player, target, decl, msg)? {
        run(world, player, &mut NetReader::new(&msg.args)).map_err(|_| RpcError::InHandler(decl.method))?;
    }
    Ok(true)
}

/// port: RelationshipManager.SERVER_SendFreshContacts
#[crate::probe::hit]
fn send_fresh_contacts(world: &mut World, player: Entity, _: &mut NetReader) -> Result<(), RpcError> {
    send_relationships_for(world, player);
    Ok(())
}

fn userid(world: &World, player: Entity) -> u64 {
    world.get::<Player>(player).map_or(0, |p| p.userid)
}

/// port: RelationshipManager.SERVER_ChangeRelationship — the entry is made first (even for the
/// caller itself); type 0 forgets it, else `SetRelationship` (weight 1) with a known player or
/// `ForceRelationshipByID` (weight 0), both sent at once.
#[crate::probe::hit]
fn change_relationship(world: &mut World, player: Entity, read: &mut NetReader) -> Result<(), RpcError> {
    let owner = userid(world, player);
    let other = read.u64()?;
    let new_kind = read.i32()?.clamp(0, 3);
    get_relations(world, owner, other);
    if new_kind == kind::NONE {
        if super::mugshots::forget(world, owner, other) {
            send_relationships_for(world, player);
        }
        return Ok(());
    }
    match crate::teams::find_player(world, other) {
        Some(o) => set_relationship(world, player, o, new_kind, 1, true),
        None => force_relationship_by_id(world, player, other, new_kind, 0),
    }
    Ok(())
}

/// port: RelationshipManager.ForceRelationshipByID (sendImmediate) — only an existing entry, never
/// the caller's own.
#[crate::probe::hit]
fn force_relationship_by_id(world: &mut World, player: Entity, other: u64, new_kind: i32, weight: i32) {
    let owner = userid(world, player);
    {
        let mut c = world.resource_mut::<Contacts>();
        if owner == other || !c.has_relations(owner, other) {
            return;
        }
        let r = c.relation(owner, other, None);
        if r.kind != new_kind {
            r.weight = 0;
        }
        r.kind = new_kind;
        r.weight += weight;
    }
    send_relationships_for(world, player);
    if let Some(online) = crate::admin::find_by_id(world, other) {
        super::relationship_port::set_requesting_reputation_update(world, online, true);
    }
}

/// port: RelationshipManager.SERVER_UpdatePlayerNote
#[crate::probe::hit]
fn update_player_note(world: &mut World, player: Entity, read: &mut NetReader) -> Result<(), RpcError> {
    let owner = userid(world, player);
    let other = read.u64()?;
    let notes = read.game_string(256)?;
    get_relations(world, owner, other);
    let mut c = world.resource_mut::<Contacts>();
    c.relation(owner, other, None).notes = Some(notes);
    c.mark_dirty(player);
    Ok(())
}

/// port: BasePlayer.OnStartBeingLooted's contacts part — a sleeping or incapacitated player not
/// yet in the looter's contacts becomes an acquaintance; then `SetSeen`.
#[crate::probe::hit]
pub fn on_start_being_looted(world: &mut World, looter: Entity, target: Entity) {
    let (owner, other) = (userid(world, looter), userid(world, target));
    let down = world.get::<Player>(target).is_some_and(|p| p.has(flags::SLEEPING) || p.has(crate::combat::wounded::INCAPACITATED));
    let known = world.get_resource::<Contacts>().is_some_and(|c| c.has_relations(owner, other));
    if down && !known {
        set_relationship(world, looter, target, kind::ACQUAINTANCE, 1, false);
    }
    set_seen(world, owner, other);
}
