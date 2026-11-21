//! BaseEntity-level methods the census charges to vending: the spatial grids' moves, the sync var
//! send's cache and header, the invalid-position kill, `PlayerInventory.CanWearItem`.

use serde_json::Value;

use crate::env::{Env, traced};

/// `BaseEntity.Query.Server`'s grids and `NpcFireManager.fireGrid` (`Spatial.Grid<T>`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grid {
    Entities,
    Players,
    Brains,
    Fires,
}

/// What the entity ports ask the engine besides [`Env`].
pub trait EntityEnv: Env {
    /// `transform.position`
    fn position(&mut self, ent: u64) -> [f32; 3];
    /// `Grid<T>.Move(ent, x, z)`.
    fn grid_move(&mut self, grid: Grid, ent: u64, x: f32, z: f32);
    /// `ent as BasePlayer != null`
    fn is_player(&mut self, ent: u64) -> bool;
    /// `BaseEntity.HasBrain`
    fn has_brain(&mut self, ent: u64) -> bool;
    /// `EntityTree.MovePlayer` (rsf-server entity/player_grid.rs).
    fn move_player(&mut self, ent: u64);
    /// `NpcFireManager.IsOnFire(ent)`.
    fn is_on_fire(&mut self, ent: u64) -> bool;
    /// The weaver's `ShouldInvalidateCache(nameID)` override.
    fn should_invalidate_cache(&mut self, ent: u64, name_id: u8) -> bool;
    /// `InvalidateNetworkCache()`.
    fn invalidate_network_cache(&mut self, ent: u64);
    /// `this.ToString()` (`prefab[netid]`).
    fn describe(&mut self, ent: u64) -> String;
    /// `Debug.Log(msg)`.
    fn log(&mut self, msg: &str);
    /// `BaseNetworkable.Kill()`.
    fn kill(&mut self, ent: u64);
    /// `PlayerInventory.WearItemCheck(item, canAdjustClothing, targetSlot).Result` of `player`'s
    /// inventory.
    fn wear_item_check(&mut self, player: u64, item: u64, can_adjust_clothing: bool, target_slot: i32) -> bool;
}

/// port: BaseEntity.Query.EntityTree.Move — the main grid, then a player's and a brain's.
pub fn tree_move(env: &mut dyn EntityEnv, ent: u64) {
    traced(env, "BaseEntity.Query.EntityTree.Move", ent, &[], |env| {
        let [x, _, z] = env.position(ent);
        env.grid_move(Grid::Entities, ent, x, z);
        if env.is_player(ent) {
            env.move_player(ent);
        }
        if env.has_brain(ent) {
            tree_move_brain(env, ent);
        }
    })
}

/// port: BaseEntity.Query.EntityTree.MoveBrain
pub fn tree_move_brain(env: &mut dyn EntityEnv, ent: u64) {
    traced(env, "BaseEntity.Query.EntityTree.MoveBrain", ent, &[], |env| {
        let [x, _, z] = env.position(ent);
        env.grid_move(Grid::Brains, ent, x, z);
    })
}

/// port: NpcFireManager.Move — only an entity on fire moves in the fire grid.
pub fn fire_move(env: &mut dyn EntityEnv, ent: u64) {
    traced(env, "NpcFireManager.Move", ent, &[], |env| {
        if env.is_on_fire(ent) {
            let [x, _, z] = env.position(ent);
            env.grid_move(Grid::Fires, ent, x, z);
        }
    })
}

/// port: BaseEntity.HandleCache
pub fn handle_cache(env: &mut dyn EntityEnv, ent: u64, name_id: u8) {
    traced(env, "BaseEntity.HandleCache", ent, &[("nameID", Value::from(name_id))], |env| {
        if env.should_invalidate_cache(ent, name_id) {
            env.invalidate_network_cache(ent);
        }
    })
}

/// `Message.Type.SyncVar` on the wire (rsf-net `MessageType::SyncVar.wire()`).
const SYNC_VAR_WIRE: u8 = 27 + 140;

/// port: BaseEntity.SV_SyncVarNetStart — the header `StartWrite` gets: packet id, entity id (u64
/// LE), the var's weaver id.
pub fn sync_var_net_start(ent: u64, name_id: u8) -> Vec<u8> {
    let mut w = Vec::with_capacity(10);
    w.push(SYNC_VAR_WIRE);
    w.extend_from_slice(&ent.to_le_bytes());
    w.push(name_id);
    w
}

/// port: BaseEntity.OnInvalidPosition — logged, then killed (BasePlayer overrides it).
pub fn on_invalid_position(env: &mut dyn EntityEnv, ent: u64) {
    traced(env, "BaseEntity.OnInvalidPosition", ent, &[], |env| {
        let [x, y, z] = env.position(ent);
        let name = env.describe(ent);
        // TODO(exact): Vector3.ToString() is F2 with .NET's midpoint rounding; Rust's {:.2} rounds ties to even.
        env.log(&format!("Invalid Position: {name} ({x:.2}, {y:.2}, {z:.2}) (destroying)"));
        env.kill(ent);
    })
}

/// port: PlayerInventory.CanWearItem(Item,Boolean,Int32)
/// port: PlayerInventory.CanWearItem(BasePlayer,Item,Int32) — the latter with `canAdjustClothing` true.
pub fn can_wear_item(env: &mut dyn EntityEnv, player: u64, item: u64, can_adjust_clothing: bool, target_slot: i32) -> bool {
    let args = [("canAdjustClothing", Value::Bool(can_adjust_clothing)), ("targetSlot", Value::from(target_slot))];
    traced(env, "PlayerInventory.CanWearItem", player, &args, |env| env.wear_item_check(player, item, can_adjust_clothing, target_slot))
}

#[cfg(test)]
#[path = "entity_tests.rs"]
mod tests;
