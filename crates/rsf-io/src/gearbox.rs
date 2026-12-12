//! ItemRestrictedWheelSwitch (the water treatment GearBox): an ItemBasedFlowRestrictor a player
//! turns while it is powered, pushing `powerOutput` per second into its outputs' `IOInput` until
//! `maxPowerOutputThreshold`, which bleeds back once it stops. Host parts: the rotator check
//! (`kinetic::ROTATE_CHECK`), using up the gears ([`DESTROY_ITEM`]), the sync var sends.

use crate::graph::{Io, RESERVED1, RESERVED8, Send};
use crate::kind::Kind;
use crate::trace::{float, traced};

/// `Flag_BeingRotated` (Reserved10).
pub const BEING_ROTATED: i32 = 0x40000;
pub const DECAY_MAX_POWER_OUTPUT: &str = "DecayMaxPowerOutput";
/// `ItemBasedFlowRestrictor.TickDestroyPassthroughItem` (InvokeRepeating 1, 1 from ServerInit).
pub const TICK_DESTROY: &str = "TickDestroyPassthroughItem";
/// Host: `inventory.TryGetItemAtSlot(0).UseItem()` (its IO side is [`tick_destroy_passthrough_item`]'s).
pub const DESTROY_ITEM: &str = "ItemBasedFlowRestrictor.TickDestroyPassthroughItem";
const PROGRESS_TICK_RATE: f32 = 0.1;

#[derive(Debug, Clone, PartialEq)]
pub struct GearBox {
    pub rotate_speed: f32,
    pub power_output: f32,
    pub max_power_output_threshold: f32,
    pub max_power_decay_per_sec: f32,
    pub destroy_every: i32,
    pub last_destroyed_item_timer: i32,
    pub rotate_progress: f32,
    pub outputted_power: f32,
    /// `rotatorPlayer` (net id).
    pub rotator: Option<u64>,
    /// Sync vars queued (`QueueSyncVar`), bit = weaver id (1 rotateProgress, 2 outputtedPower).
    pub synced: u8,
    /// `PassthroughItemId` as far as the gears' use goes (the host's inventory sets it otherwise).
    pub passthrough_item_id: i32,
}

impl Default for GearBox {
    fn default() -> Self {
        Self {
            rotate_speed: 0.1,
            power_output: 1.0,
            max_power_output_threshold: -1.0,
            max_power_decay_per_sec: 0.5,
            destroy_every: 0,
            last_destroyed_item_timer: 0,
            rotate_progress: 0.0,
            outputted_power: 0.0,
            rotator: None,
            synced: 0,
            passthrough_item_id: 0,
        }
    }
}

impl GearBox {
    fn set_rotate_progress(&mut self, v: f32) {
        if self.rotate_progress.to_bits() != v.to_bits() {
            self.rotate_progress = v;
            self.synced |= 2;
        }
    }

    fn set_outputted_power(&mut self, v: f32) {
        if self.outputted_power.to_bits() != v.to_bits() {
            self.outputted_power = v;
            self.synced |= 4;
        }
    }
}

pub fn g(io: &mut Io, id: u64) -> &mut GearBox {
    match &mut io.m(id).kind {
        Kind::FlowRestrictor { gear: Some(g), .. } => g,
        k => panic!("{id} is not an ItemRestrictedWheelSwitch: {k:?}"),
    }
}

/// port: ItemRestrictedWheelSwitch.ConsumptionAmount
pub fn consumption(gear: &GearBox, flags: i32) -> i32 {
    crate::trace::mark("ItemRestrictedWheelSwitch.ConsumptionAmount");
    if flags & BEING_ROTATED == 0 { 0 } else { rsf_unity::mathf::ceil_to_int(gear.power_output) }
}

/// port: ItemRestrictedWheelSwitch.BeginRotate — powered and not already turning.
pub fn begin_rotate(io: &mut Io, id: u64, player: u64) {
    traced(io, "ItemRestrictedWheelSwitch.BeginRotate", Some(id), Vec::new, |io| {
        if io.n(id).has(BEING_ROTATED) || !io.n(id).has(RESERVED8) {
            return;
        }
        io.flags_scope(id, Some(Send::Update), |io| io.m(id).set(BEING_ROTATED, true));
        g(io, id).rotator = Some(player);
        io.invoke_repeating(id, crate::kinetic::ROTATE_PROGRESS, 0.0, PROGRESS_TICK_RATE);
        io.cancel_invoke(id, DECAY_MAX_POWER_OUTPUT);
        io.send(id, Send::Update);
    })
}

/// `IOInput(this, ioType, amount, slot)` into connected output `i`; `None` when unconnected.
fn input_output(io: &mut Io, id: u64, i: usize, amount: f32) -> Option<f32> {
    let s = &io.n(id).outputs[i];
    let (Some(to), slot) = (s.connected, s.connected_to_slot) else { return None };
    let ty = io.n(id).io_type as i32;
    Some(crate::kinetic::io_input(io, to, ty, amount, slot))
}

