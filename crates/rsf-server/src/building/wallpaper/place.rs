//! `WallpaperPlanner`'s side of `Planner.DoPlace`: the paper goes onto the block, no entity spawns.

use bevy_ecs::prelude::*;

use super::{has_side, set, sight};
use crate::building::defs::{Construction, Cost};
use crate::building::geom::trs_point;
use crate::building::pay::{self, Toast};
use crate::building::target::Target;
use crate::building::{Block, BuildingDefs};
use crate::deployable::signs::spray::WallpaperMode;
use crate::entity::Networkable;
use crate::math::mathf::round_to_int;

pub fn is_planner(world: &World, planner: Entity) -> bool {
    crate::deployable::ctx::is(world, planner, "WallpaperPlanner")
}

/// port: WallpaperPlanner.Save — each category's skin is 0 (see `do_build`), so the message is empty.
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, msg: &mut rsf_proto::generated::protobuf::Entity) {
    if is_planner(world, e) {
        msg.wallpaper_tool.get_or_insert_default();
    }
}

/// port: WallpaperPlanner.GetDeployable(NetworkableId) — as the construction that carries it.
#[crate::probe::hit]
pub fn deployable(world: &World, target: Option<Entity>) -> Option<u32> {
    let block = target.filter(|&e| world.get::<Block>(e).is_some())?;
    world.resource::<BuildingDefs>().wallpaper.deployable(world.get::<Networkable>(block)?.prefab_id)
}

fn builds_free(world: &World, player: Entity) -> bool {
    let free_build = false; // TODO(exact): `Creative.freeBuild` (default false)
    free_build && crate::entity::player_stall::is_in_creative_mode(world, player)
}

fn placement_price(world: &World) -> Option<Cost> {
    world.resource::<BuildingDefs>().wallpaper.price
}

/// port: WallpaperPlanner.HasClothForPlacement
#[crate::probe::hit]
fn has_cloth(world: &World, player: Entity) -> bool {
    builds_free(world, player)
        || placement_price(world).is_some_and(|p| pay::get_amount(world, player, p.itemid) as f32 >= p.amount)
}

/// port: WallpaperPlanner.PayForPlacement
#[crate::probe::hit]
fn pay_for_placement(world: &mut World, player: Entity) {
    if let Some(price) = placement_price(world).filter(|_| !builds_free(world, player)) {
        pay::pay_costs(world, player, &[price], Toast::Quoted);
    }
}

/// `RoundToInt(turn / step) * (int)step % 360`: a wall's step is 0, so every turn is the same one there.
fn snapped(turn: f32, step: f32) -> i32 {
    round_to_int(turn / step).wrapping_mul(crate::math::cast::f32_i32(step)) % 360
}

/// port: WallpaperPlanner.DoBuild — `item_skin`: the tool's `skinID` until a mode is chosen; every category's
/// skin is 0 (`signs::spray::change_tool_skin`), so 0 is also what goes on.
#[crate::probe::hit]
pub fn do_build(world: &mut World, planner: Entity, target: &Target, c: &Construction, item_skin: u64) {
    let player = target.player;
    let (Some(t), Some((_, socket))) = (target.entity.as_ref(), target.socket.as_ref()) else { return };
    let block = t.entity;
    if world.get::<Block>(block).is_none() {
        return;
    }
    let side = usize::from(!socket.name.ends_with('1'));
    if !sight::can_see_socket(world, block, player, side) {
        tracing::debug!(target: "rsf_server::validate", "DoPlace rejected: wallpaper socket {side} not visible");
        return;
    }
    let has = has_side(world, block, side);
    let tool_skin = if world.get::<WallpaperMode>(planner).is_some() { 0 } else { item_skin };
    let paper = world.get::<Block>(block).map(|b| b.paper[side]);
    if let Some(p) = paper.filter(|p| has && p.id == tool_skin) {
        let step = c.rotation_amount.y;
        let (new, old) = (snapped(target.rotation.y, step), snapped(p.rotation, step));
        if new == old || (new + 180) % 360 == old {
            return;
        }
    }
    if !has {
        let Some(price) = placement_price(world) else { return };
        if !has_cloth(world, player) {
            return pay::send_failed_resources(world, player, &[price]);
        }
        pay_for_placement(world, player);
    }
    set(world, block, 0, side, target.rotation.y);
    if let Some(fx) = c.deployable.as_ref().and_then(|d| d.place_effect.clone()) {
        let up = t.rotation.rotate(rsf_physics::v3(0.0, 1.0, 0.0));
        crate::combat::effects::run_at(world, &fx, trs_point(t.position, t.rotation, socket.position), up, 0);
    }
}
