//! A fish on the shore: what the player gets and what the rod does until it can be cast again.

use super::damage_fixture::player;
use super::fishing::{Angler, BUSY, HERRING, Heard, SARDINE, heard, reset};
use super::metabolism_fixture::hold_a;
use crate::entity::inventory::PlayerInventory;
use crate::item::Item;

impl Angler {
    /// Casts, hooks and lands something; its itemid.
    pub fn catch(&mut self) -> i32 {
        let id = self.hook();
        let out = self.reel(|_, out| caught(out).is_some());
        assert_eq!(self.position(id), None, "the bobber is gone");
        caught(&out).unwrap()
    }

    /// The player's stack of `itemid`.
    pub fn owned(&self, itemid: i32) -> Option<&Item> {
        let inv = self.f.h.sim.world().get::<PlayerInventory>(player(&self.f.h, 1))?;
        inv.containers.0.iter().flat_map(|c| &c.items).find(|i| i.itemid == itemid)
    }
}

fn caught(out: &Heard) -> Option<i32> {
    let (_, args) = out.iter().find(|(name, _)| *name == "Client_OnCaughtFish")?;
    Some(i32::from_le_bytes(args.as_slice().try_into().unwrap()))
}

#[test]
fn a_landed_fish_goes_to_the_player_and_the_line_comes_in_after_six_seconds() {
    let mut a = Angler::new();
    let fish = a.catch();
    assert!([SARDINE, HERRING].contains(&fish), "{fish}");
    assert_eq!(a.owned(fish).map(|i| i.amount), Some(1));
    assert_ne!(a.flags(a.rod) & BUSY, 0);
    let out = a.call("BaseFishingRod.Server_Cancel", vec![]);
    assert_eq!(heard(&out), [], "nothing to cancel");
    assert_eq!(a.wait(115), []);
    assert_eq!(a.wait(10), [reset(5)]);
    assert_eq!(a.flags(a.rod) & BUSY, 0);
    assert_eq!(a.rod_state(), (99.0, 2));
    assert_eq!(a.wait(200), []);
}

/// `OnHeldChanged` cancels a Caught line too, and nothing cancels the pending `ResetLine`.
#[test]
fn putting_the_rod_away_after_a_catch_wears_it_twice() {
    let mut a = Angler::new();
    a.catch();
    assert_eq!(heard(&hold_a(&mut a.f, 0)), [reset(3)]);
    assert_eq!(a.wait(125), [reset(5)]);
    assert_eq!(a.rod_state().0, 97.0);
}
