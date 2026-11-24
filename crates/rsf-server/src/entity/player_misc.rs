//! BasePlayer's antihack timers, item-hold gate and name sanitizing (breadth pass, unwired).

use bevy_ecs::prelude::*;

use super::antihack::AntiHack;
use super::player_flags::{has_player_flag, pf};

fn now(world: &World) -> f32 {
    world.resource::<crate::sim::SimTime>().seconds()
}

/// port: BasePlayer.TriggeredMovementAntiHack
#[crate::probe::hit]
pub fn triggered_movement_anti_hack(world: &World, player: Entity, seconds: f32) -> bool {
    let Some(a) = world.get::<AntiHack>(player) else { return false };
    // TODO(exact): vanilla reads realtimeSinceStartup; ours' violation stamps are sim seconds.
    now(world) - a.state.player.last_movement_violation_time < seconds
}

/// port: BasePlayer.UpdateUnparentTime — `UnparentTime = Time.time`.
#[crate::probe::hit]
pub fn update_unparent_time(world: &mut World, player: Entity) {
    let t = now(world);
    if let Some(mut a) = world.get_mut::<AntiHack>(player) {
        a.state.player.unparent_time = t;
    }
}

/// port: BasePlayer.AddTempSpeedHackBudget — only a cached player (`ActivePlayerInd != -1`: one
/// with an [`AntiHack`]).
#[crate::probe::hit]
pub fn add_temp_speed_hack_budget(world: &mut World, player: Entity, total_distance_expected: f32, seconds: f32) {
    if let Some(mut a) = world.get_mut::<AntiHack>(player) {
        a.state.speed.extra_speed = total_distance_expected / seconds;
        a.state.speed.extra_speed_time = seconds;
    }
}

/// port: BasePlayer.DoPush — `isRestrained` false (`RPC_DoPush`).
#[crate::probe::hit]
pub fn do_push(world: &mut World, player: Entity, force: crate::math::Vec3) {
    add_temp_speed_hack_budget(world, player, 5.0, 2.0);
    if let Some(mut a) = world.get_mut::<AntiHack>(player) {
        a.state.pause_tick_distance(2.0);
    }
    crate::notify::rpc_to_player(world, player, player, "RPC_DoPush", crate::entity::rpc::vector_arg(force));
}

/// port: BasePlayer.IsItemHoldRestricted — a hostile item in a safe zone, outside a combat zone.
#[crate::probe::hit]
pub fn is_item_hold_restricted(world: &World, player: Entity, itemid: Option<i32>) -> bool {
    if crate::npc::is(world, player) {
        return false;
    }
    let Some(itemid) = itemid else { return false };
    super::player_flags::in_safe_zone(world, player)
        && super::sash::is_hostile_item(world, itemid)
        && !has_player_flag(world, player, pf::COMBAT_ZONE)
}

/// port: StringEx.ToPrintable — at most `max_length` text elements, control characters dropped.
// TODO(exact): .NET counts UTF-16 units and walks grapheme clusters; this walks chars.
#[crate::probe::hit]
pub fn to_printable(s: &str, max_length: usize) -> String {
    let n = s.encode_utf16().count().min(max_length);
    s.chars().take(n).filter(|c| !c.is_control()).collect()
}

/// port: BasePlayer.SanitizePlayerNameString — printable (32), rich text escaped, trimmed; blank → the id.
#[crate::probe::hit]
pub fn sanitize_player_name_string(player_name: &str, user_id: u64) -> String {
    let name = crate::conn::chat::escape_rich_text(&to_printable(player_name, 32)).trim().to_owned();
    if name.trim().is_empty() {
        return user_id.to_string();
    }
    name
}
