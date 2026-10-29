//! `PlayerFlags.DisplaySash`: a hostile weapon entering the inventory shows it (with a network
//! update of the player), a non-hostile holdable does not, `RespawnAt` clears it. batch-2's
//! fresh bots got their own snapshot with flags 260 → 33028 one update after the give burst.

use std::time::Duration;

use super::damage_fixture::{Fight, player};
use super::harness::*;
use super::holster::{BOX, SPEAR, content};
use super::metabolism_fixture::give;
use crate::entity::player::Player;
use crate::entity::sash::DISPLAY_SASH;

fn sash(f: &Fight) -> bool {
    let p = player(&f.h, 1);
    f.h.sim.world().get::<Player>(p).unwrap().has(DISPLAY_SASH)
}

/// `player_flags` of every own snapshot A got.
fn own_flags(out: &[crate::net::NetCommand]) -> Vec<i32> {
    packets(out, 1)
        .into_iter()
        .filter_map(|p| match p {
            rsf_net::Packet::Entities(e) => e.entity.base_player.filter(|b| b.userid == 7).map(|b| b.player_flags),
            _ => None,
        })
        .collect()
}

#[test]
fn a_hostile_weapon_shows_the_sash_with_an_update() {
    let mut f = Fight::with(content());
    f.h.advance(NET);
    give(&mut f.h, 1, BOX, 1);
    let out = f.h.advance(NET);
    assert!(!sash(&f), "a deployer is no AttackEntity");
    assert!(own_flags(&out).is_empty());
    give(&mut f.h, 1, SPEAR, 1);
    let out = f.h.advance(NET);
    assert!(sash(&f));
    let flags = own_flags(&out);
    assert_eq!(flags.len(), 1, "one network update of the player");
    assert_ne!(flags[0] & DISPLAY_SASH, 0);
    give(&mut f.h, 1, SPEAR, 1);
    assert!(own_flags(&f.h.advance(NET)).is_empty(), "already shown: no update");
}

#[test]
fn respawn_clears_the_sash() {
    let mut f = Fight::with(content());
    f.h.advance(NET);
    give(&mut f.h, 1, SPEAR, 1);
    f.h.advance(Duration::from_millis(20));
    assert!(sash(&f));
    let p = player(&f.h, 1);
    crate::combat::respawn::on_respawn_at(f.h.sim.world_mut(), p);
    assert!(!sash(&f));
}
