//! `TreeManager`: the billboard list of every tree and bush, in `CellSize` m cells, streamed to a
//! player on `SERVER_RequestTrees` (`EnableTreeStreaming`, vanilla's default). Trees are also
//! ordinary networkables in their grid groups (`saved`); this is the extra far-LOD channel.

use bevy_ecs::prelude::*;
use crate::math::cast::MonoClamp;
use rsf_proto::Message;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{Half3, Tree, TreeList};

use super::saved::Restored;
use super::visibility::VisibilityGrid;
use super::{NetId, NetIndex, Networkable, Transform, rpc};
use crate::math::Vec3;
use crate::net::Outbox;
use crate::world::WorldInfo;

pub const TREE_MANAGER_PREFAB: u32 = 1_308_421_945;
pub const SERVER_REQUEST_TREES: u32 = 1_907_121_457;
pub const CLIENT_RECEIVE_TREES: u32 = 2_644_606_552;
pub const CLIENT_TREE_DESTROYED: u32 = 3_375_778_829;
/// `TreeManager.CellSize`.
const CELL_SIZE: f32 = 100.0;
const MAX_GRID: i32 = 512;
/// `server.maxpacketsize_globaltrees`' default.
const MAX_PACKET_SIZE_GLOBAL_TREES: usize = 100;

/// `TreeManager.OnTreeSpawned` registered it: a `TreeEntity`, or a `BushEntity` with
/// `globalBillboard` (its default). The value is the registration order (`entities` ListHashSet).
#[derive(Component, Debug, Default)]
pub struct Billboard(pub u32);

/// A player still being streamed cells (`TreeManager.ToProcess`).
#[derive(Debug, Clone)]
pub(super) struct ToProcess {
    pub(super) player: Entity,
    pub(super) sent: Vec<bool>,
    left: i32,
    range: i32,
    old_cell: i32,
    last_processed: i32,
}

#[derive(Resource, Debug, Default)]
pub struct TreeManager {
    /// The `tree_manager` networkable the RPCs address.
    pub entity: Option<NetId>,
    world_size: f32,
    cell_size: f32,
    pub(super) grid: i32,
    /// Each cell's `TreeList`, serialized (`TreeCell.SerializedCell`); `None` when empty.
    pub(super) cells: Vec<Option<Vec<u8>>>,
    pub(super) pending: Vec<ToProcess>,
}

impl TreeManager {
    /// port: TreeManager.ToCellIndices
    #[crate::probe::hit]
    pub(super) fn cell_of(&self, pos: Vec3) -> (i32, i32) {
        let half = self.world_size / 2.0;
        let x = (pos.x + half).mono_clamp(0.0, self.world_size - 1.0);
        let z = (pos.z + half).mono_clamp(0.0, self.world_size - 1.0);
        (crate::math::cast::f32_i32(x / self.cell_size), crate::math::cast::f32_i32(z / self.cell_size))
    }

    pub fn trees_in_cell(&self, index: usize) -> Option<&[u8]> {
        self.cells.get(index)?.as_deref()
    }
}

/// port: TreeManager.ExtractTreeNetworkData
#[crate::probe::hit]
pub(super) fn tree_record(net: &Networkable, pos: Vec3, scale: f32) -> Tree {
    let (hx, hy, hz) = pos.half3();
    Tree {
        net_id: NetworkableId(net.id.0),
        prefab_id: net.prefab_id,
        position: Half3 {
            x: u32::from(hx),
            y: u32::from(hy),
            z: u32::from(hz),
        },
        scale,
    }
}

/// port: TreeManager.InitTreeGrid (PostServerLoad) — billboards in registration order, skipping
/// restricted groups (OnTreeSpawned).
#[crate::probe::hit]
pub fn init_tree_grid(world: &mut World) {
    let size = world.resource::<WorldInfo>().size as f32;
    let mut grid = crate::math::mathf::ceil_to_int(size / CELL_SIZE);
    grid = grid.mono_clamp(1, MAX_GRID);
    let cell_size = if grid == MAX_GRID {
        (size / grid as f32).ceil()
    } else {
        CELL_SIZE
    };
    let mut tm = TreeManager {
        entity: None,
        world_size: size,
        cell_size,
        grid,
        cells: Vec::new(),
        pending: Vec::new(),
    };
    let mut lists = vec![TreeList::default(); (grid * grid) as usize];
    for (pos, tree) in billboards(world) {
        let (x, y) = tm.cell_of(pos);
        lists[(y * grid + x) as usize].trees.push(tree);
    }
    tm.cells = lists
        .into_iter()
        .map(|l| (!l.trees.is_empty()).then(|| l.to_bytes().unwrap_or_default()))
        .collect();
    tm.entity = world
        .query::<&Networkable>()
        .iter(world)
        .find(|n| n.prefab_id == TREE_MANAGER_PREFAB)
        .map(|n| n.id);
    world.insert_resource(tm);
}

