//! IndustrialConveyor's transfers: `RunConveyor` (the industrial queue, from `ScheduleMove` every
//! 5 ± 2.5 s while On) moves items from the storages upstream of its industrial input to those
//! downstream of its output. Strict mode (wall-time budgets) is not modelled: every transfer
//! completes in one run, as RSF_DETERMINISM's queue. Filters: `conveyor_filter`; RPCs, save and
//! load: `conveyor_rpc`.

use bevy_ecs::prelude::*;
use rsf_io::industrial::ContainerIo;
use rsf_proto::Message;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{IndustrialConveyorTransfer as Transfer, IndustrialConveyorTransferItemTransfer as ItemTransfer};

use super::conveyor_filter::{self as filter, AND, ANY, Buffers, ItemFilter, Lookups, NOT};
use super::conveyor_move::{self as mv, Mover};
use super::storage::{self, Storage};
use crate::io::with_io;
use crate::loot::LootInventory;
use crate::truth::ItemDefinitions;

/// `MaxStackSizePerMove` (industrialconveyor.deployed).
const MAX_STACK_SIZE_PER_MOVE: i32 = 60;
/// `ConVar.Server.industrialAllowQuickMove`.
const ALLOW_QUICK_MOVE: bool = true;
/// `ScreenUpdateRange`: `ReceiveItemTransferDetails` goes to connections this close.
const SCREEN_UPDATE_RANGE: f32 = 30.0;

/// The conveyor's host state.
#[derive(Component, Debug, Clone)]
pub struct Conveyor {
    pub filters: Vec<ItemFilter>,
    pub mode: i32,
    pub buffers: Buffers,
    pub last_filter_state: Option<bool>,
    pub filters_need_parsing: bool,
    lookups: Lookups,
    inputs: Vec<ContainerIo>,
    outputs: Vec<ContainerIo>,
}

impl Default for Conveyor {
    fn default() -> Self {
        Self { filters: Vec::new(), mode: ANY, buffers: Vec::new(), last_filter_state: None, filters_need_parsing: true, lookups: Lookups::default(), inputs: Vec::new(), outputs: Vec::new() }
    }
}

/// The SetSwitch side the host keeps: `activeBuffers.Clear()`, off also `lastFilterState = null`.
pub fn switched(world: &mut World, e: Entity, on: bool) {
    let mut ent = world.entity_mut(e);
    let mut c = ent.entry::<Conveyor>().or_default();
    let mut c = c.get_mut();
    c.buffers.clear();
    if !on {
        c.last_filter_state = None;
    }
}

fn update_filter_passthroughs(world: &mut World, e: Entity, id: u64, has_items: bool) {
    if let Some(mut c) = world.get_mut::<Conveyor>(e) {
        c.last_filter_state = Some(has_items);
    }
    with_io(world, |io| rsf_io::conveyor::update_filter_passthroughs(io, id, has_items));
}

fn refresh_input_outputs(world: &mut World, e: Entity, id: u64) {
    let (mut ins, mut outs) = (Vec::new(), Vec::new());
    if let Some(s) = world.get_resource::<crate::io::IoState>() {
        rsf_io::industrial::find_container_source(&s.io, id, &mut ins, 32, true, &mut Vec::new(), -1, 0);
        rsf_io::industrial::find_container_source(&s.io, id, &mut outs, 32, false, &mut Vec::new(), -1, MAX_STACK_SIZE_PER_MOVE);
    }
    if let Some(mut c) = world.get_mut::<Conveyor>(e) {
        c.inputs = ins;
        c.outputs = outs;
    }
}

/// One `filterPassList` entry: the item, its `item2ContainerLookup` input, its filter.
struct Pass {
    uid: u64,
    input: usize,
    filter: ItemFilter,
}

fn resolve(world: &World, list: &[ContainerIo]) -> Vec<(Option<Storage>, i32)> {
    list.iter().map(|c| (storage::of(world, c.storage), c.slot_index)).collect()
}

