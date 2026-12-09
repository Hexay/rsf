//! tools/tap DetClock's `new System.Random()` and `Guid.NewGuid` under lockstep (DetClock.cs
//! NewRandom, NewGuid): the n-th call since the start frame (n from 1, each kind its own counter)
//! seeds a `System.Random` from the det seed. Draws whose value only analytics reads
//! (`EventRecord.New`'s guid, projectileGroupId) still advance the counter, so ours draws there too.
//! Vanilla's per-call record: the det run's det-ids.jsonl. Off lockstep there is no [`DetIds`] and
//! callers keep their own ids.

use bevy_ecs::prelude::*;
use rsf_unity::dotnet_guid::Guid;
use rsf_unity::dotnet_random::DotnetRandom;

#[derive(Resource, Debug, Clone)]
pub struct DetIds {
    seed: i32,
    randoms: i32,
    guids: i32,
}

/// `BuriedItems.Random` (static): DetMode.Reseed's `new System.Random(seed)` at the start frame.
#[derive(Resource, Debug, Clone)]
pub struct BuriedItemsRandom(pub DotnetRandom);

/// The start frame's DetMode.Reseed: both counters from 0, BuriedItems' Random from the seed.
pub fn reseed(world: &mut World, seed: i32) {
    world.insert_resource(DetIds { seed, randoms: 0, guids: 0 });
    world.insert_resource(BuriedItemsRandom(DotnetRandom::new(seed)));
}

/// Guid.NewGuid as DetClock.NewGuid replaces it: `new Guid(Random(seed*31 + 104729 n).NextBytes(16))`
/// (no version bits); `None` off lockstep, counting nothing.
pub fn next_guid(world: &mut World) -> Option<Guid> {
    let mut ids = world.get_resource_mut::<DetIds>()?;
    ids.guids = ids.guids.wrapping_add(1);
    let mut b = [0u8; 16];
    DotnetRandom::new(ids.seed.wrapping_mul(31).wrapping_add(104_729i32.wrapping_mul(ids.guids))).next_bytes(&mut b);
    Some(Guid::from_bytes(b))
}

/// `new System.Random()` as DetClock.NewRandom replaces it: `new System.Random(seed + 7919 n)`; `None`
/// off lockstep, counting nothing.
pub fn next_random(world: &mut World) -> Option<DotnetRandom> {
    let mut ids = world.get_resource_mut::<DetIds>()?;
    ids.randoms = ids.randoms.wrapping_add(1);
    Some(DotnetRandom::new(ids.seed.wrapping_add(7919i32.wrapping_mul(ids.randoms))))
}