/// `TreeManager.entities` in registration order, each where it stands with its record; none in a restricted group.
fn billboards(world: &mut World) -> Vec<(Vec3, Tree)> {
    let vis = world.resource::<VisibilityGrid>().clone();
    let world_scale: std::collections::HashMap<NetId, f32> = world
        .query::<(&Networkable, &super::bounds::EntityScale)>()
        .iter(world)
        .map(|(n, s)| (n.id, s.0.y))
        .collect();
    let mut q = world.query::<(&Billboard, &Networkable, &Transform, Option<&Restored>)>();
    let mut trees: Vec<_> = q.iter(world).collect();
    trees.sort_by_key(|(b, ..)| b.0);
    let shown = trees.into_iter().filter(|(_, net, ..)| !net.group.is_some_and(|g| vis.is_restricted(g)));
    let record = |(_, net, tf, restored): (&Billboard, &Networkable, &Transform, Option<&Restored>)| {
        let scale = world_scale.get(&net.id).copied().unwrap_or_else(|| {
            restored
                .and_then(|r| r.0.base_entity.as_deref())
                .map(|b| b.scale.y)
                .filter(|s| *s != 0.0)
                .unwrap_or(1.0)
        });
        (tf.position, tree_record(net, tf.position, scale))
    };
    shown.map(record).collect()
}

/// port: TreeManager.OnTreeDestroyed (TreeEntity/BushEntity.DoServerDestroy, after the
/// entity's own destroys): out of its cell, then `CLIENT_TreeDestroyed(netId)` to the tree
/// manager's group.
#[crate::probe::hit]
pub fn on_tree_destroyed(world: &mut World, id: NetId, pos: Vec3) {
    let Some(mut tm) = world.get_resource_mut::<TreeManager>() else {
        return;
    };
    let (x, y) = tm.cell_of(pos);
    let i = (y * tm.grid + x) as usize;
    if let Some(Some(bytes)) = tm.cells.get(i)
        && let Ok(mut list) = TreeList::decode(bytes, rsf_proto::Limits::NONE)
        && let Some(k) = list.trees.iter().position(|t| t.net_id.0 == id.0)
    {
        list.trees.remove(k);
        tm.cells[i] = (!list.trees.is_empty()).then(|| list.to_bytes().unwrap_or_default());
    }
    let Some(manager) = tm
        .entity
        .and_then(|m| world.resource::<NetIndex>().0.get(&m).copied())
    else {
        return;
    };
    rpc::rpc_to_group(world, manager, CLIENT_TREE_DESTROYED, id.0.to_le_bytes().to_vec());
}

/// port: TreeManager.SERVER_RequestTrees → StartTreesBatch — the cells around the player now
/// (x-1..x+2 by y-1..y+2, as vanilla's bounds), the rest by `send_pending_trees`.
#[crate::probe::hit]
pub fn start_trees_batch(world: &mut World, player: Entity) {
    let Some(pos) = world.get::<Transform>(player).map(|t| t.position) else {
        return;
    };
    let Some(mut tm) = world.get_resource_mut::<TreeManager>() else {
        return;
    };
    let g = tm.grid;
    let mut sent = vec![false; (g * g) as usize];
    let mut left = g * g;
    let (cx, cy) = tm.cell_of(pos);
    let (x0, y0) = ((cx - 1).max(0), (cy - 1).max(0));
    let (x1, y1) = ((x0 + 3).min(g - 1), (y0 + 3).min(g - 1));
    let mut out = Vec::new();
    for y in y0..=y1 {
        for x in x0..=x1 {
            let i = (y * g + x) as usize;
            if let Some(b) = &tm.cells[i] {
                out.push(b.clone());
            }
            sent[i] = true;
            left -= 1;
        }
    }
    tm.pending.push(ToProcess {
        player,
        sent,
        left,
        range: 4,
        old_cell: cy * g + cx,
        last_processed: -1,
    });
    send_cells(world, player, out);
}

