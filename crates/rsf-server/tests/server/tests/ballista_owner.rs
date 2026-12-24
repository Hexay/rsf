//! A gun on its Ballista and a gun's damage on the harness: hits pass to the Ballista (which
//! dies with its gun), the Ballista is stationary until its gun is mounted, `PostServerLoad`
//! snaps a free gun to its aim, a Cannon rider takes its `mountedProtection`'s share.

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3 as PVec3, v3};
use serde_json::json;

use super::ballista_fixture::*;
use super::damage_fixture::player;
use crate::base::flags::{self, RESERVED7};
use crate::children::SpawnedBy;
use crate::combat::damage::GENERIC;
use crate::combat::hit::HitInfo;
use crate::combat::hurt::Combat;
use crate::entity::{NetIndex, Networkable};
use crate::math::Vec3;
use crate::math::unity::{self as u, FORWARD};
use crate::truth::Protections;
use crate::truth::fields::DAMAGE_TYPES;
use crate::truth::protection::Protection;
use crate::vehicle::ballista::{pose, post_load};
use crate::weapons::world_object::Parented;

const BALLISTA: u32 = 709_305_284;

/// The static gun on a Ballista (500 hp) at its root, as `Ballista.OnChildAdded` finds it.
fn owned() -> (Bal, Entity) {
    let mut b = gun_as(None, |d| {
        d["entities"].as_array_mut().unwrap().push(json!({"prefabID": BALLISTA,
            "path": "assets/content/vehicles/siegeweapons/ballista/ballista.entity.prefab", "type": "Ballista",
            "typeChain": ["Ballista", "BaseSiegeWeapon", "GroundVehicle", "BaseVehicle", "BaseMountable",
                "BaseCombatEntity", "BaseEntity"], "fields": {"startHealth": 500.0}}));
    });
    let w = b.h.sim.world_mut();
    let owner = crate::entity::spawn::create_prefab(w, BALLISTA, b.at, Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0)).unwrap();
    crate::lifecycle::server_init(w, owner);
    let p = Parented { parent: owner, bone: 0, local_pos: PVec3::ZERO, local_rot: Quat::IDENTITY };
    w.entity_mut(b.gun).insert((p, SpawnedBy(owner)));
    crate::vehicle::ballista::on_parent_changing(w, b.gun, owner);
    (b, owner)
}

fn health(b: &Bal, e: Entity) -> f32 {
    b.h.sim.world().get::<Combat>(e).unwrap().health
}

fn hit(b: &mut Bal, e: Entity, amount: f32) {
    let mut info = HitInfo::new_damage(None, e, GENERIC, amount, PVec3::from(b.at), PVec3::ZERO);
    crate::melee::on_attacked(b.h.sim.world_mut(), e, &mut info);
}

fn alive(b: &Bal, e: Entity) -> bool {
    let w = b.h.sim.world();
    w.get::<Networkable>(e).is_some_and(|n| w.resource::<NetIndex>().0.contains_key(&n.id))
}

#[test]
fn a_hit_on_an_owned_gun_lands_on_its_ballista() {
    let (mut b, owner) = owned();
    let gun = b.gun;
    hit(&mut b, gun, 50.0);
    assert_eq!((health(&b, owner), health(&b, gun)), (450.0, 250.0));
    hit(&mut b, gun, 500.0);
    assert!(!alive(&b, owner) && !alive(&b, gun), "the Ballista died, its gun with it");
}

#[test]
fn an_unowned_gun_takes_its_own_hits() {
    let mut b = gun(None, |_| {});
    let gun = b.gun;
    hit(&mut b, gun, 50.0);
    assert_eq!(health(&b, gun), 200.0);
}

#[test]
fn the_ballista_is_stationary_until_its_gun_is_mounted() {
    let (mut b, owner) = owned();
    b.run(1);
    assert!(flags::has(b.h.sim.world(), owner, RESERVED7));
    b.mount();
    assert!(b.mounted());
    b.run(1);
    assert!(!flags::has(b.h.sim.world(), owner, RESERVED7));
}

#[test]
fn post_server_load_snaps_a_free_gun_to_its_aim() {
    let yaw_fwd = |b: &Bal| {
        let (w, g) = (b.h.sim.world(), b.state());
        pose::forward_of(&pose::chain(w, b.gun, &g, g.def.yaw))
    };
    let aim = u::rotate(u::euler(v3(0.0, 90.0, 0.0)), FORWARD);
    let (mut b, owner) = owned();
    b.set_aim(aim);
    let w = b.h.sim.world_mut();
    flags::set(w, owner, RESERVED7, true);
    post_load(w, b.gun);
    assert!((yaw_fwd(&b) - FORWARD).abs().max_element() < 1e-5, "a stationary Ballista's gun stays");
    flags::set(b.h.sim.world_mut(), owner, RESERVED7, false);
    post_load(b.h.sim.world_mut(), b.gun);
    assert!((yaw_fwd(&b) - aim).abs().max_element() < 1e-4, "{:?}", yaw_fwd(&b));
}

/// The rider's health lost to a 20-point hit (`pinned`: an NPC's, `combat::npc_hits`) on a mounted gun of `kind`.
fn rider_loss(kind: Option<&str>, pinned: bool) -> f32 {
    let mut b = gun(kind, |f| f["mountedProtection"] = json!("ProtectionProperties:Half"));
    let w = b.h.sim.world_mut();
    w.resource_mut::<Protections>().insert("Half", Protection([0.5; DAMAGE_TYPES]));
    b.mount();
    let p = player(&b.h, 1);
    let w = b.h.sim.world_mut();
    let before = crate::combat::state::health(w, p);
    if pinned {
        let userid = w.get::<crate::entity::player::Player>(p).unwrap().userid;
        let hit = crate::combat::npc_hits::NpcHit { t: 0.0, userid, point_start: [0.0; 3], damage_type: GENERIC, damage: 20.0, impact: None, killer: None };
        crate::combat::npc_hits::land(w, &hit);
    } else {
        let mut info = HitInfo::new_damage(None, p, GENERIC, 20.0, PVec3::ZERO, PVec3::ZERO);
        crate::combat::player::hurt(w, p, &mut info);
    }
    before - crate::combat::state::health(w, p)
}

#[test]
fn a_cannon_rider_takes_its_mounted_protection() {
    assert_eq!(rider_loss(Some("Cannon"), false), 10.0);
    assert_eq!(rider_loss(Some("Mortar"), false), 10.0, "Cannon.ScaleDamageForPlayer");
    assert_eq!(rider_loss(None, false), 20.0, "not a Cannon: no override");
}

/// vehicles-gunpairing at 56.76: a pinned amount is what vanilla's `ScaleDamage` left.
#[test]
fn a_pinned_npc_hit_on_a_rider_is_not_scaled_again() {
    assert_eq!(rider_loss(Some("Mortar"), true), 20.0);
}
