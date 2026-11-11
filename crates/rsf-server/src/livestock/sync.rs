//! `LivestockAnimal`'s sync vars (weaver ids 0–6: IsMale, PregnantPartner, AnimalName,
//! LeadingPlayer, HomeTc, Genes, PregnantPartnerGenes), in the auto-saved bytes
//! (`entity::sync_vars`).

use std::ops::Range;

use bevy_ecs::prelude::*;

use crate::entity::sync_vars;

pub const LEADING_PLAYER: u8 = 3;

/// The auto-saved vars the server reads.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SyncVars {
    pub is_male: bool,
    pub leading: u64,
    pub home_tc: u64,
    pub genes: i32,
}

/// Each var's byte range (`SyncVarNetWrite`: bool 1, EntityRef 8, string u32 length + UTF-8,
/// int 4); `None` when the bytes run short.
fn ranges(b: &[u8]) -> Option<[Range<usize>; 7]> {
    let name = u32::from_le_bytes(b.get(9..13)?.try_into().ok()?) as usize;
    let lens = [1, 8, 4 + name, 8, 8, 4, 4];
    let mut out: [Range<usize>; 7] = Default::default();
    let mut at = 0;
    for (r, n) in out.iter_mut().zip(lens) {
        *r = at..at + n;
        at += n;
    }
    (b.len() >= at).then_some(out)
}

fn layout(b: &[u8]) -> Option<Vec<Range<usize>>> {
    ranges(b).map(Vec::from)
}

fn u64_at(b: &[u8], r: &Range<usize>) -> u64 {
    b.get(r.start..r.start + 8).and_then(|s| s.try_into().ok()).map_or(0, u64::from_le_bytes)
}

/// `NetRead` of the auto-saved vars; `None` when the bytes run short.
pub fn sync_vars(b: &[u8]) -> Option<SyncVars> {
    let r = ranges(b)?;
    let genes = b.get(r[5].clone()).and_then(|s| s.try_into().ok()).map_or(0, i32::from_le_bytes);
    Some(SyncVars { is_male: b[0] != 0, leading: u64_at(b, &r[3]), home_tc: u64_at(b, &r[4]), genes })
}

pub fn of(world: &World, e: Entity) -> SyncVars {
    sync_vars::bytes(world, e).and_then(sync_vars).unwrap_or_default()
}

/// port: LivestockAnimal.LeadingPlayer's setter — a changed value queues the var.
#[crate::probe::hit]
pub fn set_leading(world: &mut World, e: Entity, uid: u64) {
    if write_leading(world, e, uid) {
        sync_vars::queue(world, e, LEADING_PLAYER, layout);
    }
}

/// `LeadingPlayer` written into the bytes; `true` when it changed.
pub fn write_leading(world: &mut World, e: Entity, uid: u64) -> bool {
    let Some(b) = sync_vars::bytes_mut(world, e) else { return false };
    let Some(range) = ranges(b).map(|r| r[LEADING_PLAYER as usize].clone()) else { return false };
    if u64_at(b, &range) == uid {
        return false;
    }
    b[range].copy_from_slice(&uid.to_le_bytes());
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
    }

    #[test]
    fn a_calfs_sync_vars_give_its_genes() {
        // hunt-10 s7 calfmale 33309's syncVars ("Sherman").
        let b = hex("01000000000000000007000000536865726d616e0000000000000000000000000000000059d61a0400000000");
        let v = sync_vars(&b).unwrap();
        assert_eq!(v, SyncVars { is_male: true, leading: 0, home_tc: 0, genes: 0x041A_D659 });
        assert_eq!(ranges(&b).unwrap()[LEADING_PLAYER as usize], 20..28);
    }
}