/// port: ItemRestrictedWheelSwitch.CancelPlayerRotation (CancelRotate, ResetIOState) — zero into
/// the outputs; the output cap starts bleeding 10 s later.
pub fn cancel_player_rotation(io: &mut Io, id: u64) {
    traced(io, "ItemRestrictedWheelSwitch.CancelPlayerRotation", Some(id), Vec::new, |io| {
        io.cancel_invoke(id, crate::kinetic::ROTATE_PROGRESS);
        for i in 0..io.n(id).outputs.len() {
            input_output(io, id, i, 0.0);
        }
        let gb = g(io, id);
        gb.rotator = None;
        if gb.max_power_output_threshold > 0.0 && gb.outputted_power > 0.0 {
            io.invoke_repeating(id, DECAY_MAX_POWER_OUTPUT, 10.0, 1.0);
        }
        io.flags_scope(id, Some(Send::Update), |io| io.m(id).set(BEING_ROTATED, false));
        io.send(id, Send::Update);
    })
}

/// port: ItemRestrictedWheelSwitch.RotateProgress — past the host's rotator test; unpowered or
/// without the gears it stops. A tick of energy into the outputs; all taken → the gears turn.
pub fn rotate_progress(io: &mut Io, id: u64) {
    traced(io, "ItemRestrictedWheelSwitch.RotateProgress", Some(id), Vec::new, |io| {
        if !io.n(id).has(RESERVED8) || !io.n(id).has(RESERVED1) {
            return cancel_player_rotation(io, id);
        }
        let mut num = g(io, id).power_output * PROGRESS_TICK_RATE;
        let cap = g(io, id).max_power_output_threshold;
        for i in 0..io.n(id).outputs.len() {
            let before = num;
            let Some(left) = input_output(io, id, i, num) else { continue };
            num = left;
            if cap > 0.0 {
                let gb = g(io, id);
                let v = gb.outputted_power + (before - num);
                gb.set_outputted_power(v);
            }
        }
        if num == 0.0 {
            let v = g(io, id).rotate_progress + g(io, id).rotate_speed;
            set_rotate_progress(io, id, v);
        }
        if cap > 0.0 && g(io, id).outputted_power >= cap {
            cancel_player_rotation(io, id);
            g(io, id).set_outputted_power(cap);
        }
    })
}

/// port: ItemRestrictedWheelSwitch.SetRotateProgress
pub fn set_rotate_progress(io: &mut Io, id: u64, value: f32) {
    traced(io, "ItemRestrictedWheelSwitch.SetRotateProgress", Some(id), || vec![("newValue", float(value))], |io| {
        g(io, id).set_rotate_progress(value);
        io.send(id, Send::Update);
    })
}

/// port: ItemRestrictedWheelSwitch.DecayMaxPowerOutput
pub fn decay_max_power_output(io: &mut Io, id: u64) {
    traced(io, "ItemRestrictedWheelSwitch.DecayMaxPowerOutput", Some(id), Vec::new, |io| {
        let gb = g(io, id);
        let v = gb.outputted_power - gb.max_power_decay_per_sec;
        gb.set_outputted_power(v);
        if v <= 0.0 {
            gb.set_outputted_power(0.0);
            io.cancel_invoke(id, DECAY_MAX_POWER_OUTPUT);
        }
    })
}

/// port: ItemRestrictedWheelSwitch.ResetIOState — the restrictor's, then the rotation stops.
pub fn reset_io_state(io: &mut Io, id: u64) {
    traced(io, "ItemRestrictedWheelSwitch.ResetIOState", Some(id), Vec::new, |io| {
        crate::monument::restrictor_reset_io_state(io, id);
        cancel_player_rotation(io, id);
    })
}

/// port: ItemBasedFlowRestrictor.TickDestroyPassthroughItem — on, holding the gears and turning:
/// every `destroyPassthroughItemEveryXSeconds`th tick the host uses the item up ([`DESTROY_ITEM`]).
pub fn tick_destroy_passthrough_item(io: &mut Io, id: u64) {
    traced(io, "ItemBasedFlowRestrictor.TickDestroyPassthroughItem", Some(id), Vec::new, |io| {
        let n = io.n(id);
        if !n.has(crate::graph::ON) || !n.has(RESERVED1) || !n.has(BEING_ROTATED) {
            return;
        }
        let gb = g(io, id);
        if gb.destroy_every <= 0 {
            return;
        }
        gb.last_destroyed_item_timer += 1;
        if gb.last_destroyed_item_timer >= gb.destroy_every {
            gb.last_destroyed_item_timer = 0;
            io.host_invokes.push((id, DESTROY_ITEM));
            used_up(io, id);
        }
    })
}

/// `UseItem()` leaves slot 0 empty (`maxStackSize` 1), then `OnItemAddedOrRemoved(item, false)`:
/// `RefreshCurrentPassthroughItemId`, Reserved1 off, MarkDirty.
fn used_up(io: &mut Io, id: u64) {
    let gb = g(io, id);
    if gb.passthrough_item_id != 0 {
        gb.synced |= 1;
    }
    gb.passthrough_item_id = 0;
    crate::monument::restrictor_on_item_added_or_removed(io, id, false);
}

/// `ItemBasedFlowRestrictor.ServerInit`'s `InvokeRepeating(TickDestroyPassthroughItem, 1, 1)`,
/// after the decay's.
pub fn server_init(io: &mut Io, id: u64) {
    if let Kind::FlowRestrictor { gear: Some(gb), .. } = &io.n(id).kind
        && gb.destroy_every > 0
    {
        io.invoke_repeating(id, TICK_DESTROY, 1.0, 1.0);
    }
}
