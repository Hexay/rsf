//! The grid's `IPowergridEntity`s and PowergridStageChangeWorkQueue: generators and water
//! catchers needing a stage, access points (rsf-io nodes), recyclers and rentable shops, each
//! told the manager's stage (docs/server/DEPLOYABLES.md § Powergrid).

use bevy_ecs::prelude::*;
use rsf_io::kind::Kind;

use super::grid::Grid;
use super::grid_stage_run::StageRun;
use super::{IoState, with_io};
use crate::base::flags::{RESERVED11, RESERVED12};
use crate::deployable::ctx;
use crate::entity::{Networkable, Transform, sync_vars};

const POWER_PLANT: &str = "assets/bundled/prefabs/autospawn/monument/large/powerplant_1.prefab";

#[derive(Clone, Copy)]
enum Target {
    Node(u64),
    Recycler(Entity),
    Shop(Entity),
}

/// `IPowergridEntity.Server_ShouldConnectToPowergrid` among the ported IO kinds.
fn is_grid_node(io: &rsf_io::graph::Io, id: u64) -> bool {
    match &io.n(id).kind {
        Kind::Generator(g) => g.required_powergrid_stage > 0,
        Kind::PowergridAccess { .. } => true,
        Kind::Liquid(_) => rsf_io::catcher::connects_to_powergrid(io, id),
        _ => false,
    }
}

fn target(world: &World, e: Entity) -> Option<Target> {
    let id = world.get::<Networkable>(e)?.id.0;
    // Gotcha: a vending machine is a ContainerIOEntity, so a rented shop's is a graph node too.
    if ctx::is(world, e, "RentableShopVendingMachine") {
        return Some(Target::Shop(e));
    }
    if ctx::is(world, e, "Recycler") {
        return Some(Target::Recycler(e));
    }
    let s = world.get_resource::<IoState>()?;
    (s.io.nodes.contains_key(&id) && is_grid_node(&s.io, id)).then_some(Target::Node(id))
}

/// port: PowergridStageChangeWorkQueue.RunList — every grid entity by distance to the power
/// plant (`FindSortedInsertIndex`: ties in spawn order), each told the stage, this frame's part of
/// them (`grid_stage_run`; `stageChangeWorkQueueDelayBetweenJobs` 0).
#[crate::probe::hit]
pub fn run_stage_queue(world: &mut World, stage: i32) {
    let held = world.get_resource_mut::<Grid>().and_then(|mut g| g.stage_run.take());
    let mut run = match held {
        Some(r) => r,
        None => {
            let jobs = sorted_entities(world);
            StageRun::start(world, jobs)
        }
    };
    for e in run.take_due(crate::clocks::now(world)) {
        if let Some(t) = target(world, e) {
            stage_changed(world, t, stage);
        }
    }
    if let Some(mut g) = world.get_resource_mut::<Grid>() {
        g.queue_running = !run.finished();
        g.stage_run = (!run.finished()).then_some(run);
    }
}

fn sorted_entities(world: &mut World) -> Vec<Entity> {
    let plant = power_plant_position(world);
    let mut q = world.query::<(Entity, &Networkable, &Transform)>();
    let all: Vec<(Entity, u64, [f32; 3])> = q.iter(world).map(|(e, n, t)| (e, n.id.0, [t.position.x, t.position.y, t.position.z])).collect();
    let mut ents: Vec<(f32, u64, Entity)> = all
        .into_iter()
        .filter(|&(e, ..)| target(world, e).is_some())
        .map(|(e, id, p)| {
            let d = [p[0] - plant[0], p[1] - plant[1], p[2] - plant[2]];
            (d[0] * d[0] + d[1] * d[1] + d[2] * d[2], id, e)
        })
        .collect();
    ents.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    ents.into_iter().map(|(_, _, e)| e).collect()
}

