//! Splitter and ElectricalBranch.

use crate::base::{clamp, mark_dirty_force_update_outputs};
use crate::graph::Io;
use crate::kind::Kind;
use crate::trace::{flag, int, traced};
use crate::virt;

/// port: Splitter.GetPassthroughAmount — the remainder goes to the first live outputs.
pub fn splitter_get_passthrough_amount(io: &mut Io, id: u64, slot: i32) -> i32 {
    traced(io, "Splitter.GetPassthroughAmount", Some(id), || vec![("outputSlot", int(slot))], |io| {
        let live = |io: &Io, i: usize| io.connected(id, i, false).is_some();
        if slot < 0 || slot as usize >= io.n(id).outputs.len() || !live(io, slot as usize) {
            return 0;
        }
        let used = io.n(id).cached_outputs_used;
        let div = if used == 0 { 1 } else { used };
        let energy = virt::get_current_energy(io, id);
        let share = energy / div;
        let mut before = 0;
        for i in 0..io.n(id).outputs.len() {
            if !live(io, i) {
                continue;
            }
            if slot as usize == i {
                return if before < energy % div { share + 1 } else { share };
            }
            before += 1;
        }
        0
    })
}

/// port: Splitter.OnCircuitChanged
pub fn splitter_on_circuit_changed(io: &mut Io, id: u64, force: bool) {
    traced(io, "Splitter.OnCircuitChanged", Some(id), || vec![("forceUpdate", flag(force))], |io| mark_dirty_force_update_outputs(io, id))
}

/// port: ElectricalBranch.GetPassthroughAmount — output 1 takes `branchAmount`, output 0 the rest.
pub fn branch_get_passthrough_amount(io: &mut Io, id: u64, slot: i32) -> i32 {
    traced(io, "ElectricalBranch.GetPassthroughAmount", Some(id), || vec![("outputSlot", int(slot))], |io| {
        let amount = match io.n(id).kind {
            Kind::Branch { branch_amount } => branch_amount,
            _ => 0,
        };
        match slot {
            0 => {
                let e = virt::get_current_energy(io, id);
                let e2 = virt::get_current_energy(io, id);
                clamp(e - amount, 0, e2)
            }
            1 => {
                let e = virt::get_current_energy(io, id);
                e.min(amount)
            }
            _ => 0,
        }
    })
}

/// port: ElectricalBranch.SetBranchOffPower
pub fn branch_set_branch_off_power(io: &mut Io, id: u64, power: i32) {
    traced(io, "ElectricalBranch.SetBranchOffPower", Some(id), || vec![("power", int(power))], |io| {
        if let Kind::Branch { branch_amount } = &mut io.m(id).kind {
            *branch_amount = clamp(power, 1, 10_000_000);
        }
        mark_dirty_force_update_outputs(io, id);
        io.send(id, crate::graph::Send::Update);
    })
}
