//! After the bite: a player works the rod with ticks alone, seeing only what the client is sent.

use super::fishing::{Angler, BUSY, Heard, bobber, heard, reset};
use super::harness::*;
use crate::entity::player::buttons::{BACKWARD, FIRE_PRIMARY, LEFT, RIGHT};
use crate::math::Vec3;

const PULLING_LEFT: i32 = 0x4000;

impl Angler {
    /// Casts 8 m out and waits for the bite; the bobber's id.
    pub fn hook(&mut self) -> u64 {
        let id = bobber(&self.cast(8.0));
        for _ in 0..420 {
            if self.wait(1).iter().any(|(name, _)| *name == "Client_HookedSomething") {
                return id;
            }
        }
        panic!("no bite");
    }

    /// One 50 ms frame with `buttons` held.
    pub fn hold(&mut self, buttons: i32) -> Heard {
        let t = tick_holding(&mut self.f.a, self.f.a_pos, Vec3::new(5.0, 0.0, 0.0), buttons, self.rod_item);
        let mut out = heard(&self.f.h.send(1, t));
        out.extend(self.wait(1));
        out
    }

    /// Reels while the client shows the fish resting, lets go while it pulls, until `done` hears its end.
    pub fn reel(&mut self, done: impl Fn(&Self, &Heard) -> bool) -> Heard {
        let mut fish = 0;
        for _ in 0..2400 {
            let out = self.hold(if fish == 0 { BACKWARD } else { 0 });
            fish = out.iter().rev().find_map(state).map_or(fish, |s| s.0);
            if done(self, &out) {
                return out;
            }
            assert!(!out.iter().any(|(name, _)| *name == "Client_ResetLine"), "{out:?}");
        }
        panic!("two minutes and no end");
    }

    /// The bobber's flat distance to the player.
    fn line(&self, id: u64) -> Option<f32> {
        let (p, at) = (self.position(id)?, self.f.a_pos);
        Some((p.x - at.x).hypot(p.z - at.z))
    }
}

/// `Client_UpdateFishState`'s fish state and strain.
fn state((name, args): &(&'static str, Vec<u8>)) -> Option<(i32, f32)> {
    let word = |at: usize| args[at..at + 4].try_into().unwrap();
    (*name == "Client_UpdateFishState").then(|| (i32::from_le_bytes(word(0)), f32::from_le_bytes(word(4))))
}

#[test]
fn reeling_while_the_fish_rests_brings_it_close() {
    let mut a = Angler::new();
    let id = a.hook();
    a.reel(|a, _| a.line(id).is_none_or(|d| d < 1.5));
}

#[test]
fn reeling_against_the_fish_breaks_the_line() {
    let mut a = Angler::new();
    let id = a.hook();
    let mut strain = Vec::new();
    let end = (0..600).map(|_| a.hold(FIRE_PRIMARY)).find(|out| {
        strain.extend(out.iter().filter_map(state).map(|s| s.1));
        out.iter().any(|(name, _)| *name == "Client_ResetLine")
    });
    assert_eq!(end.unwrap().last(), Some(&reset(2)));
    assert!(strain.is_sorted() && *strain.last().unwrap() > 1.0, "{strain:?}");
    assert_eq!(a.position(id), None);
    assert_eq!(a.rod_state().0, 98.0);
    assert_eq!(a.flags(a.rod) & BUSY, 0);
}

#[test]
fn the_rod_shows_the_players_pull() {
    let mut a = Angler::new();
    a.hook();
    a.hold(LEFT);
    assert_ne!(a.flags(a.rod) & PULLING_LEFT, 0);
    a.hold(LEFT | RIGHT);
    assert_eq!(a.flags(a.rod) & PULLING_LEFT, 0, "both cancel out");
}

#[test]
fn a_fish_nobody_fights_gets_away_after_two_minutes() {
    let mut a = Angler::new();
    let id = a.hook();
    let from = a.position(id).unwrap();
    let mut frames = 0;
    let end = loop {
        let out: Heard = a.wait(1).into_iter().filter(|m| state(m).is_none()).collect();
        frames += 1;
        assert!(frames <= 2410);
        if frames == 200 {
            assert_ne!(a.position(id).unwrap(), from, "the fish swims");
        }
        if !out.is_empty() {
            break out;
        }
    };
    assert_eq!(end, [reset(4)]);
    assert!(frames >= 2399, "{frames}");
}
