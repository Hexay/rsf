//! The gather loop on the harness: PlayerAttack with vanilla's checks against a pine and a
//! stone ore, hemp pickup, a barrel's death. Amounts are ResourceDispenser's for the 25675327
//! prefabs (testing::synthetic): pine 375 wood / 750 hp, stone ore 750 stones / 500 hp, rock
//! gather damage 10 (tree) / 5 (ore), destroy fraction 0.5.

use std::time::Duration;

use rsf_net::{Packet, Payload, RpcMessage};
use rsf_proto::Message;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{Attack, PlayerAttack};

use super::harness::*;
use crate::entity::{NetId, NetIndex, Networkable, Transform, spawn::spawn_prefab};
use crate::gather::dispenser::Dispenser;
use crate::loot::pickup::PICKUP;
use crate::math::Vec3;
use crate::melee::PLAYER_ATTACK;
use crate::net::NetCommand;
use crate::testing::synthetic::{BARREL, HEMP, ORE, PINE};

const ROCK: u64 = A_ID + 4;
const ROCK_HELD: u64 = A_ID + 5;
pub(super) const WOOD: i32 = -151_838_493;
const STONES: i32 = -2_099_697_608;
pub(super) const CLOTH: i32 = -858_312_878;

pub(super) struct Player {
    pub(super) h: Harness,
    pub(super) s: rsf_net::TickStream,
    pub(super) pos: Vec3,
}

/// Joined, awake, holding the rock past its deploy cooldown.
pub(super) fn player() -> Player {
    player_in(Harness::new())
}

/// [`player`] on `h` (player 1 joins as user 7).
pub(super) fn player_in(mut h: Harness) -> Player {
    h.join(1, 7);
    holding_rock(h)
}

/// Player 1 (joined) woken and holding the rock.
pub(super) fn holding_rock(mut h: Harness) -> Player {
    let pos = {
        let w = h.sim.world();
        let e = w.resource::<NetIndex>().0[&NetId(A_ID)];
        w.get::<Transform>(e).unwrap().position
    };
    let (mut s, _) = h.wake(1, pos);
    h.send(1, tick_holding(&mut s, pos, Vec3::ZERO, 0, ROCK));
    h.advance(Duration::from_secs(2));
    Player { h, s, pos }
}

impl Player {
    pub(super) fn spawn(&mut self, prefab: u32, offset: Vec3) -> u64 {
        let p = Vec3::new(
            self.pos.x + offset.x,
            self.pos.y + offset.y,
            self.pos.z + offset.z,
        );
        let w = self.h.sim.world_mut();
        let e = spawn_prefab(w, prefab, p, Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0)).unwrap();
        crate::lifecycle::server_init(w, e);
        w.get::<Networkable>(e).unwrap().id.0
    }

    fn eyes(&self) -> rsf_physics::Vec3 {
        rsf_physics::v3(self.pos.x, self.pos.y + 1.5, self.pos.z)
    }

    /// One swing whose hit lands `local` from the target's origin.
    pub(super) fn swing(&mut self, target: u64, local: rsf_physics::Vec3) -> Vec<NetCommand> {
        let origin: rsf_physics::Vec3 = {
            let w = self.h.sim.world();
            let e = w.resource::<NetIndex>().0[&NetId(target)];
            w.get::<Transform>(e).unwrap().position.into()
        };
        let hit = origin + local;
        let v = |p: rsf_physics::Vec3| rsf_proto::generated::unityengine::Vector3 {
            x: p.x,
            y: p.y,
            z: p.z,
        };
        let attack = PlayerAttack {
            attack: Some(Box::new(Attack {
                point_start: v(self.eyes()),
                point_end: v(hit),
                hit_id: NetworkableId(target),
                hit_position_world: v(hit),
                hit_position_local: v(local),
                hit_normal_world: v(rsf_physics::v3(-1.0, 0.0, 0.0)),
                hit_normal_local: v(rsf_physics::v3(-1.0, 0.0, 0.0)),
                hit_material_id: 3_642_589_474,
                ..Default::default()
            })),
            projectile_id: 0,
        };
        let msg = RpcMessage {
            entity: ROCK_HELD,
            name_id: PLAYER_ATTACK,
            args: attack.to_bytes().unwrap(),
        };
        // A live client ticks continuously; a stale last tick is a stalled player.
        let t = tick_holding(&mut self.s, self.pos, Vec3::ZERO, 0, ROCK);
        let mut out = self.h.send(1, t);
        out.extend(self.h.send(1, msg.encode().unwrap()));
        out
    }

    pub(super) fn wait(&mut self, secs: f32) -> Vec<NetCommand> {
        let t = tick_holding(&mut self.s, self.pos, Vec3::ZERO, 0, ROCK);
        self.h.send(1, t);
        self.h.advance(Duration::from_secs_f32(secs))
    }
}