/// port: TreeManager.SendPendingTrees — every frame, rings outward from each player's cell.
/// Vanilla stops a player's turn once `PlayerBudgetMS` (0.01 ms) is spent, which in practice is
/// after the first non-empty cell; this sends exactly one per player per frame [inferred]. Under
/// lockstep the budget never runs out (`determinism::unbudgeted`): every pending cell goes now.
#[crate::probe::hit]
pub fn send_pending_trees(world: &mut World) {
    let unbudgeted = crate::determinism::unbudgeted(world);
    let Some(mut tm) = world.remove_resource::<TreeManager>() else {
        return;
    };
    tm.pending.retain(|r| world.get_entity(r.player).is_ok());
    tm.pending.sort_by_key(|r| std::cmp::Reverse(r.left));
    let mut sends = Vec::new();
    for i in 0..tm.pending.len() {
        let mut rec = tm.pending[i].clone();
        let pos = world
            .get::<Transform>(rec.player)
            .map(|t| t.position)
            .unwrap_or_default();
        let (cx, cy) = tm.cell_of(pos);
        let g = tm.grid;
        if rec.old_cell != cy * g + cx {
            rec.last_processed = -1;
            rec.range = 1;
            rec.old_cell = cy * g + cx;
        }
        let mut num = rec.range;
        while rec.left > 0 {
            if let Some(b) = ring(&tm, &mut rec, cx, cy, num) {
                sends.push((rec.player, b));
                if unbudgeted {
                    continue;
                }
                break;
            }
            num += 1;
            rec.last_processed = -1;
        }
        rec.range = num;
        tm.pending[i] = rec;
    }
    tm.pending.retain(|r| r.left > 0);
    world.insert_resource(tm);
    for (player, b) in sends {
        send_cells(world, player, vec![b]);
    }
}

/// One pass over the ring of width `num` around (cx, cy) in vanilla's order: top row, the side
/// columns, bottom row. Returns the first non-empty cell it marks sent.
fn ring(tm: &TreeManager, rec: &mut ToProcess, cx: i32, cy: i32, num: i32) -> Option<Vec<u8>> {
    let g = tm.grid;
    let (x0, y0) = ((cx - num / 2).max(0), (cy - num / 2).max(0));
    let (x1, y1) = ((x0 + num).min(g - 1), (y0 + num).min(g - 1));
    let mut order: Vec<i32> = (x0..=x1).map(|x| y0 * g + x).collect();
    if y1 - y0 > 1 {
        for y in y0 + 1..y1 {
            order.push(y * g + x0);
            if x1 != x0 {
                order.push(y * g + x1);
            }
        }
    }
    if y1 != y0 {
        order.extend((x0..=x1).map(|x| y1 * g + x));
    }
    order.into_iter().find_map(|i| send_to_player(tm, rec, i))
}

/// `SendPendingTrees`' local `SendToPlayer`.
fn send_to_player(tm: &TreeManager, rec: &mut ToProcess, index: i32) -> Option<Vec<u8>> {
    if rec.last_processed >= index || rec.sent[index as usize] {
        return None;
    }
    rec.last_processed = index;
    rec.sent[index as usize] = true;
    rec.left -= 1;
    tm.cells[index as usize].clone()
}

/// port: TreeManager.SendSnapshot — every billboard in `entities`' order, `server.maxpacketsize_globaltrees` to a message.
// TODO(exact): a tree spawned after the load has no registration order (u32::MAX), and ListHashSet.Remove's effect on it is not kept
#[crate::probe::hit]
pub fn send_snapshot(world: &mut World, player: Entity) {
    let trees: Vec<Tree> = billboards(world).into_iter().map(|(_, t)| t).collect();
    let lists = trees.chunks(MAX_PACKET_SIZE_GLOBAL_TREES).map(|c| TreeList { trees: c.to_vec() }.to_bytes().unwrap_or_default()).collect();
    send_cells(world, player, lists);
}

/// `ClientRPC(RpcTarget.Player("CLIENT_ReceiveTrees", player), cell)` from the tree manager.
fn send_cells(world: &mut World, player: Entity, cells: Vec<Vec<u8>>) {
    let Some(from) = world.get_resource::<TreeManager>().and_then(|t| t.entity) else {
        return;
    };
    let Some(conn) = world
        .get::<super::player::Player>(player)
        .and_then(|p| p.owner)
    else {
        return;
    };
    if !world.resource::<NetIndex>().0.contains_key(&from) {
        return;
    }
    let mut out = world.resource_mut::<Outbox>();
    for c in cells {
        rpc::client_rpc(&mut out, conn, from, CLIENT_RECEIVE_TREES, c);
    }
}
