//! A recording's `EffectDictionary.LookupEffect` draws belong to the entity hit: one ours never hits leaves its own unused.

use std::time::Duration;

use rsf_physics::Vec3 as PVec3;

use super::damage_fixture::{Fight, player};
use super::harness::packets;
use crate::combat::effects::impact_effect;
use crate::combat::hit::HitInfo;
use crate::entity::Networkable;
use crate::rand::{Draws, UnityRandom};
use crate::truth::{EffectDictionary, StringPool};

const SITE: &str = "EffectDictionary.LookupEffect";
const FLESH: u32 = 13;
const VARIANTS: [(&str, u32); 2] = [("fx/entry.prefab", 21), ("fx/exit.prefab", 22)];

/// The `n`th recorded call (each its own state), picking variant `want`.
fn call((n, want): (usize, i32)) -> [u32; 8] {
    (1 + 1000 * n as i32..)
        .find_map(|seed| {
            let mut g = UnityRandom::init_state(seed);
            let [a, b, c, d] = g.s;
            let picked = g.range_int(0, 2);
            let [e, f, h, i] = g.s;
            (picked == want).then_some([a, b, c, d, e, f, h, i])
        })
        .unwrap()
}

#[test]
fn an_impact_takes_the_draws_of_the_entity_it_hits() {
    let mut f = Fight::new();
    let hit = player(&f.h, 2);
    let at: PVec3 = f.b_pos.into();
    let w = f.h.sim.world_mut();
    let id = w.get::<Networkable>(hit).unwrap().id.0;
    let names = VARIANTS.iter().copied().chain([("flesh", FLESH)]);
    w.insert_resource(StringPool::new(names.map(|(n, id)| (n.to_owned(), id)).collect()));
    let list = VARIANTS.iter().map(|v| v.0.to_owned()).collect();
    w.resource_mut::<EffectDictionary>().0.insert("assets/bundled/prefabs/fx/decals/blunt/flesh".into(), list);
    let own = [1, 0, 0, 1, 0, 1, 1, 0];
    let calls = std::iter::once(0).chain(own).enumerate().map(call).collect();
    let tags = std::iter::once(id + 77_777).chain(own.map(|_| id)).collect();
    w.insert_resource(Draws::tagged([(SITE.to_owned(), calls)].into(), &[(SITE.to_owned(), tags)].into()));
    let info = HitInfo { hit_entity: Some(hit), hit_position_world: at, hit_normal_world: PVec3::UP, hit_material: FLESH, ..Default::default() };
    for _ in own {
        impact_effect(w, &info, None);
    }
    let out = f.h.advance(Duration::from_millis(1));
    let sent: Vec<u32> = packets(&out, 1)
        .iter()
        .filter_map(|p| match p {
            rsf_net::Packet::Effect(e) if VARIANTS.iter().any(|v| v.1 == e.0.pooledstringid) => Some(e.0.pooledstringid),
            _ => None,
        })
        .collect();
    assert_eq!(sent, own.map(|i| VARIANTS[i as usize].1), "not the draw of the other entity's hit");
}
