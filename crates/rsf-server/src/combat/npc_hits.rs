//! Pinned NPC hits (rsf.pins `npc_hits`): vanilla's scarecrows, scientists and turrets have AI
//! the server does not run, so a replay lands their recorded hits on the players at the
//! recording's time (docs/net/REPLAY.md § Pins).

use bevy_ecs::prelude::*;
use serde::Deserialize;

use super::hit::HitInfo;
use crate::entity::player::Player;
use crate::gather::pins::SpawnPins;

#[derive(Deserialize, Debug, Clone)]
pub struct NpcHit {
    /// Pins'-clock seconds.
    pub t: f64,
    pub userid: u64,
    pub point_start: [f32; 3],
    pub damage_type: usize,
    /// Already after the player's protection (vanilla's `DirectionalDamage` amount).
    pub damage: f32,
    /// A player-type NPC's `displayName (userID)`: the death line's killer.
    #[serde(default)]
    pub killer: Option<String>,
}

/// The pinned NPC whose hit is landing on this player: `OnDied` names it as vanilla's
/// `BasePlayer` initiator ("You died: killed by {killer}").
#[derive(Component, Debug)]
pub struct NpcKiller(pub String);

/// Lands every pinned hit now due (`OnAttacked` without protection: the amount is post-armor).
/// No weapon: `BaseMelee.ServerUse_Strike`'s `HitInfo(owner, target, Slash, …)` has none, so an
/// NPC's lethal Slash kills outright (`EligibleForWounding`), as vanilla's did.
pub fn frame(world: &mut World) {
    let Some(now) = crate::populate::pinned::clock(world) else {
        return;
    };
    let due = match world.get_resource_mut::<SpawnPins>() {
        Some(mut p) => p.combat.take_npc_hits(now),
        None => return,
    };
    for hit in due.into_iter().filter(|h| h.damage_type < crate::truth::fields::DAMAGE_TYPES) {
        let mut q = world.query::<(Entity, &Player)>();
        let Some(e) = q.iter(world).find(|(_, p)| p.userid == hit.userid).map(|(e, _)| e) else {
            continue;
        };
        let [x, y, z] = hit.point_start;
        let at = world.get::<crate::entity::Transform>(e).map_or(rsf_physics::Vec3::ZERO, |t| t.position.into());
        let mut info = HitInfo::new_damage(None, e, hit.damage_type, hit.damage, at, rsf_physics::v3(x, y, z));
        info.use_protection = false;
        if let Some(k) = hit.killer.clone() {
            world.entity_mut(e).insert(NpcKiller(k));
        }
        super::player::on_attacked(world, e, &mut info);
        if let Ok(mut em) = world.get_entity_mut(e) {
            em.remove::<NpcKiller>();
        }
    }
}
