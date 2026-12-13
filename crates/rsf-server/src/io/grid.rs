//! PowergridManager (the point entity a save restores): heavy fuses in PowergridFuseBoxes →
//! `CurrentStage` (auto-saved sync var) and `On`, the stage pushed to the grid's entities
//! (`grid_queue`), the fuses' decay (`grid_decay`). Arithmetic: rsf_io::powergrid
//! (docs/server/DEPLOYABLES.md § Powergrid).

use std::ops::Range;

use bevy_ecs::prelude::*;
use rsf_io::powergrid::{self as pg, GridConvars};

use super::IoState;
use crate::deployable::ctx::{self, Args};
use crate::entity::net_cached::with_query;
use crate::entity::{Networkable, sync_vars};
use crate::loot::LootInventory;
use crate::probe::V;

/// `StringPool.Get("assets/bundled/prefabs/system/powergrid_manager.prefab")`.
pub const MANAGER_PREFAB: u32 = 2_475_379_399;
pub const SERVER_TICK: &str = "PowergridManager.ServerTick";
pub const DETERIORATION_TICK: &str = "PowergridManager.ServerFuseDeteriorationTick";
const ON: i32 = crate::base::flags::ON;

#[derive(Resource, Debug, Default)]
pub struct Grid {
    pub conv: GridConvars,
    /// `PowergridStageConfig.stages[*].requiredFuses` (truth powergridstages.json).
    stages: Option<Vec<i32>>,
    /// `RecyclerConfig`: (recyclerType, requiredPowergridStageToUse).
    recyclers: Vec<(i32, i32)>,
    manager: Option<Entity>,
    previous_inserted: i32,
    has_ticked_once: bool,
    last_deterioration: f32,
    /// `fuseBoxes` with `GetMaxNoOfFuses`.
    boxes: Vec<(Entity, i32)>,
    /// `insertedFuses`: box, item uid.
    fuses: Vec<(Entity, u64)>,
    /// `stageChangeWorkQueue` restarted: it runs in this frame's `ServerMgr.Update`.
    queue_running: bool,
    /// Containers seen at the last box scan.
    inventories: usize,
    /// The `ConsoleVars::stamp` `conv` was read at.
    conv_stamp: Option<u64>,
}

impl Grid {
    /// The manager's `CurrentStage`, with a manager.
    pub fn stage(&self, world: &World) -> Option<i32> {
        self.manager.map(|m| current_stage(world, m))
    }

    /// A manager spawned after the load (`grid_spawn`): its decay clock from `now`.
    pub fn adopt_manager(&mut self, m: Entity, now: f32) {
        self.manager = Some(m);
        self.last_deterioration = now;
    }

    /// `RecyclerConfig.TryGetConfigForType(ty).requiredPowergridStageToUse`, 0 without one.
    pub fn recycler_required_stage(&self, ty: i32) -> i32 {
        self.recyclers.iter().find(|r| r.0 == ty).map_or(0, |r| r.1)
    }
}

/// [`Grid::recycler_required_stage`] also before the grid installs (a fresh world's map
/// recyclers spawn before PostServerLoad; `RecyclerConfig` is an asset, there already).
pub fn recycler_required_stage(world: &World, ty: i32) -> i32 {
    match world.get_resource::<Grid>() {
        Some(g) => g.recycler_required_stage(ty),
        None => load_config(world).1.iter().find(|r| r.0 == ty).map_or(0, |r| r.1),
    }
}

fn layout(b: &[u8]) -> Option<Vec<Range<usize>>> {
    (b.len() >= 4).then(|| std::iter::once(0..4).collect())
}

