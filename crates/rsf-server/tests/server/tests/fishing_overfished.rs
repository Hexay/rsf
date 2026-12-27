//! Fishing one spot empty: the area it leaves, the warning, and the junk that is left.

use super::building_harness::commands;
use super::damage_fixture::player;
use super::fishing::{Angler, OVERFISHED_PREFAB, SKULL};
use super::harness::*;
use crate::conn::convars::ConsoleVars;
use crate::entity::{NetIndex, Networkable};
use crate::net::NetCommand;

const WARNING: &str =
    "gametip.showtoast_translated \"1\" \"overfished_warning\" \"This area is overfished, only junk remains.\" \"False\"";

impl Angler {
    /// With `fishing.successesuntiloverfished` at `n`.
    fn overfished_after(n: i32) -> Self {
        let mut a = Self::new();
        let json = format!(
            r#"[{{"fullName":"fishing.successesuntiloverfished","current":"{n}","type":"Int32","flags":["ServerAdmin"],"variable":true}}]"#
        );
        a.f.h.sim.world_mut().insert_resource(ConsoleVars::from_json(&json).unwrap());
        a
    }

    /// Catches count per 16 m cell, and the fixture's player stands on the corner of four.
    fn walk_to_mid_cell(&mut self) {
        self.f.a_pos.x += 8.0;
        let (at, me) = (self.f.a_pos, player(&self.f.h, 1));
        crate::entity::antihack::teleport(self.f.h.sim.world_mut(), me, at);
        self.hold(0);
        self.wait(10);
    }

    fn areas(&self) -> usize {
        let w = self.f.h.sim.world();
        let of = |e| w.get::<Networkable>(e).is_some_and(|n| n.prefab_id == OVERFISHED_PREFAB);
        w.resource::<NetIndex>().0.values().filter(|&&e| of(e)).count()
    }

    /// `Server_OverfishingCheck` `z` metres ahead.
    fn check(&mut self, z: f32) -> bool {
        let p = self.f.a_pos;
        let args = [p.x, p.y - 0.5, p.z + z].iter().flat_map(|v| v.to_le_bytes()).collect();
        // CallsPerSecond(1)
        self.wait(25);
        warned(&self.call("BaseFishingRod.Server_OverfishingCheck", args))
    }

    fn cast_warned(&mut self) -> bool {
        let p = self.f.a_pos;
        let args = [p.x, p.y - 0.5, p.z + 8.0].iter().flat_map(|v| v.to_le_bytes()).collect();
        warned(&self.call("BaseFishingRod.Server_RequestCast", args))
    }
}

fn warned(out: &[NetCommand]) -> bool {
    commands(&packets(out, 1)).iter().any(|c| c == WARNING)
}

#[test]
fn an_overfished_spot_warns_and_gives_only_junk() {
    let mut a = Angler::overfished_after(1);
    assert!(!a.check(8.0));
    a.catch();
    assert_eq!(a.areas(), 1);
    a.wait(125);
    assert!(a.check(8.0));
    assert!(!a.check(40.0), "outside its 16 m");
    assert_eq!(a.catch(), SKULL);
    assert_eq!(a.rod_state().1, 1, "junk takes one worm");
    let name = a.owned(SKULL).unwrap().unmodelled.as_ref().and_then(|u| u.name.clone());
    assert_eq!(name.as_deref(), Some("Yorick"));
    assert_eq!(a.areas(), 1, "junk does not count");
}

#[test]
fn a_cast_into_an_overfished_spot_warns() {
    let mut a = Angler::overfished_after(1);
    a.catch();
    a.wait(125);
    assert!(a.cast_warned());
}

#[test]
fn a_spot_is_overfished_only_after_enough_catches() {
    let mut a = Angler::overfished_after(2);
    a.walk_to_mid_cell();
    a.catch();
    assert_eq!(a.areas(), 0);
    a.wait(125);
    a.catch();
    assert_eq!(a.areas(), 1);
}