fn stage_changed(world: &mut World, t: Target, stage: i32) {
    match t {
        Target::Node(id) => with_io(world, |io| match io.n(id).kind {
            Kind::Generator(_) => rsf_io::switches::generator_powergrid_stage_changed(io, id, stage),
            Kind::PowergridAccess { .. } => rsf_io::monument::access_stage_changed(io, id, stage),
            Kind::Liquid(_) => rsf_io::catcher::powergrid_stage_changed(io, id, stage),
            _ => {}
        }),
        Target::Recycler(e) => recycler_stage_changed(world, e, stage),
        Target::Shop(e) => shop_stage_changed(world, e, stage),
    }
}

/// port: PowergridManager.GetPowerPlantPosition — computed once, then cached (`IoState`; no new
/// resource type: it would reorder query iteration).
#[crate::probe::hit]
fn power_plant_position(world: &mut World) -> [f32; 3] {
    if let Some(p) = world.get_resource::<IoState>().and_then(|s| s.power_plant) {
        return p;
    }
    let pos = mean_power_plant(world);
    if let Some(mut s) = world.get_resource_mut::<IoState>() {
        s.power_plant = Some(pos);
    }
    pos
}

/// The mean of the power plant monuments' map positions (their MonumentInfo sits on the prefab
/// root), else the origin.
fn mean_power_plant(world: &World) -> [f32; 3] {
    let Some(info) = world.get_resource::<crate::world::WorldInfo>() else { return [0.0; 3] };
    let id = world.resource::<crate::truth::StringPool>().get(POWER_PLANT);
    let at: Vec<[f32; 3]> = info.prefabs.iter().filter(|p| p.id == id).map(|p| [p.position.x, p.position.y, p.position.z]).collect();
    match at.len() {
        0 => [0.0; 3],
        1 => at[0],
        n => {
            let s = at.iter().fold([0.0f32; 3], |a, p| [a[0] + p[0], a[1] + p[1], a[2] + p[2]]);
            [s[0] / n as f32, s[1] / n as f32, s[2] / n as f32]
        }
    }
}

/// port: PowergridManager.Server_AddPowergridEntity's live notify — a grid entity spawned while
/// the manager runs gets the current stage at once.
#[crate::probe::hit]
pub fn on_spawned(world: &mut World, e: Entity) {
    let Some(stage) = world.get_resource::<Grid>().and_then(|g| g.stage(world)) else { return };
    if let Some(t) = target(world, e) {
        stage_changed(world, t, stage);
    }
}

/// `FlagsUpdateScope(SendNetworkUpdate_Flags).Set(flag, on)`.
pub(crate) fn set_flag_sent(world: &mut World, e: Entity, flag: i32, on: bool) {
    if ctx::set_local(world, e, flag, on) {
        let f = ctx::flags(world, e);
        crate::guns::broadcast::send_flags(world, e, f);
    }
}

/// port: RentableShopVendingMachine.Server_OnPowergridStageChanged — `Reserved12` while staged.
#[crate::probe::hit]
fn shop_stage_changed(world: &mut World, e: Entity, stage: i32) {
    set_flag_sent(world, e, RESERVED12, stage > 0);
}

pub(crate) fn recycler_layout(b: &[u8]) -> Option<Vec<std::ops::Range<usize>>> {
    (b.len() >= 8).then(|| vec![0..4, 4..8])
}

