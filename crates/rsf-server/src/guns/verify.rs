//! `AttackEntity.VerifyClientRPC` / `VerifyClientAttack` for every attack entity, and the AntiHack log line
//! every ProjectileHack / ReloadHack / EyeHack rejection writes (target `rsf_server::validate`).

use bevy_ecs::prelude::*;

use crate::entity::attack::{MAX_DESYNC, desync_raw, has_attack_cooldown};
use crate::entity::held::{Held, owner_player};
use crate::entity::inventory::PlayerInventory;
use crate::entity::player::{Player, flags, life};
use crate::entity::{Networkable, attack::AttackCooldown};
use crate::sim::SimTime;
use crate::truth::Prefabs;

/// `BasePlayer.PlayerFlags.Wounded` (W3 sets it).
pub const WOUNDED: i32 = 0x40;

/// `AntiHack.Log(player, type, message)`.
pub fn log(kind: &str, msg: &str) {
    tracing::debug!(target: "rsf_server::validate", "AntiHack {kind}: {msg}");
}

/// `BaseNetworkable.ShortPrefabName`.
pub fn short_name(world: &World, e: Entity) -> String {
    world
        .get::<Networkable>(e)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .map(|p| {
            let file = p.path.rsplit('/').next().unwrap_or(&p.path);
            file.strip_suffix(".prefab").unwrap_or(file).to_lowercase()
        })
        .unwrap_or_default()
}

/// port: AttackEntity.VerifyClientRPC — owner, alive, not wounded, awake, not stalled, the item
/// present and unbroken.
#[crate::probe::hit]
pub fn verify_client_rpc(world: &World, player: Entity, weapon: Entity) -> bool {
    let name = short_name(world, weapon);
    let fail = |why: &str| {
        log("AttackHack", &format!("{why} ({name})"));
        false
    };
    match owner_player(world, weapon) {
        None => return fail("Owner not found"),
        Some(o) if o != player => return fail("Player mismatch"),
        _ => {}
    }
    let Some(p) = world.get::<Player>(player) else {
        return false;
    };
    if p.lifestate == life::DEAD {
        return fail("Player dead");
    }
    if p.has(WOUNDED) {
        return fail("Player down");
    }
    if p.has(flags::SLEEPING) {
        return fail("Player sleeping");
    }
    if let Some(d) = desync_raw(world, player).filter(|&d| d > MAX_DESYNC) {
        log("AttackHack", &format!("Player stalled ({name} with {d}s)"));
        return false;
    }
    let uid = world.get::<Held>(weapon).map_or(0, |h| h.item_uid);
    match world
        .get::<PlayerInventory>(player)
        .and_then(|i| i.containers.item(uid))
    {
        None => fail("Item not found"),
        Some(i) if i.is_broken() => fail("Item broken"),
        _ => true,
    }
}

/// port: Chainsaw.VerifyClientAttack — its engine on and attacking (`On`, `Busy`). TODO: the
/// engine RPCs (`Server_StartEngine`, `Server_SetAttacking`) are not ported, so ours never is.
#[crate::probe::hit]
fn chainsaw_ready(world: &World, weapon: Entity) -> bool {
    const ON_BUSY: i32 = crate::base::flags::ON | crate::base::flags::BUSY;
    let chainsaw = world
        .get::<Networkable>(weapon)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .is_some_and(|p| p.is("Chainsaw"));
    !chainsaw || world.get::<Held>(weapon).is_some_and(|h| h.flags & ON_BUSY == ON_BUSY)
}

/// port: AttackEntity.VerifyClientAttack — `VerifyClientRPC`, then no attack cooldown.
#[crate::probe::hit]
pub fn verify_client_attack(world: &World, player: Entity, weapon: Entity) -> bool {
    if !chainsaw_ready(world, weapon) {
        return false;
    }
    if !verify_client_rpc(world, player, weapon) {
        return false;
    }
    if has_attack_cooldown(world, weapon) {
        let now = world.resource::<SimTime>().seconds();
        let left = world
            .get::<AttackCooldown>(weapon)
            .map_or(0.0, |c| (c.next_attack_time - now).max(0.0));
        log(
            "CooldownHack",
            &format!("T-{left}s ({})", short_name(world, weapon)),
        );
        return false;
    }
    true
}
