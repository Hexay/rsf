//! IndustrialConveyor's filter RPCs, Save and Load.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, IndustrialConveyor as ProtoConveyor, IndustrialConveyorItemFilterList as FilterList};
use rsf_proto::{Limits, Message};

use super::conveyor::Conveyor;
use super::conveyor_filter::{ItemFilter, buffer_remaining};
use crate::deployable::ctx::{self, Args, ReadOr, Rpc};
use crate::entity::rpc_server::RpcError;
use crate::truth::ItemDefinitions;

/// `MAX_FILTER_SIZE`.
const MAX_FILTERS: usize = 30;

/// port: IndustrialConveyor.RPC_ChangeFilters — CanBuild; the mode, then up to 30 distinct filters
/// naming an item or a category (of the first 60 sent).
#[crate::probe::hit]
pub fn rpc_change_filters(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if !crate::privilege::lookup::can_build(world, rpc.player) {
        return Ok(());
    }
    let mut r = rpc.read();
    let mode = r.i32().or_kick(rpc)?;
    let list: FilterList = r.game_proto(Limits::rpc()).or_kick(rpc)?;
    let mut filters: Vec<ItemFilter> = Vec::new();
    {
        let defs = world.resource::<ItemDefinitions>();
        for p in list.filters.iter().take(60) {
            if filters.len() >= MAX_FILTERS {
                break;
            }
            let f = ItemFilter::from_proto(defs, p);
            if (f.target_item.is_some() || f.target_category.is_some()) && !filters.contains(&f) {
                filters.push(f);
            }
        }
    }
    let mut ent = world.entity_mut(rpc.target);
    let mut c = ent.entry::<Conveyor>().or_default();
    let mut c = c.get_mut();
    c.mode = mode;
    c.filters = filters;
    c.filters_need_parsing = true;
    ctx::update(world, rpc.target);
    Ok(())
}

/// port: IndustrialConveyor.Server_RequestUpToDateFilters — while On, `Client_ReceiveBufferInfo`
/// with each filter and its buffer's remaining amount.
#[crate::probe::hit]
pub fn request_up_to_date_filters(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if !ctx::has(world, rpc.target, crate::base::flags::ON) {
        return Ok(());
    }
    let list = world.get::<Conveyor>(rpc.target).map_or_else(FilterList::default, |c| FilterList {
        filters: c.filters.iter().map(|f| rsf_proto::generated::protobuf::IndustrialConveyorItemFilter { buffer_transfer_remaining: buffer_remaining(&c.buffers, f), ..f.to_proto() }).collect(),
    });
    ctx::rpc_player(world, rpc.target, rpc.player, "Client_ReceiveBufferInfo", Args::new().bytes(&list.to_bytes().unwrap_or_default()));
    Ok(())
}

/// port: IndustrialConveyor.Save — `industrialConveyor` while it has filters.
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, msg: &mut ProtoEntity) {
    let Some(c) = world.get::<Conveyor>(e).filter(|c| !c.filters.is_empty()) else { return };
    msg.industrial_conveyor = Some(Box::new(ProtoConveyor { filters: c.filters.iter().map(ItemFilter::to_proto).collect(), conveyor_mode: c.mode }));
}

/// port: IndustrialConveyor.Load — the saved filters (an item or a category) and
/// mode; inputs and outputs are found again at the next run.
/// port: IndustrialConveyor.PostServerLoad
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity, id: u64) {
    let record = world.get::<crate::persist::load::SavedRecord>(e);
    let on = record.and_then(|r| r.0.base_entity.as_ref()).is_some_and(|b| b.flags & rsf_io::graph::ON != 0);
    let saved = record.and_then(|r| r.0.industrial_conveyor.as_deref().cloned());
    let mut c = Conveyor::default();
    if let Some(p) = saved {
        let defs = world.resource::<ItemDefinitions>();
        c.mode = p.conveyor_mode;
        c.filters = p.filters.iter().map(|f| ItemFilter::from_proto(defs, f)).filter(|f| f.target_item.is_some() || f.target_category.is_some()).collect();
    }
    world.entity_mut(e).insert(c);
    super::super::with_io(world, |io| {
        if let rsf_io::kind::Kind::Conveyor(x) = &mut io.m(id).kind {
            x.refresh = true;
        }
        // a saved On restarts ScheduleMove (OnFlagsChanged); its phase is not saved
        if on {
            rsf_io::conveyor::on_flags_changed(io, id, 0);
        }
    });
}