/// port: IndustrialConveyor.RunConveyor
#[crate::probe::hit]
pub fn run_conveyor(world: &mut World, e: Entity, id: u64) {
    if rsf_io::conveyor::FREQUENCY <= 0.0 {
        return;
    }
    world.entity_mut(e).entry::<Conveyor>().or_default();
    if with_io(world, |io| rsf_io::conveyor::take_refresh(io, id)) {
        refresh_input_outputs(world, e, id);
    }
    let Some(mut c) = world.get::<Conveyor>(e).cloned() else { return };
    if c.filters_need_parsing {
        c.lookups = filter::parse(&c.filters);
        c.filters_need_parsing = false;
    }
    let inputs = resolve(world, &c.inputs);
    let outputs = resolve(world, &c.outputs);
    let mut has_items = {
        let defs = world.resource::<ItemDefinitions>();
        filter::check_if_any_input_passes_filters(defs, &c.filters, c.mode, &mut c.buffers, &filter::inputs(world, &inputs))
    };
    world.entity_mut(e).insert(c.clone());
    if !has_items {
        if c.last_filter_state.is_none_or(|l| l != has_items) {
            update_filter_passthroughs(world, e, id, has_items);
        }
        return;
    }
    let passes = filter_pass_list(world, &c, &inputs);
    if passes.is_empty() {
        return;
    }
    let mut run = Run { transfer: Transfer::default(), limited: false, used_up: false };
    for (out, slot) in outputs.iter() {
        let Some((out, dst)) = out.as_ref().and_then(|s| Some((*s, s.container?))) else { continue };
        for p in &passes {
            transfer_one(world, &mut c, &mut run, &inputs, (&out, *slot, dst), outputs.len() as i32, p);
        }
    }
    world.entity_mut(e).insert(c.clone());
    if run.transfer.item_transfers.is_empty() && run.limited {
        has_items = false;
    }
    if c.last_filter_state.is_none_or(|l| l != has_items) {
        update_filter_passthroughs(world, e, id, has_items);
    }
    if run.used_up {
        crate::item::removes::do_removes(world);
    }
    if !run.transfer.item_transfers.is_empty() {
        send_transfer(world, e, &run.transfer);
    }
}

/// `filterPassList` / `item2ContainerLookup`: each item once, from the first input listing it.
fn filter_pass_list(world: &World, c: &Conveyor, inputs: &[(Option<Storage>, i32)]) -> Vec<Pass> {
    let defs = world.resource::<ItemDefinitions>();
    let mut out: Vec<Pass> = Vec::new();
    for (k, (s, slot)) in inputs.iter().enumerate() {
        let Some(s) = s else { continue };
        let Some(inv) = s.container.and_then(|e| world.get::<LootInventory>(e)) else { continue };
        let (lo, hi) = storage::output_slot_range(world, s, *slot);
        for item in &inv.0.items {
            if out.iter().any(|p| p.uid == item.uid) {
                continue;
            }
            let mut pass = (lo..=hi).contains(&item.position);
            let mut f = None;
            if !c.filters.is_empty() && pass {
                f = filter::filter_has_item(&c.lookups, defs, item);
                pass = match c.mode {
                    ANY | AND => f.is_some(),
                    NOT => f.is_none(),
                    _ => pass,
                };
            }
            if pass {
                out.push(Pass { uid: item.uid, input: k, filter: f.map(|f| f.0).unwrap_or_default() });
            }
        }
    }
    out
}

struct Run {
    transfer: Transfer,
    /// A filter's MaxAmountInOutput stopped a move (`flag`).
    limited: bool,
    /// An item was used up by a quick move (`flag2`): `DoRemoves` after.
    used_up: bool,
}

