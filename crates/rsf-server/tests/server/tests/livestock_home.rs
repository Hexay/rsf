//! `LivestockAnimal.TryAdoptHome` on a live server: a cow at full trust beside a base takes the base's cupboard
//! for its home when the trusted player is authorized there, looking every 5 s. Needs what `livestock_live` needs.

use std::sync::Arc;
use std::time::Duration;

use bevy_ecs::prelude::{Entity, World};
use rsf_physics::library::{ColliderLibrary, Part, PartShape};
use rsf_physics::v3;
use rsf_proto::generated::protobuf::{LivestockAcquaintance, LivestockNeed};

use super::damage_fixture::player;
use super::harness::Harness;
use super::livestock_live::{BARE, COW, spawn, world_from};
use crate::building::{Block, Decay, manager};
use crate::entity::player::Player;
use crate::entity::saved::Restored;
use crate::entity::{Networkable, Transform};
use crate::livestock::sync;
use crate::physics::Physics;
use crate::privilege::cupboard;
use crate::sim::Content;

const FOUNDATION: &str = "assets/prefabs/building core/foundation/foundation.prefab";
const CUPBOARD: &str = "assets/prefabs/deployable/tool cupboard/cupboard.tool.deployed.prefab";
/// `Livestock.maxTrust`.
const FULL_TRUST: f32 = 900.0;
const FRAME: Duration = Duration::from_millis(33);
/// 6 m from the cow.
const BASE: (f32, f32) = (BARE.0 + 6.0, BARE.1);

fn foundation_collider(c: &mut Content) {
    let mut library = ColliderLibrary::default();
    let shape = PartShape::Box { center: v3(0.0, 0.0, 0.0), size: v3(3.0, 0.2, 3.0) };
    let id = c.truth.prefabs.id_of(FOUNDATION).unwrap();
    library.insert_prefab(id, vec![Part { layer: rsf_physics::layers::layer::CONSTRUCTION, exclude_layers: 0, chain: Vec::new(), shape }]);
    c.physics = Some(Physics { library: Arc::new(library), ..Physics::empty() });
}

fn foundation(w: &mut World) -> Entity {
    let e = spawn(w, FOUNDATION, BASE);
    w.entity_mut(e).insert((Block { grade: 1, skin: 0, model_state: 0, custom_colour: 0, paper: [crate::building::wallpaper::Paper::NONE; 2] }, Decay { building_id: 0, time_placed: 0.0 }));
    manager::attach_to(w, e, None);
    e
}

/// A cupboard on `block` with `user` authorized, and its net id.
fn cupboard_on(w: &mut World, block: Entity, user: u64) -> (Entity, u64) {
    let e = spawn(w, CUPBOARD, BASE);
    w.entity_mut(e).insert(Decay { building_id: 0, time_placed: 0.0 });
    manager::attach_to(w, e, Some(block));
    cupboard::add_player(w, e, user);
    (e, w.get::<Networkable>(e).unwrap().id.0)
}

/// A fed cow at `BARE` that knows `user` for `trust` seconds.
fn cow(w: &mut World, user: u64, trust: f32) -> Entity {
    let e = spawn(w, COW, BARE);
    let mut r = w.get_mut::<Restored>(e).unwrap();
    let l = r.0.livestock_animal.get_or_insert_default();
    l.needs = vec![LivestockNeed { need_value: 1.0, need_tick: 5.0 }; 3];
    l.acquaintances = vec![LivestockAcquaintance { user_id: user, seconds: trust }];
    e
}

/// A player awake 4 m from the cow.
fn keeper(h: &mut Harness) -> u64 {
    h.join(1, 1);
    let p = player(h, 1);
    let w = h.sim.world_mut();
    let (x, z) = (BARE.0 - 4.0, BARE.1);
    let y = w.resource::<crate::world::WorldInfo>().height.height(x, z);
    let at = crate::math::Vec3::new(x, y, z);
    w.get_mut::<Transform>(p).unwrap().position = at;
    h.wake(1, at);
    let p = h.sim.world().get::<Player>(p).unwrap();
    assert!(!p.has(crate::entity::player::flags::SLEEPING));
    p.userid
}

/// Seconds until `e`'s home is cupboard `tc`, at most `max`.
fn adopts(h: &mut Harness, e: Entity, tc: u64, max: f32) -> Option<f32> {
    (1..=(max / FRAME.as_secs_f32()) as u32).find_map(|i| {
        h.advance(FRAME);
        (sync::of(h.sim.world(), e).home_tc == tc).then(|| i as f32 * FRAME.as_secs_f32())
    })
}

#[test]
fn a_cow_at_full_trust_adopts_its_keepers_cupboard_and_later_the_one_that_replaced_it() {
    let Some(mut h) = world_from(|_| (), foundation_collider) else { return };
    let user = keeper(&mut h);
    let w = h.sim.world_mut();
    let block = foundation(w);
    let (first, uid) = cupboard_on(w, block, user);
    let e = cow(w, user, FULL_TRUST);
    assert!(adopts(&mut h, e, uid, 10.0).is_some(), "never adopted");

    let w = h.sim.world_mut();
    crate::entity::kill::kill(w, first);
    let (_, uid) = cupboard_on(w, block, user);
    let after = adopts(&mut h, e, uid, 10.0).expect("never the new one");
    assert!((5.0 - FRAME.as_secs_f32()..6.0).contains(&after), "looked again after {after} s");
}

#[test]
fn a_cow_without_full_trust_adopts_nothing() {
    let Some(mut h) = world_from(|_| (), foundation_collider) else { return };
    let user = keeper(&mut h);
    let w = h.sim.world_mut();
    let block = foundation(w);
    let (_, uid) = cupboard_on(w, block, user);
    let e = cow(w, user, FULL_TRUST - 200.0);
    assert_eq!(adopts(&mut h, e, uid, 12.0), None);
}

#[test]
fn a_cow_leaves_a_cupboard_its_keeper_is_not_authorized_at() {
    let Some(mut h) = world_from(|_| (), foundation_collider) else { return };
    let user = keeper(&mut h);
    let w = h.sim.world_mut();
    let block = foundation(w);
    let (tc, uid) = cupboard_on(w, block, user + 1);
    let e = cow(w, user, FULL_TRUST);
    assert_eq!(adopts(&mut h, e, uid, 12.0), None);
    cupboard::add_player(h.sim.world_mut(), tc, user);
    assert!(adopts(&mut h, e, uid, 6.0).is_some(), "authorized: at its next look");
}