fn current_stage(world: &World, m: Entity) -> i32 {
    sync_vars::bytes(world, m).and_then(|b| b.get(0..4)).map_or(0, |s| i32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn read_convars(world: &World) -> GridConvars {
    let vars = world.get_resource::<crate::conn::convars::ConsoleVars>();
    let get = |n: &str| vars.and_then(|v| v.get(n));
    let f = |n: &str, d: f32| get(n).and_then(|s| s.parse().ok()).unwrap_or(d);
    let i = |n: &str, d: i32| get(n).and_then(|s| s.parse().ok()).unwrap_or(d);
    let d = GridConvars::default();
    GridConvars {
        enabled: get("powergrid.enabled").and_then(crate::config::parse_bool).unwrap_or(d.enabled),
        simulate_fuses: i("powergrid.simulatepowerplantfuses", d.simulate_fuses),
        fuse_lifespan: f("powergrid.fuselifespanseconds", d.fuse_lifespan),
        full_decay_count: i("powergrid.fusefulldecaycount", d.full_decay_count),
        slow_min: f("powergrid.fuseslowdecayfractionmin", d.slow_min),
        slow_max: f("powergrid.fuseslowdecayfractionmax", d.slow_max),
        low_pop: i("powergrid.fusedecaylowpop", d.low_pop),
        high_pop: i("powergrid.fusedecayhighpop", d.high_pop),
        low_pop_scale: f("powergrid.fusedecaylowpopscale", d.low_pop_scale),
        base_output: i("powergrid.powerlinebasepoweroutput", d.base_output),
        max_output: i("powergrid.powerlinemaxpoweroutput", d.max_output),
    }
}

/// truth powergridstages.json: the stages' fuse counts and the recycler types' stages.
fn load_config(world: &World) -> (Option<Vec<i32>>, Vec<(i32, i32)>) {
    let Some(dir) = world.get_resource::<crate::config::ServerConfig>().map(|c| c.truth.clone()) else { return (None, Vec::new()) };
    let text = std::fs::read_to_string(dir.join("powergridstages.json")).ok();
    let v: Option<serde_json::Value> = text.and_then(|t| serde_json::from_str(&t).ok());
    let int = |x: &serde_json::Value, k: &str| x.get(k).and_then(|y| y.as_i64()).map(|y| y as i32);
    let stages = v.as_ref().and_then(|v| v.get("requiredFuses")?.as_array().map(|a| a.iter().filter_map(|x| x.as_i64().map(|x| x as i32)).collect()));
    let recyclers = v
        .as_ref()
        .and_then(|v| v.get("recyclers")?.as_array().map(|a| a.iter().filter_map(|r| Some((int(r, "recyclerType")?, int(r, "requiredPowergridStageToUse")?))).collect()))
        .unwrap_or_default();
    if stages.is_none() {
        tracing::warn!("powergrid: no powergridstages.json in the truth dir — the grid stays at stage 0");
    }
    (stages, recyclers)
}

/// The fuse items of a box that pass its filter, in slot order.
fn box_fuses(world: &World, e: Entity) -> Vec<u64> {
    let Some(c) = world.get::<LootInventory>(e).map(|c| &c.0) else { return Vec::new() };
    let mut v: Vec<(i32, u64)> = c.items.iter().filter(|i| c.allowed_items.contains(&i.itemid)).map(|i| (i.position, i.uid)).collect();
    v.sort_unstable();
    v.into_iter().map(|(_, uid)| uid).collect()
}

/// port: PowergridManager.ServerInit (Server_RestoreFuseInsertionOrder) — the
/// restored manager, the fuse boxes' ServerInit registration and their loaded fuses in the
/// saved `fuseItemIds` order (the rest after, as loaded).
/// port: PowergridManager.PostServerLoad
#[crate::probe::hit]
pub fn post_server_load(world: &mut World) {
    let mut q = world.query::<(Entity, &Networkable)>();
    let manager = q.iter(world).find(|(_, n)| n.prefab_id == MANAGER_PREFAB).map(|(e, _)| e);
    let mut boxes: Vec<(u64, Entity)> = q.iter(world).map(|(e, n)| (n.id.0, e)).collect();
    boxes.sort_unstable();
    boxes.retain(|&(_, e)| ctx::is(world, e, "PowergridFuseBox"));
    let (stages, recyclers) = load_config(world);
    let mut g = Grid { conv: read_convars(world), stages, recyclers, manager, ..Default::default() };
    for &(_, e) in &boxes {
        let max = world.get::<LootInventory>(e).map_or(0, |c| c.0.capacity);
        g.boxes.push((e, max));
        g.fuses.extend(box_fuses(world, e).into_iter().map(|uid| (e, uid)));
    }
    let order: Vec<u64> = manager
        .and_then(|m| world.get::<crate::entity::saved::Restored>(m))
        .and_then(|r| r.0.powergrid_manager.as_ref().map(|p| p.fuse_item_ids.iter().map(|i| i.0).collect()))
        .unwrap_or_default();
    let mut ordered: Vec<(Entity, u64)> = order.iter().filter_map(|&uid| g.fuses.iter().position(|f| f.1 == uid).map(|k| g.fuses.remove(k))).collect();
    ordered.append(&mut g.fuses);
    g.fuses = ordered;
    if manager.is_some() {
        g.last_deterioration = crate::determinism::start::time(world);
    }
    world.insert_resource(g);
    set_graph_state(world);
}

/// `powergrid.enabled` with a manager (rsf_io's `conv.powergrid`) and the powerline energy.
fn set_graph_state(world: &mut World) {
    let Some(g) = world.get_resource::<Grid>() else { return };
    let on = g.manager.is_some() && g.conv.enabled;
    let sockets: i32 = g.boxes.iter().map(|b| b.1).sum();
    let energy = if g.manager.is_some() && g.stages.is_some() { pg::powerline_energy(g.fuses.len(), sockets, &g.conv) } else { 0 };
    if let Some(mut s) = world.get_resource_mut::<IoState>() {
        s.io.conv.set_powergrid(Some(on));
        s.io.world.powerline_energy = energy;
    }
}

// held, not set: the graph reads both through `Grid`, which a vector's convar undo doesn't restore
inventory::submit! {
    crate::watch::Static { path: "Powergrid.enabled", read: |w| w.get_resource::<Grid>().map_or(V::Null, |g| V::Bool(g.conv.enabled)), set: None }
}
inventory::submit! {
    crate::watch::Static {
        path: "PowergridManager.ServerInstance.isSpawned",
        read: |w| w.get_resource::<Grid>().and_then(|g| g.manager).map_or(V::Null, |_| V::Bool(true)),
        set: None,
    }
}

/// Per frame, first in `ServerMgr.Update`: fuses players moved (OnItemAddedOrRemoved) and the
/// convars. Returns the stage when the stage-change work queue is to run this frame (after
/// `IOEntity.ProcessQueue`: `grid_queue::run_stage_queue`).
pub fn frame(world: &mut World) -> Option<i32> {
    let mut g = world.remove_resource::<Grid>()?;
    let stamp = world.get_resource::<crate::conn::convars::ConsoleVars>().map(|v| v.stamp());
    if stamp.is_none() || stamp != g.conv_stamp {
        g.conv = read_convars(world);
        g.conv_stamp = stamp;
    }
    with_query::<(Entity, &Networkable, &LootInventory), (), _>(world, |q, world| {
        // an archetypal query: the size hint is the exact count
        let n = q.iter(world).size_hint().0;
        if n != g.inventories {
            // a fuse box's ServerInit (Server_AddPowergridFuseBox): rescan when containers come or go
            g.inventories = n;
            let mut new: Vec<(u64, Entity, i32)> = q.iter(world).filter(|(e, ..)| !g.boxes.iter().any(|b| b.0 == *e)).map(|(e, net, c)| (net.id.0, e, c.0.capacity)).collect();
            new.sort_unstable_by_key(|x| x.0);
            g.boxes.extend(new.into_iter().filter(|&(_, e, _)| ctx::is(world, e, "PowergridFuseBox")).map(|(_, e, c)| (e, c)));
        }
    });
    g.boxes.retain(|&(e, _)| world.get_entity(e).is_ok());
    g.fuses.retain(|&(e, uid)| box_fuses(world, e).contains(&uid));
    for &(e, _) in &g.boxes {
        for uid in box_fuses(world, e) {
            if !g.fuses.iter().any(|f| f.1 == uid) {
                g.fuses.push((e, uid));
            }
        }
    }
    let run = std::mem::take(&mut g.queue_running);
    let stage = g.stage(world).unwrap_or(0);
    world.insert_resource(g);
    set_graph_state(world);
    run.then_some(stage)
}

/// port: PowergridManager.ServerTick — a changed fuse count re-derives the stage; a new stage
/// sets `CurrentStage` and `On`, restarts the work queue and tells the fuse boxes.
#[crate::probe::hit]
pub fn server_tick(world: &mut World) {
    let Some(mut g) = world.remove_resource::<Grid>() else { return };
    let (Some(m), true) = (g.manager, g.conv.enabled) else {
        world.insert_resource(g);
        return;
    };
    let n = pg::inserted_fuses(g.fuses.len(), &g.conv);
    let mut changed = None;
    if n != g.previous_inserted || !g.has_ticked_once {
        g.previous_inserted = n;
        let stage = pg::calculate_current_stage(g.stages.as_deref().unwrap_or(&[]), g.fuses.len(), &g.conv);
        if current_stage(world, m) != stage || !g.has_ticked_once {
            g.queue_running = true;
            changed = Some((stage, g.boxes.iter().map(|b| b.0).collect::<Vec<_>>()));
        }
    }
    g.has_ticked_once = true;
    world.insert_resource(g);
    let Some((stage, boxes)) = changed else { return };
    if let Some(b) = sync_vars::bytes_mut(world, m).filter(|b| b.len() >= 4)
        && b[0..4] != stage.to_le_bytes()
    {
        b[0..4].copy_from_slice(&stage.to_le_bytes());
        sync_vars::queue(world, m, 0, layout);
    }
    if ctx::has(world, m, ON) != (stage > 0) {
        ctx::set_local(world, m, ON, stage > 0);
        let f = ctx::flags(world, m);
        crate::guns::broadcast::send_flags(world, m, f);
    }
    for b in boxes {
        ctx::rpc_group(world, b, "ClientRPC_OnPowergridStageChanged", Args::new().i32(stage));
    }
}

/// The ticks lockstep's invoke list doesn't hold: ServerTick every frame (always: a repeat-0
/// invoke), the decay tick every second without jitter (unlocked runs).
pub fn late_update(world: &mut World) {
    let Some(g) = world.get_resource::<Grid>() else { return };
    let Some(m) = g.manager else { return };
    let due = crate::determinism::start::time(world) - g.last_deterioration >= 1.0;
    let own_server_tick = !crate::entity::invoke_handler::is_invoking(world, m, SERVER_TICK);
    let own_decay = !crate::entity::invoke_handler::is_invoking(world, m, DETERIORATION_TICK);
    if own_server_tick {
        server_tick(world);
    }
    if due && own_decay {
        super::grid_decay::deterioration_tick(world);
    }
}

/// port: PowergridManager.Save (forDisk) — `fuseItemIds` = the inserted fuses in order.
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, info: crate::entity::save::SaveInfo, msg: &mut rsf_proto::generated::protobuf::Entity) {
    let Some(g) = world.get_resource::<Grid>().filter(|g| info.for_disk && g.manager == Some(e)) else { return };
    let ids = g.fuses.iter().map(|f| rsf_proto::generated::global::ItemId(f.1)).collect();
    msg.powergrid_manager = Some(Box::new(rsf_proto::generated::protobuf::PowergridManager { fuse_item_ids: ids }));
}

/// The decay tick's inputs: the inserted fuses (box, uid), the last tick's time, the convars.
pub(super) type Tick = (Vec<(Entity, u64)>, f32, GridConvars);

/// For the decay tick, the time moved on to `now`.
pub(super) fn take_tick(world: &mut World, now: f32) -> Option<Tick> {
    let mut g = world.get_resource_mut::<Grid>()?;
    g.manager?;
    let last = std::mem::replace(&mut g.last_deterioration, now);
    Some((g.fuses.clone(), last, g.conv))
}