/// One `filterPass` against one output: the body of RunConveyor's inner loop.
fn transfer_one(world: &mut World, c: &mut Conveyor, run: &mut Run, inputs: &[(Option<Storage>, i32)], (out, out_slot, dst): (&Storage, i32, Entity), count: i32, p: &Pass) {
    let Some(src_s) = inputs[p.input].0 else { return };
    let Some(src) = src_s.container else { return };
    let listed = |w: &World, at: Entity| w.get::<LootInventory>(at).and_then(|i| i.0.find(p.uid).map(|k| i.0.items[k].clone()));
    if listed(world, dst).is_some() {
        return;
    }
    let range = storage::input_slot_range(world, out, out_slot);
    let Some(key) = listed(world, src) else { return };
    let in_range = storage::output_slot_range(world, &src_s, inputs[p.input].1);
    let Some((n, found)) = amount_to_move(world, c, run, (src, dst), &key, (in_range, range), count, &p.filter) else { return };
    let (moved, amount, split) = attempt_move(world, run, (src, dst), &key, found, n, range);
    filter::deduct_buffer_remaining(&mut c.buffers, &p.filter, amount);
    if let Some(part) = split.filter(|_| !moved)
        && let Some(mut inv) = world.get_mut::<LootInventory>(src)
        && let Some(k) = inv.0.find(key.uid)
    {
        inv.0.items[k].amount += part.amount;
        inv.0.dirty = true;
    }
    if moved {
        add_transfer(&mut run.transfer, key.itemid, amount, src_s.net_id, out.net_id);
    }
}

/// `num4` (the amount to move) and QuickIndustrialPreCheck's slot, `None` to skip the item.
#[allow(clippy::too_many_arguments)]
fn amount_to_move(world: &World, c: &Conveyor, run: &mut Run, (src, dst): (Entity, Entity), key: &crate::item::Item, (in_range, range): ((i32, i32), (i32, i32)), count: i32, f: &ItemFilter) -> Option<(i32, i32)> {
    let defs = world.resource::<ItemDefinitions>();
    let (d, s) = (&world.get::<LootInventory>(dst)?.0, &world.get::<LootInventory>(src)?.0);
    let has_space = !d.is_full();
    if !has_space && (key.stackable == 1 || !mv::has_any_with_space(d, key.itemid)) {
        return None;
    }
    let by_count = c.mode == AND || c.mode == ANY;
    if by_count && f.target_item.is_some() && f.max_amount_in_output > 0 && mv::total_item_amount(defs, d, key, range) >= f.max_amount_in_output {
        run.limited = true;
        return None;
    }
    let mut n = (MAX_STACK_SIZE_PER_MOVE.min(key.stackable) as f32 / count as f32) as i32;
    if by_count && f.min_amount_in_input > 0 {
        if f.target_item.is_some() && filter::filter_match_item(f, key) {
            n = n.min(mv::total_item_amount(defs, s, key, in_range) - f.min_amount_in_input);
        } else if let Some(cat) = f.target_category {
            // vanilla counts the input container over the output's input range
            n = n.min(mv::total_category_amount(defs, s, cat, range) - f.min_amount_in_input);
        }
        if n <= 0 {
            return None;
        }
    }
    if key.amount == 1 || (n <= 0 && key.amount > 0) {
        n = 1;
    }
    if by_count && f.buffer_amount > 0 {
        n = n.min(filter::buffer_remaining(&c.buffers, f));
    }
    if by_count && f.max_amount_in_output > 0 {
        if f.target_item.is_some() && filter::filter_match_item(f, key) {
            n = n.min(f.max_amount_in_output - mv::total_item_amount(defs, d, key, range));
        } else if let Some(cat) = f.target_category {
            n = n.min(f.max_amount_in_output - mv::total_category_amount(defs, d, cat, range));
        }
        if n <= 0 {
            run.limited = true;
        }
    }
    n = n.min(key.amount);
    if n <= 0 {
        return None;
    }
    Some((n, mv::quick_industrial_pre_check(world, dst, d, key, range)?))
}

