//! Small `BaseCorpse` / `LootableCorpse` / `NPCPlayerCorpse` members over `combat::corpse`'s
//! `PlayerCorpse` and plain values (BaseCorpse.cs, LootableCorpse.cs, NPCPlayerCorpse.cs).
//! Breadth pass: unwired.

use bevy_ecs::prelude::*;

use super::corpse::PlayerCorpse;

/// port: BaseCorpse.GetRemovalTime — the game mode's `CorpseRemovalTime`, else
/// `server.corpsedespawn`.
#[crate::probe::hit]
pub fn get_removal_time(game_mode_removal_time: Option<f32>, corpsedespawn: f32) -> f32 {
    game_mode_removal_time.unwrap_or(corpsedespawn)
}

/// port: NPCPlayerCorpse.GetRemovalTime — `server.npccorpsedespawn`.
#[crate::probe::hit]
pub fn npc_get_removal_time(npccorpsedespawn: f32) -> f32 {
    npccorpsedespawn
}

/// port: BaseCorpse.ShouldInheritNetworkGroup
#[crate::probe::hit]
pub fn should_inherit_network_group() -> bool {
    false
}

/// What `NpcFoodManager` hears of a corpse (BaseCorpse ServerInit / TransformChanged / DestroyShared).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FoodManagerCall {
    Add(Entity),
    Move(Entity),
    Remove(Entity),
}

/// port: BaseCorpse.TransformChanged — `NpcFoodManager.Move(this)`.
#[crate::probe::hit]
pub fn transform_changed(e: Entity) -> FoodManagerCall {
    FoodManagerCall::Move(e)
}

/// port: BaseCorpse.DestroyShared — server side: `NpcFoodManager.Remove(this)`.
#[crate::probe::hit]
pub fn destroy_shared(e: Entity, is_server: bool) -> Option<FoodManagerCall> {
    is_server.then_some(FoodManagerCall::Remove(e))
}

/// `BaseCorpse.spawnGroup`.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CorpseSpawnGroup(pub Option<Entity>);

/// port: BaseCorpse.ResetState — the spawn group dropped.
#[crate::probe::hit]
pub fn reset_state(g: &mut CorpseSpawnGroup) {
    g.0 = None;
}

/// port: BaseCorpse.TakeChildren — every child of `from` reparented to the corpse, in order;
/// returns the children to `SwitchParent`.
#[crate::probe::hit]
pub fn take_children(from_children: Option<&[Entity]>) -> Vec<Entity> {
    from_children.map_or_else(Vec::new, <[Entity]>::to_vec)
}

/// `LootableCorpse.blockBagDrop` and `firstLooted`.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LootableCorpseFlags {
    pub block_bag_drop: bool,
    pub first_looted: bool,
}

/// port: LootableCorpse.get_blockBagDrop
#[crate::probe::hit]
pub fn block_bag_drop(f: &LootableCorpseFlags) -> bool {
    f.block_bag_drop
}

/// port: LootableCorpse.set_blockBagDrop
#[crate::probe::hit]
pub fn set_block_bag_drop(f: &mut LootableCorpseFlags, v: bool) {
    f.block_bag_drop = v;
}

/// port: LootableCorpse.ResetState — `firstLooted` cleared (then BaseCorpse's).
#[crate::probe::hit]
pub fn lootable_reset_state(f: &mut LootableCorpseFlags, g: &mut CorpseSpawnGroup) {
    f.first_looted = false;
    reset_state(g);
}

/// port: LootableCorpse.get_playerName — `NameHelper.Get` returns the stored name.
#[crate::probe::hit]
pub fn player_name(c: &PlayerCorpse) -> &str {
    &c.player_name
}

/// port: LootableCorpse.set_playerName
#[crate::probe::hit]
pub fn set_player_name(c: &mut PlayerCorpse, v: String) {
    c.player_name = v;
}

/// port: LootableCorpse.get_streamerName
#[crate::probe::hit]
pub fn streamer_name(c: &PlayerCorpse) -> &str {
    &c.streamer_name
}

/// port: LootableCorpse.set_streamerName
#[crate::probe::hit]
pub fn set_streamer_name(c: &mut PlayerCorpse, v: String) {
    c.streamer_name = v;
}

/// port: LootableCorpse.PreDropItems — nothing on the base class.
#[crate::probe::hit]
pub fn pre_drop_items() {}

/// port: NPCPlayerCorpse.PreDropItems — an NPC corpse's container 1 (wear) is emptied before the
/// drop when it has two or more containers (`ItemManager.DoRemoves` follows).
#[crate::probe::hit]
pub fn npc_pre_drop_items(container_count: usize) -> Option<usize> {
    pre_drop_items();
    (container_count >= 2).then_some(1)
}

/// `NPCPlayerCorpse.lootEnabled`.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LootEnabled(pub bool);

/// port: NPCPlayerCorpse.EnableLooting
#[crate::probe::hit]
pub fn enable_looting(l: &mut LootEnabled) {
    l.0 = true;
}

/// `LootableCorpse.DoServerDestroy`'s bag-drop gate — dropped unless blocked; the flag resets.
pub fn take_bag_drop(f: &mut LootableCorpseFlags) -> bool {
    let drop = !f.block_bag_drop;
    f.block_bag_drop = false;
    drop
}

/// port: LootableCorpse.DropItems — a backpack drop of the containers unless
/// `global.disableBagDropping`; it carries the corpse's player name and steam id.
#[crate::probe::hit]
pub fn drop_items(c: &PlayerCorpse, disable_bag_dropping: bool) -> Option<(String, u64)> {
    (!disable_bag_dropping).then(|| (c.player_name.clone(), c.player_steam_id))
}
