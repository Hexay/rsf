//! The spray can's skin 0 on a deployable, and the decals a player may have.

use super::can::{papered, toasts};
use super::*;
use crate::combat::hurt::LastAttacked;
use crate::entity::Networkable;
use crate::entity::saved::Restored;
use crate::entity::spawn::create_prefab;
use crate::math::Vec3;

const CHANGE_SKIN: u32 = 151_738_090;
const CREATE_SPRAY: u32 = 396_000_799;

/// `prefab` a metre beside the player, with a skin and an owner.
fn put(s: &mut Scene, prefab: u32) -> (Entity, u64) {
    let w = s.b.h.sim.world_mut();
    let e = create_prefab(w, prefab, Vec3::new(1.0, h(0.0), 0.0), Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0)).unwrap();
    crate::lifecycle::server_init(w, e);
    w.get_mut::<Restored>(e).unwrap().0.base_entity.get_or_insert_with(Default::default).skinid = 77;
    crate::deployable::signs::access::set_owner(w, e, 4242);
    let id = w.get::<Networkable>(e).unwrap().id.0;
    (e, id)
}

fn reskin(s: &mut Scene, can: u64, id: u64) -> Vec<Packet> {
    s.b.h.advance(Duration::from_millis(2100));
    s.rpc(can, CHANGE_SKIN, [&id.to_le_bytes()[..], &0i32.to_le_bytes()].concat())
}

fn skin(s: &Scene, e: Entity) -> u64 {
    s.b.h.sim.world().get::<Restored>(e).unwrap().0.base_entity.as_ref().unwrap().skinid
}

#[test]
fn skin_zero_takes_a_shelfs_skin_off() {
    let (mut s, can) = papered();
    let (e, id) = put(&mut s, SHELF);
    let ps = reskin(&mut s, can, id);
    let sent = ps.iter().filter(|p| matches!(p, Packet::Entities(x) if id_of(&x.entity) == id)).count();
    assert_eq!((skin(&s, e), sent), (0, 1));
    let w = s.b.h.sim.world();
    let busy = crate::deployable::ctx::has(w, w.resource::<NetIndex>().0[&NetId(can)], crate::base::flags::BUSY);
    assert_eq!((s.rpcs(&ps, "client_reskinresult"), busy, toasts(&ps)), (1, true, 0));
}

#[test]
fn a_shelf_hit_a_moment_ago_keeps_its_skin() {
    let (mut s, can) = papered();
    let (e, id) = put(&mut s, SHELF);
    let now = crate::determinism::start::time(s.b.h.sim.world());
    s.b.h.sim.world_mut().entity_mut(e).insert(LastAttacked(now));
    let ps = reskin(&mut s, can, id);
    let said = commands(&ps);
    assert!(said.iter().any(|c| c.contains("error_reskin_recentlydamaged") && c.contains("\"28\"")), "{said:?}");
    assert_eq!((skin(&s, e), s.rpcs(&ps, "client_reskinresult")), (77, 0));
}

#[test]
fn skin_zero_puts_the_plain_shelf_in_a_redirects_place() {
    let (mut s, can) = papered();
    let (_, id) = put(&mut s, RED_SHELF);
    let ps = reskin(&mut s, can, id);
    assert_eq!(s.rpcs(&ps, "client_reskinresult"), 1);
    let w = s.b.h.sim.world_mut();
    assert!(!w.resource::<NetIndex>().0.contains_key(&NetId(id)), "the red one is gone");
    let plain: Vec<Entity> = w.query::<(Entity, &Networkable)>().iter(w).filter(|(_, n)| n.prefab_id == SHELF).map(|(e, _)| e).collect();
    assert_eq!(plain.len(), 1);
    assert_eq!(crate::deployable::signs::access::owner(w, plain[0]), 4242);
}

#[test]
fn a_can_put_away_is_no_longer_busy() {
    let (mut s, can) = papered();
    s.rpc(can, CREATE_SPRAY, vec![0; 40]);
    let me = s.b.player();
    let w = s.b.h.sim.world_mut();
    let e = w.resource::<NetIndex>().0[&NetId(can)];
    let busy = |w: &bevy_ecs::prelude::World| crate::deployable::ctx::has(w, e, crate::base::flags::BUSY);
    assert!(busy(w), "for SprayCooldown");
    crate::entity::inventory::update_active_item(w, me, 0);
    assert!(!busy(w), "SprayCan.OnHeldChanged clears it at once");
}

#[test]
fn a_players_forty_first_decal_takes_the_oldest_away() {
    let (mut s, can) = papered();
    let user = s.b.h.sim.world_mut().query::<&crate::entity::player::Player>().iter(s.b.h.sim.world()).next().unwrap().userid;
    let mut old = Vec::new();
    for i in 0..40i64 {
        let (e, id) = put(&mut s, DECAL);
        let spray = rsf_proto::generated::protobuf::Spray { sprayed_by: user, timestamp: i64::MIN + 100 + (i - 7).abs() };
        s.b.h.sim.world_mut().get_mut::<Restored>(e).unwrap().0.spray = Some(Box::new(spray));
        old.push(id);
    }
    let mut args = Vec::new();
    for v in [[1.0, h(0.0), 0.0], [0.0, 1.0, 0.0], [2.0, h(0.0), 0.0]] {
        args.extend(v.iter().flat_map(|f: &f32| f.to_le_bytes()));
    }
    args.extend(0i32.to_le_bytes());
    s.b.h.advance(Duration::from_millis(500));
    let ps = s.rpc(can, CREATE_SPRAY, args);
    let w = s.b.h.sim.world();
    let gone: Vec<usize> = (0..40).filter(|&i| !w.resource::<NetIndex>().0.contains_key(&NetId(old[i]))).collect();
    assert_eq!(gone, [7]);
    let new = snapshot(&ps, DECAL).expect("a decal");
    let by = new.spray.as_ref().map(|s| (s.sprayed_by, s.timestamp < 0));
    assert_eq!(by, Some((user, true)), "a local DateTime's binary form");
    let r = &new.base_entity.as_ref().unwrap().rot;
    assert!((r.x.rem_euclid(360.0)).abs() < 0.01 && (r.y - 90.0).abs() < 0.01 && (r.z - 90.0).abs() < 0.01, "{r:?}");
}