/// The quick move onto `found`'s stack, else a split of `n` (when the stack is bigger) moved into
/// the first slot of `range` that is free or holds a non-full stack of it. `(moved, amount2,
/// the split part)`.
fn attempt_move(world: &mut World, run: &mut Run, (src, dst): (Entity, Entity), key: &crate::item::Item, found: i32, n: i32, (lo, hi): (i32, i32)) -> (bool, i32, Option<crate::item::Item>) {
    let target = world.get::<LootInventory>(dst).and_then(|d| d.0.slot(found).map(|k| (k, d.0.items[k].clone(), d.0.max_stackable(&d.0.items[k]))));
    if let Some((k, item3, max)) = target.filter(|_| ALLOW_QUICK_MOVE && found >= 0)
        && !mv::is_removed(world, dst, item3.uid)
        && item3.itemid == key.itemid
        && item3.uid != key.uid
        && item3.can_stack(world.resource::<ItemDefinitions>(), max, key)
    {
        let n6 = n.min(item3.stackable - item3.amount);
        if let Some(mut d) = world.get_mut::<LootInventory>(dst) {
            d.0.items[k].amount += n6;
            d.0.dirty = true;
        }
        let used_up = world.get_mut::<LootInventory>(src).is_some_and(|mut s| {
            s.0.dirty = true;
            s.0.find(key.uid).is_some_and(|j| crate::item::take::use_item(&mut s.0.items[j], n6))
        });
        if used_up {
            crate::item::removes::queue_loot(world, src, key.uid);
            run.used_up = true;
        }
        return (true, n6, None);
    }
    let mut part = (key.amount > n).then(|| mv::split(world, &mut Mover::Listed(src, key.uid), n)).flatten();
    let amount = part.as_ref().map_or(key.amount, |p| p.amount);
    let mut moved = false;
    for j in lo..=hi {
        let blocked = world.get::<LootInventory>(dst).and_then(|d| d.0.slot(j).map(|k| &d.0.items[k])).is_some_and(|i5| i5.itemid != key.itemid || mv::condition(i5) != mv::condition(key) || i5.amount >= i5.stackable);
        if blocked {
            continue;
        }
        let m = if part.is_some() { Mover::Loose(&mut part) } else { Mover::Listed(src, key.uid) };
        if mv::move_to_slot(world, m, dst, j) {
            moved = true;
            break;
        }
    }
    (moved, amount, part)
}

/// port: IndustrialConveyor.RunConveyor's AddTransfer
#[crate::probe::hit]
fn add_transfer(t: &mut Transfer, itemid: i32, amount: i32, from: u64, to: u64) {
    if !t.input_entities.contains(&NetworkableId(from)) {
        t.input_entities.push(NetworkableId(from));
    }
    if !t.output_entities.contains(&NetworkableId(to)) {
        t.output_entities.push(NetworkableId(to));
    }
    match t.item_transfers.iter_mut().find(|x| x.item_id == itemid) {
        Some(x) => x.amount += amount,
        None => t.item_transfers.push(ItemTransfer { item_id: itemid, amount }),
    }
}

/// `ClientRPC(RpcTarget.Players("ReceiveItemTransferDetails", GetCloseConnections(pos, 30)))`.
fn send_transfer(world: &mut World, e: Entity, t: &Transfer) {
    let (at, _) = crate::entity::bounds::world_frame(world, e);
    let bytes = t.to_bytes().unwrap_or_default();
    for p in crate::entity::network::subscribers_in_order(world) {
        let (q, _) = crate::entity::bounds::world_frame(world, p);
        if ((q.x - at.x).powi(2) + (q.y - at.y).powi(2) + (q.z - at.z).powi(2)).sqrt() <= SCREEN_UPDATE_RANGE {
            crate::deployable::ctx::rpc_player(world, e, p, "ReceiveItemTransferDetails", crate::deployable::ctx::Args::new().bytes(&bytes));
        }
    }
}