pub(crate) fn recycler_var(world: &World, e: Entity, k: usize) -> i32 {
    sync_vars::bytes(world, e).and_then(|b| b.get(k * 4..k * 4 + 4)).map_or(0, |s| i32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

/// port: Recycler.ServerInit's powergrid part, a spawn outside a save load: `base.ServerInit`'s
/// `Server_AddPowergridEntity` tells it the stage, then `RecyclerTypeSyncVar` = its prefab's type
/// and the refresh. A spawned rentable shop is only told the stage.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    let t = target(world, e);
    if t.is_some() {
        // BaseEntity.ServerInit's Server_AddPowergridEntity sorts by distance to the plant
        power_plant_position(world);
    }
    if world.contains_resource::<crate::stability::LoadingSave>() || matches!(t, None | Some(Target::Node(_))) {
        return;
    }
    let ty = ctx::prefab(world, e).and_then(|p| p.fields.base.recycler_type);
    if ty.is_some()
        && let Some(base) = world.get_mut::<crate::entity::saved::Restored>(e).and_then(|r| r.into_inner().0.base_entity.as_deref_mut())
    {
        base.sync_vars.get_or_insert_with(|| vec![0; 8]);
    }
    on_spawned(world, e);
    let Some(ty) = ty else { return };
    if let Some(b) = sync_vars::bytes_mut(world, e).filter(|b| b.len() >= 8 && b[4..8] != ty.to_le_bytes()) {
        b[4..8].copy_from_slice(&ty.to_le_bytes());
        sync_vars::queue(world, e, 1, recycler_layout);
    }
    recycler_refresh(world, e);
}

/// port: Recycler.Server_OnPowergridStageChanged — `CurrentReceivedPowergridStage` (auto-saved
/// sync var 0), then the refresh.
#[crate::probe::hit]
fn recycler_stage_changed(world: &mut World, e: Entity, stage: i32) {
    if let Some(b) = sync_vars::bytes_mut(world, e).filter(|b| b.len() >= 8)
        && b[0..4] != stage.to_le_bytes()
    {
        b[0..4].copy_from_slice(&stage.to_le_bytes());
        sync_vars::queue(world, e, 0, recycler_layout);
    }
    recycler_refresh(world, e);
}

/// port: Recycler.Server_RefreshPowergridState — `Reserved11` = usable: its type's (sync var 1;
/// Yellow outside a safe zone is Green) `requiredPowergridStageToUse` reached.
#[crate::probe::hit]
pub fn recycler_refresh(world: &mut World, e: Entity) {
    let need = super::grid::recycler_config(world, super::recycler_port::get_recycler_type(world, e)).map_or(0, |c| c.required_stage);
    let usable = need <= 0 || super::recycler_config::effective_stage(world, e) >= need;
    let old = ctx::flags(world, e);
    if !ctx::set_local(world, e, RESERVED11, usable) {
        return;
    }
    if super::recycler_port::on_flags_changed(old, ctx::flags(world, e)) {
        super::recycler::stop_recycling(world, e);
    }
    let f = ctx::flags(world, e);
    crate::guns::broadcast::send_flags(world, e, f);
}

/// port: Recycler.PostServerLoad's refresh, for the restored recyclers.
#[crate::probe::hit]
pub fn post_server_load(world: &mut World) {
    let mut q = world.query::<(Entity, &Networkable)>();
    let mut rs: Vec<(u64, Entity)> = q.iter(world).map(|(e, n)| (n.id.0, e)).collect();
    rs.sort_unstable();
    for (_, e) in rs {
        if ctx::is(world, e, "Recycler") {
            recycler_refresh(world, e);
        }
    }
}

use crate::probe::{V, inventory};

inventory::submit! {
    crate::watch::Static {
        path: "PowergridManager.hasCachedPowerPlantPosition",
        read: |w| V::Bool(w.get_resource::<IoState>().is_some_and(|s| s.power_plant.is_some())),
        set: Some(|w, v| {
            let b = v.as_bool().ok_or_else(|| format!("not a bool: {v}"))?;
            let mut s = w.get_resource_or_init::<IoState>();
            s.power_plant = b.then(|| s.power_plant.unwrap_or([0.0; 3]));
            Ok(())
        }),
    }
}

inventory::submit! {
    crate::watch::Static {
        path: "PowergridManager.powerPlantPosition",
        read: |w| V::Floats(w.get_resource::<IoState>().and_then(|s| s.power_plant).unwrap_or([0.0; 3]).to_vec()),
        // vanilla holds the position uncached too (zero until cached): ours keeps only the cached one
        set: Some(|w, v| {
            let p: Vec<f32> = v.as_array().into_iter().flatten().filter_map(rsf_vectors::format::f32_of).collect();
            let [x, y, z] = p[..] else { return Err(format!("not a vec3: {v}")) };
            let mut s = w.get_resource_or_init::<IoState>();
            if let Some(at) = s.power_plant.as_mut() {
                *at = [x, y, z];
            }
            Ok(())
        }),
    }
}
