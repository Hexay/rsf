//! RunConveyor's multi-frame transfer and its transfer message. In strict mode (a run over
//! `industrialFrameBudgetMs * 3` of wall time) vanilla stops a run after a filter pass, or after an
//! output, and the next run resumes there. The stop is wall-clock: replays pin it (`rsf.pins`
//! `conveyor_frames`, tools/replay probe_conveyor.rs); unpinned, every run completes.
//! Docs: docs/server/DEPLOYABLES.md § IO graph (IndustrialConveyor).

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use rsf_proto::Message;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{IndustrialConveyorTransfer as Transfer, IndustrialConveyorTransferItemTransfer as ItemTransfer};
use serde::Deserialize;

/// `ScreenUpdateRange`: `ReceiveItemTransferDetails` goes to connections this close.
const SCREEN_UPDATE_RANGE: f32 = 30.0;

/// `multiFrameTransferInProcess`, `multiFrameOutputIndex`, `multiFrameInputIndex`.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct MultiFrame {
    pub in_process: bool,
    pub output: i32,
    pub input: i32,
}

#[derive(Deserialize, Debug, Clone, Default)]
pub struct ConveyorPins {
    /// Vanilla conveyor net id (string keys: see `gather::pins::Full`) → `[run, output, input]`:
    /// the run (1-based, counted from the pins' clock start) stopped there; input 0 = after the
    /// whole output. Keyed by ordinal, not time: the window's probe times and ours' pins' clock
    /// sat 7.3 s apart in repro-io29 r3 while the runs paired one to one.
    #[serde(default)]
    conveyor_frames: HashMap<String, Vec<[u32; 3]>>,
}

/// The stops pinned for `id`'s `run`th run, as `(output, input)`; empty unpinned.
pub fn pinned_stops(world: &World, id: u64, run: u32) -> Vec<(i32, i32)> {
    let Some(pins) = world.get_resource::<crate::gather::pins::SpawnPins>() else { return Vec::new() };
    let Some(runs) = pins.conveyors.conveyor_frames.get(&id.to_string()) else { return Vec::new() };
    runs.iter().filter(|r| run > 0 && r[0] == run).map(|r| (r[1] as i32, r[2] as i32)).collect()
}

/// RunConveyor's probe record, with the multi-frame fields at entry (vanilla's watch).
pub fn probe_entry(world: &World, e: Entity, id: u64) -> Option<crate::probe::Call> {
    crate::probe::call(world, "IndustrialConveyor.RunConveyor", |w| {
        let f = w.get::<super::conveyor::Conveyor>(e).map(|c| c.frame).unwrap_or_default();
        crate::probe::Site {
            ent: Some(id),
            user: None,
            v: vec![
                ("this.multiFrameTransferInProcess", f.in_process.into()),
                ("this.multiFrameOutputIndex", f.output.into()),
                ("this.multiFrameInputIndex", f.input.into()),
            ],
        }
    })
}

/// port: IndustrialConveyor.RunConveyor's AddTransfer
#[crate::probe::hit]
pub fn add_transfer(t: &mut Transfer, itemid: i32, amount: i32, from: u64, to: u64) {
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
pub fn send_transfer(world: &mut World, e: Entity, t: &Transfer) {
    let (at, _) = crate::entity::bounds::world_frame(world, e);
    let bytes = t.to_bytes().unwrap_or_default();
    for p in crate::entity::network::subscribers_in_order(world) {
        let (q, _) = crate::entity::bounds::world_frame(world, p);
        if ((q.x - at.x).powi(2) + (q.y - at.y).powi(2) + (q.z - at.z).powi(2)).sqrt() <= SCREEN_UPDATE_RANGE {
            crate::deployable::ctx::rpc_player(world, e, p, "ReceiveItemTransferDetails", crate::deployable::ctx::Args::new().bytes(&bytes));
        }
    }
}