/// `note.inv` toasts: (itemid, amount).
pub(super) fn notes(out: &[NetCommand]) -> Vec<(i32, i32)> {
    packets(out, 1)
        .into_iter()
        .filter_map(|p| match p {
            Packet::ConsoleCommandS2C(c) if c.0.starts_with("note.inv") => {
                let a: Vec<String> =
                    c.0.split('"')
                        .skip(1)
                        .step_by(2)
                        .map(str::to_owned)
                        .collect();
                Some((a[0].parse().unwrap(), a[1].parse().unwrap()))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn rock_on_pine_gives_five_wood_per_hit_then_waits_out_the_repeat_delay() {
    let mut p = player();
    let tree = p.spawn(PINE, Vec3::new(1.0, 0.0, 0.0));
    let local = rsf_physics::v3(-0.3, 2.5, 0.0);
    let out = p.swing(tree, local);
    assert_eq!(notes(&out), [(WOOD, 5)], "{:?}", names(&packets(&out, 1)));
    // repeatDelay 1.3 s: a swing now is a cooldown hack and dropped.
    assert!(notes(&p.swing(tree, local)).is_empty());
    p.wait(1.4);
    assert_eq!(notes(&p.swing(tree, local)), [(WOOD, 5)]);
    // The first hit placed the X marker nearest it (TreeMarkerData, local (-0.3, 1.4, 0)):
    // hitting it raises gatherScale to 1.125 — round(375 × 11.25/750) = 6.
    p.wait(1.4);
    assert_eq!(
        notes(&p.swing(tree, rsf_physics::v3(-0.3, 1.4, 0.0))),
        [(WOOD, 6)]
    );
}

#[test]
fn a_hit_out_of_reach_or_off_the_entity_is_dropped() {
    let mut p = player();
    let tree = p.spawn(PINE, Vec3::new(5.0, 0.0, 0.0));
    // 5 m away: beyond padding 0.1 + 1.5 × maxDistance 1.25 from the player's bounds.
    assert!(notes(&p.swing(tree, rsf_physics::v3(-0.3, 1.5, 0.0))).is_empty());
    let near = p.spawn(PINE, Vec3::new(1.0, 0.0, 3.0));
    // A hit point 10 m from the tree's bounds: "Entity too far away".
    assert!(notes(&p.swing(near, rsf_physics::v3(-0.3, 1.5, -12.0))).is_empty());
}

#[test]
fn rock_on_stone_ore_first_hit_is_the_hotspot_bonus() {
    let mut p = player();
    let ore = p.spawn(ORE, Vec3::new(1.0, 0.0, 0.0));
    // First hit: no hotspot yet counts as hit, gatherScale 1.5: round(750 × 7.5/500) = 11.
    assert_eq!(
        notes(&p.swing(ore, rsf_physics::v3(-0.4, 0.8, 0.0))),
        [(STONES, 11)]
    );
    let w = p.h.sim.world();
    let e = w.resource::<NetIndex>().0[&NetId(ore)];
    let d = w.get::<Dispenser>(e).unwrap();
    // 11 given and 11 destroyed (destroyFraction 0.5 × 2).
    assert_eq!(d.contained[0].amount, 728.0);
}

#[test]
fn dispenser_amounts_match_vanilla_formula() {
    let truth = crate::testing::synthetic_truth();
    let info = truth
        .prefabs
        .get(PINE)
        .unwrap()
        .components
        .dispenser
        .clone()
        .unwrap();
    let mut d = Dispenser::new(&info, &truth.items).unwrap();
    let mut rng = crate::sim::SimRng::default();
    let mut health = 750.0f32;
    let mut wood = 0;
    for hit in 1..=37 {
        let before = d.fraction_remaining;
        let (id, n) = d
            .give_resources(&mut rng, None, 10.0, 0.5, health, 750.0)
            .unwrap();
        assert_eq!((id, n), (WOOD, 5), "hit {hit}");
        wood += n;
        health -= (before - d.fraction_remaining) * 750.0;
    }
    assert_eq!((wood, d.contained[0].amount), (185, 5.0));
    // Hit 38 meets the floor: 5 left, f 5 + waste 5 scaled to fit: 2 given, 1 left.
    assert_eq!(
        d.give_resources(&mut rng, None, 10.0, 0.5, health, 750.0),
        Some((WOOD, 2))
    );
    assert_eq!(d.contained[0].amount, 1.0);
    // Hit 39: f 1 + waste 1 scaled to 0.5 → the coin; pinned by the recording's gives.
    let mut lost = d.clone();
    assert_eq!(
        lost.give_resources(&mut rng, Some(&[(WOOD, 188)]), 10.0, 0.5, health, 750.0),
        None
    );
    assert_eq!(
        d.clone().give_resources(&mut rng, Some(&[(WOOD, 1), (WOOD, 188)]), 10.0, 0.5, health, 750.0),
        Some((WOOD, 1))
    );
    assert_eq!(lost.fraction_remaining, 0.0);
    // The finish bonus for the rock (destroy 0.5 < 1.0): ceil(375 × 0.5).
    assert_eq!(d.finish_bonus(0.5), [(WOOD, 188)]);
    let ore = truth
        .prefabs
        .get(ORE)
        .unwrap()
        .components
        .dispenser
        .clone()
        .unwrap();
    let mut o = Dispenser::new(&ore, &truth.items).unwrap();
    // 750 × 5/500 = 7.5: Mathf.Round is banker's → 8.
    assert_eq!(
        o.give_resources(&mut rng, None, 5.0, 0.5, 500.0, 500.0),
        Some((STONES, 8))
    );
}

#[test]
fn hemp_pickup_gives_cloth_and_seed_within_three_metres() {
    let mut p = player();
    let far = p.spawn(HEMP, Vec3::new(6.0, 0.0, 0.0));
    let pick = |id: u64| {
        RpcMessage {
            entity: id,
            name_id: PICKUP,
            args: Vec::new(),
        }
        .encode()
        .unwrap()
    };
    assert!(notes(&p.h.send(1, pick(far))).is_empty(), "MaxDistance(3)");
    let hemp = p.spawn(HEMP, Vec3::new(1.0, 0.0, 0.0));
    let out = p.h.send(1, pick(hemp));
    assert_eq!(notes(&out), [(CLOTH, 10), (-237_809_779, 1)]);
    assert!(
        packets(&out, 1)
            .iter()
            .any(|p| matches!(p, Packet::EntityDestroy(d) if d.id == hemp))
    );
    assert!(notes(&p.h.send(1, pick(hemp))).is_empty(), "already gone");
}

#[test]
fn a_barrel_breaks_after_four_rock_hits_and_drops_its_loot() {
    let mut p = player();
    let barrel = p.spawn(BARREL, Vec3::new(0.8, 0.0, 0.0));
    let local = rsf_physics::v3(-0.3, 0.6, 0.0);
    // The melee collider check (`OverlapSphereHasEntity`) needs the barrel's collider.
    {
        let w = p.h.sim.world();
        let at = rsf_physics::v3(p.pos.x + 0.8, p.pos.y + 0.6, p.pos.z);
        let geom = rsf_physics::Geom::Sphere {
            center: at,
            radius: 0.35,
        };
        w.resource::<crate::physics::Physics>()
            .world
            .add_dynamic(rsf_physics::Collider {
                geom,
                layer: 0,
                owner: barrel,
                px: None,
            });
    }
    // 10 blunt × (1 − 0.1 GenericLootContainer) = 9 a hit; 35 hp.
    for _ in 0..3 {
        p.swing(barrel, local);
        p.wait(1.4);
    }
    let out = p.swing(barrel, local);
    let gone = packets(&out, 1).into_iter().any(|p| matches!(p, Packet::EntityDestroy(d) if d.id == barrel && d.mode == rsf_net::DestroyMode::GIB));
    assert!(gone, "{:?}", names(&packets(&out, 1)));
}
