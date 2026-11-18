//! A billboard entity spawned after load (`entity.spawn`, …) joins `TreeManager`'s grid and is
//! announced to the players already holding its cell.

use bevy_ecs::prelude::*;
use rsf_proto::Message;
use rsf_proto::generated::protobuf::TreeList;

use super::trees::{TreeManager, tree_record};
use super::visibility::VisibilityGrid;
use super::{NetIndex, Networkable, Transform};
use crate::truth::Prefabs;

const CLIENT_TREE_SPAWNED: u32 = 32_051_427;

/// port: TreeManager.OnTreeSpawned (TreeEntity.ServerInitPostNetworkGroupAssign, BushEntity
/// with `globalBillboard`) — appended to its cell, then `CLIENT_TreeSpawned` to the manager's
/// subscribers but those still being streamed that cell. Skipped while the save loads: the
/// grid is built from every billboard at once then (`init_tree_grid`).
#[crate::probe::hit]
pub fn on_tree_spawned(world: &mut World, e: Entity) {
    if !world.contains_resource::<TreeManager>() || world.contains_resource::<crate::stability::LoadingSave>() {
        return;
    }
    let (Some(net), Some(pos)) = (world.get::<Networkable>(e).cloned(), world.get::<Transform>(e).map(|t| t.position)) else {
        return;
    };
    let billboard = world.resource::<Prefabs>().get(net.prefab_id).is_some_and(|p| p.is("TreeEntity") || (p.is("BushEntity") && p.global_billboard));
    if !billboard || net.group.is_some_and(|g| world.resource::<VisibilityGrid>().is_restricted(g)) {
        return;
    }
    // registration order only matters to init_tree_grid, which ran already
    world.entity_mut(e).insert(super::trees::Billboard(u32::MAX));
    let scale = world.get::<super::bounds::EntityScale>(e).map_or(1.0, |s| s.0.y);
    let tree = tree_record(&net, pos, scale);
    let (streaming, manager) = {
        let mut tm = world.resource_mut::<TreeManager>();
        let (x, y) = tm.cell_of(pos);
        let index = (y * tm.grid + x) as usize;
        let mut list = tm.cells[index]
            .as_deref()
            .and_then(|b| TreeList::decode(b, rsf_proto::Limits::NONE).ok())
            .unwrap_or_default();
        list.trees.push(tree.clone());
        tm.cells[index] = Some(list.to_bytes().unwrap_or_default());
        let streaming: Vec<Entity> = tm.pending.iter().filter(|p| !p.sent[index]).map(|p| p.player).collect();
        (streaming, tm.entity)
    };
    let Some((id, group)) = manager
        .and_then(|m| world.resource::<NetIndex>().0.get(&m).copied())
        .and_then(|m| world.get::<Networkable>(m))
        .and_then(|n| Some((n.id.0, n.group?)))
    else {
        return;
    };
    let skip: Vec<_> = streaming.iter().filter_map(|&p| world.get::<super::player::Player>(p)?.owner).collect();
    let to: Vec<_> = world.resource::<super::groups::Groups>().subscribers(group).iter().copied().filter(|c| !skip.contains(c)).collect();
    if to.is_empty() {
        return;
    }
    let msg = rsf_net::RpcMessage { entity: id, name_id: CLIENT_TREE_SPAWNED, args: tree.to_bytes().unwrap_or_default() };
    if let Some(data) = crate::net::encode(&msg) {
        world.resource_mut::<crate::net::Outbox>().broadcast(to, &data, crate::net::SendInfo::RELIABLE);
    }
}
