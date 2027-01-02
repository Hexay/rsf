//! A weapon in a safe zone, and the flag that tells a player it is in one.

use super::damage_fixture::{Fight, player};
use super::metabolism_fixture::give;
use super::safe_zone_harm::{In, told, zone};
use crate::entity::player::Player;
use crate::entity::player_flags::pf;

/// A holds a spear for 20 s, then its rock, taken in hand before or after the zone is there: the whole drawn seconds and
/// the hostile lengths it is told.
fn draw(who: In, before: bool) -> (Vec<f32>, Vec<f32>) {
    let mut f = Fight::with(super::holster::content());
    let (rock, spear) = (f.a_item, give(&mut f.h, 1, super::holster::SPEAR, 1).0);
    if before {
        f.a_item = spear;
        f.wait(0.1);
    }
    zone(&mut f, who);
    f.a_item = spear;
    let mut out = Vec::new();
    // a player is admitted at most once a frame
    for _ in 0..400 {
        out.extend(f.wait(0.05));
    }
    f.a_item = rock;
    out.extend(f.wait(1.0));
    let drawn = told(&f, &out, 1, "SetWeaponDrawnDuration").into_iter().map(f32::floor).collect();
    (drawn, told(&f, &out, 1, "SetHostileLength"))
}

#[test]
fn a_weapon_held_in_a_safe_zone_makes_hostile() {
    let (drawn, hostile) = draw(In::A, true);
    println!("drawn {drawn:?}, {} times hostile", hostile.len());
    assert!(drawn.starts_with(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0]) && drawn.ends_with(&[0.0]), "{drawn:?}");
    assert!(!hostile.is_empty() && hostile.iter().all(|&s| s == 30.0), "{hostile:?}");
    assert_eq!(draw(In::A, false), (vec![], vec![]), "can't be drawn inside");
    assert_eq!(draw(In::B, true), (vec![], vec![]), "outside it may");
}

/// `PlayerFlags.SafeZone`, which a client shows, follows a player's zone at its metabolism tick.
#[test]
fn a_player_in_a_safe_zone_is_told() {
    let mut f = Fight::new();
    let mut flag = |who| {
        zone(&mut f, who);
        for _ in 0..80 {
            f.wait(0.05);
        }
        f.h.sim.world().get::<Player>(player(&f.h, 1)).unwrap().has(pf::SAFE_ZONE)
    };
    assert_eq!([In::A, In::Nobody, In::B].map(&mut flag), [true, false, false]);
}
