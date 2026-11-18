//! IndustrialCrafter's IO side: Power In (input 1) sets Reserved8 and its energy, Toggle (2),
//! Turn On (4) and Turn Off (5) switch it; while On, `CheckCraft` repeats (the host queues the
//! crafter's `RunJob`). Inventory, crafting and `CompleteCraft` are the host's.

use crate::graph::{BUSY, Io, ON, RESERVED8, Send};
use crate::trace::{flag, int, traced};

/// Host request: `IndustrialEntity.Queue.Add(this)`.
pub const CHECK_CRAFT: &str = "IndustrialCrafter.CheckCraft";
/// Invoke and host request: the craft in progress completes.
pub const COMPLETE_CRAFT: &str = "IndustrialCrafter.CompleteCraft";
pub const UNBUSY: &str = "IndustrialCrafter.Unbusy";
/// `BaseEntity.Flags.Reserved3`: no output slot takes the craft.
pub const FULL_OUTPUT: i32 = 0x200;
/// `ConVar.Server.industrialCrafterFrequency`.
pub const FREQUENCY: f32 = 5.0;

/// port: IndustrialCrafter.IOStateChanged
pub fn io_state_changed(io: &mut Io, id: u64, amount: i32, slot: i32) {
    traced(io, "IndustrialCrafter.IOStateChanged", Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |io| {
        crate::base::io_state_changed(io, id, amount, slot);
        if slot == 1 {
            let powered = amount >= io.n(id).consumption() && amount > 0;
            io.flags_scope(id, Some(Send::Update), |io| io.m(id).set(RESERVED8, powered));
            let n = io.m(id);
            n.current_energy = amount;
            n.ensure_outputs_updated = true;
            crate::base::mark_dirty(io, id);
        }
        let (on, powered) = (io.n(id).is_on(), io.n(id).has(RESERVED8));
        match slot {
            1 if amount <= 0 && on => set_switch(io, id, false),
            2 if on && amount == 0 => set_switch(io, id, false),
            2 if !on && amount > 0 && powered => set_switch(io, id, true),
            4 if amount > 0 && powered => set_switch(io, id, true),
            5 if amount > 0 && powered => set_switch(io, id, false),
            _ => {}
        }
    })
}

/// port: IndustrialCrafter.SetSwitch — also the SvSwitch RPC's body (`!IsOn()`).
pub fn set_switch(io: &mut Io, id: u64, on: bool) {
    traced(io, "IndustrialCrafter.SetSwitch", Some(id), || vec![("wantsOn", flag(on))], |io| {
        if on == io.n(id).is_on() {
            return;
        }
        io.flags_scope(id, None, |io| {
            let n = io.m(id);
            n.set(ON, on);
            n.set(BUSY, true);
            if !on {
                n.set(FULL_OUTPUT, false);
            }
        });
        io.invoke_in(id, UNBUSY, 0.5);
        io.send(id, Send::Immediate);
        crate::base::mark_dirty(io, id);
    })
}

/// port: IndustrialCrafter.Unbusy
pub fn unbusy(io: &mut Io, id: u64) {
    io.set_flag(id, BUSY, false);
}

/// port: IndustrialCrafter.OnFlagsChanged — On starts the repeating `CheckCraft`, off stops it.
pub fn on_flags_changed(io: &mut Io, id: u64, old: i32) {
    let on = io.n(id).is_on();
    if (old & ON != 0) == on {
        return;
    }
    if on && FREQUENCY > 0.0 {
        io.invoke_randomized(id, CHECK_CRAFT, FREQUENCY, FREQUENCY, FREQUENCY * 0.5);
    } else {
        io.cancel_invoke(id, CHECK_CRAFT);
    }
}

/// port: IndustrialCrafter.ShouldDrainBattery
pub fn should_drain(io: &Io, id: u64) -> bool {
    io.n(id).is_on()
}
