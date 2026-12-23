//! IndustrialStorageAdaptor's host side: its sort settings (RPC, save/load), `RequestSort` from
//! its parent container's `OnInventoryDirty`, and `SortQueue` (`adaptor_sort` sorts).

use bevy_ecs::prelude::*;
use rsf_proto::Limits;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, SortSettings as ProtoSort, StorageAdaptor as ProtoAdaptor};

use super::super::with_io;
use crate::deployable::ctx::Rpc;
use crate::entity::rpc_server::RpcError;
use crate::item::ItemContainer;
use crate::loot::LootInventory;
use crate::loot::panel::Looting;
use crate::weapons::world_object::Parented;

/// `IndustrialStorageAdaptor.SortSettings`; `seen`/`ignore`: the parent's dirty mark already
/// answered / made by our own sort (`ignoreRequest`).
#[derive(Component, Debug, Clone, Default)]
pub struct Adaptor {
    pub settings: Option<ProtoSort>,
    seen: bool,
    ignore: bool,
}

/// `IndustrialStorageAdaptor.SortQueue` by net id.
#[derive(Resource, Debug, Default)]
pub struct SortQueue(std::collections::VecDeque<u64>);

fn cut(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

/// port: IndustrialStorageAdaptor.SortSettings.LoadFrom — `None`: `default(SortSettings)`.
#[crate::probe::hit]
pub fn load_from(p: Option<&ProtoSort>) -> Option<ProtoSort> {
    let p = p?;
    Some(ProtoSort {
        enabled: p.enabled,
        sort_mode: p.sort_mode,
        reverse: p.reverse,
        stack: p.stack,
        translate_language: Some(cut(p.translate_language.as_deref().unwrap_or(""), 5)),
        custom_list: p.custom_list.iter().take(64).map(|c| cut(c, 64)).collect(),
    })
}

/// The adaptor's parent entity (`cachedParent`).
pub fn parent(world: &World, e: Entity) -> Option<Entity> {
    world.get::<Parented>(e).map(|p| p.parent)
}

/// port: IndustrialStorageAdaptor.UpdatedStorageSettings — then `Container.MarkDirty()` and
/// `SendNetworkUpdate`.
#[crate::probe::hit]
pub fn updated_storage_settings(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let msg = rpc.read().game_proto::<ProtoSort>(Limits::rpc()).ok();
    let settings = load_from(msg.as_ref());
    world.entity_mut(rpc.target).entry::<Adaptor>().or_default().get_mut().settings = settings;
    if let Some(mut c) = parent(world, rpc.target).and_then(|p| world.get_mut::<LootInventory>(p)) {
        c.0.dirty = true;
    }
    world.entity_mut(rpc.target).insert(crate::entity::NetworkDirty);
    Ok(())
}

/// port: IndustrialStorageAdaptor.Save
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, msg: &mut ProtoEntity) {
    save_sorting(world, e, msg);
}

/// port: IndustrialStorageAdaptor.SaveSorting (every save) while sorting is enabled.
#[crate::probe::hit]
fn save_sorting(world: &World, e: Entity, msg: &mut ProtoEntity) {
    if let Some(s) = world.get::<Adaptor>(e).and_then(|a| a.settings.clone()).filter(|s| s.enabled) {
        msg.storage_adaptor = Some(Box::new(ProtoAdaptor { sorting_settings: Some(Box::new(s)) }));
    }
}

/// port: IndustrialStorageAdaptor.LoadSorting
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    let saved = world.get::<crate::persist::load::SavedRecord>(e).and_then(|r| r.0.storage_adaptor.as_ref()?.sorting_settings.as_deref().cloned());
    world.entity_mut(e).insert(Adaptor { settings: load_from(saved.as_ref()), ..Default::default() });
}

fn any_dirty(c: &ItemContainer) -> bool {
    c.dirty || c.unsent || c.items.iter().filter_map(|i| i.contents.as_deref()).any(any_dirty)
}

/// port: StorageContainer.OnInventoryDirty → `RequestSort` — a parent's dirty mark seen once per
/// frame (before `loot_tick`, which takes it for looters; unlooted, it is taken here).
#[crate::probe::hit]
pub fn poll_dirty(world: &mut World) {
    let adaptors: Vec<(u64, Entity)> = {
        let Some(s) = world.get_resource::<super::super::IoState>() else { return };
        s.io.nodes.of(|k| matches!(k, rsf_io::kind::Kind::StorageAdaptor { .. })).filter(|n| !n.destroyed).filter_map(|n| Some((n.id, *s.ents.get(&n.id)?))).collect()
    };
    for (id, e) in adaptors {
        let Some(p) = parent(world, e) else { continue };
        let dirty = world.get::<LootInventory>(p).is_some_and(|c| any_dirty(&c.0));
        let Some(mut a) = world.get_mut::<Adaptor>(e) else { continue };
        if !dirty {
            a.seen = false;
            continue;
        }
        let request = !std::mem::replace(&mut a.seen, true) && !std::mem::take(&mut a.ignore);
        if request {
            with_io(world, |io| rsf_io::adaptor::request_sort(io, id));
        }
        let looted = crate::entity::net_cached::with_query::<&Looting, (), _>(world, |q, w| q.iter(w).any(|l| l.source == Some(p)));
        if !looted {
            crate::entity::contents_dirty::apply(world, p);
            if let Some(mut c) = world.get_mut::<LootInventory>(p) {
                crate::loot::nested::take_dirty(&mut c.0);
            }
            if let Some(mut a) = world.get_mut::<Adaptor>(e) {
                a.seen = false;
            }
        }
    }
}

/// port: IndustrialStorageAdaptor.AddToQueue → `SortQueue.Add` (ObjectWorkQueue: once while queued).
#[crate::probe::hit]
pub fn add_to_queue(world: &mut World, id: u64) {
    let q = &mut world.get_resource_or_init::<SortQueue>().0;
    if !q.contains(&id) {
        q.push_back(id);
    }
}

/// port: SortingQueue.RunJob over the whole queue (ServerMgr after the pending trees; the budget
/// is wall time: all of it, as RSF_DETERMINISM runs it).
#[crate::probe::hit]
pub fn run_sort_queue(world: &mut World) {
    while let Some(id) = world.get_resource_mut::<SortQueue>().and_then(|mut q| q.0.pop_front()) {
        let Some(&e) = world.resource::<super::super::IoState>().ents.get(&id) else { continue };
        if super::adaptor_sort::apply_sorting(world, e).is_some()
            && let Some(mut a) = world.get_mut::<Adaptor>(e)
        {
            a.ignore = true;
        }
    }
}
