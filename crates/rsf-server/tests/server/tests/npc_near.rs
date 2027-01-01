//! Whom animals' and NPCs' senses get from the player and brain grids: what a look at every entity gives, in the same order.

use bevy_ecs::prelude::*;
use rsf_ai::math::{V3, distance};
use serde_json::{Value, json};

use super::damage_fixture::{Fight, truth_files};
use crate::animal::brain::scan::animals;
use crate::animal::brain::sight::Grids;
use crate::entity::player::Player;
use crate::entity::{NetId, Networkable, Transform};
use crate::math::Vec3;
use crate::math::cast::f32_i32;
use crate::npc::Npc;
use crate::npc::brain::sense::in_sphere;
use crate::sim::Content;

const WOLF: u32 = 4_000_000_003;
const BOX: u32 = 4_000_000_004;

fn content() -> Content {
    let mut files = truth_files();
    let mut e: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    e.push(json!({"prefabID": WOLF, "path": "assets/test/wolf2.prefab", "type": "Wolf2", "typeChain": ["Wolf2", "BaseNPC2", "BaseCombatEntity", "BaseEntity"], "fields": {}}));
    e.push(json!({"prefabID": BOX, "path": "assets/test/box.prefab", "type": "BaseEntity", "typeChain": ["BaseEntity"], "fields": {}}));
    files[1] = Value::Array(e).to_string();
    Content { truth: crate::truth::parse(&files).unwrap(), ..Default::default() }
}

type Seen = (bool, bool, i32, i32, u64, V3, Entity);

fn cell(x: f32) -> i32 {
    f32_i32((x + 4048.0) / 32.0)
}

/// (brain, NPC or player, cell x, cell z, net id, position, entity) of everyone in a grid, sorted by cell and id.
fn everyone(w: &World) -> Vec<Seen> {
    let mut v: Vec<_> = w
        .iter_entities()
        .filter_map(|r| {
            let (n, t) = (r.get::<Networkable>()?, r.get::<Transform>()?);
            let (npc, player) = (r.contains::<Npc>(), r.contains::<Player>());
            let brain = npc || crate::animal::is(w, r.id());
            let p = t.position;
            (brain || player).then(|| (brain, npc || player, cell(p.x), cell(p.z), n.id.0, [p.x, p.y, p.z], r.id()))
        })
        .collect();
    v.sort_by_key(|k| (k.2, k.3, k.4));
    v
}

fn check(w: &mut World) -> usize {
    let all = everyone(w);
    let all_animals = animals(w);
    let grids = Grids::of(w, &all_animals);
    let mut found = 0;
    for &(.., p, e) in &all {
        for range in [5.0, 40.0, 200.0] {
            for brains in [false, true] {
                let want: Vec<u64> = all.iter().filter(|k| if brains { k.0 } else { k.1 }).filter(|k| k.6 != e && distance(k.5, p) <= range).map(|k| k.4).collect();
                found += want.len();
                assert_eq!(in_sphere(w, e, p, range, brains), want, "{e} {range} {brains}");
            }
            let (xs, zs) = (cell(p[0] - range)..=cell(p[0] + range), cell(p[2] - range)..=cell(p[2] + range));
            let near = |brain: bool| all.iter().filter(|k| k.0 == brain && xs.contains(&k.2) && zs.contains(&k.3)).map(|k| k.4).collect::<Vec<_>>();
            assert_eq!(grids.near(p, range), [near(false), near(true)].concat(), "{e} {range}");
        }
    }
    found
}

#[test]
fn the_grids_hold_whom_a_look_at_every_entity_finds() {
    let mut f = Fight::with(content());
    let at = f.a_pos;
    let w = f.h.sim.world_mut();
    let mut made = Vec::new();
    // ids against the spawn order, kinds mixed, across several cells
    for i in 0..60u64 {
        let position = Vec3 { x: at.x + (i * 37 % 150) as f32 - 75.0, y: at.y, z: at.z + (i * 53 % 130) as f32 - 65.0 };
        let net = Networkable { id: NetId(900_100 - i), prefab_id: [WOLF, BOX, BOX][(i % 3) as usize], group: None, creation_frame: 0 };
        let mut e = w.spawn((net, Transform { position, rotation: Vec3::ZERO }));
        if i % 3 == 1 {
            e.insert(Npc::default());
        }
        made.push(e.id());
    }
    let first = check(w);
    assert!(first > 500, "{first}");
    // gone, moved, and an NPC only later
    for e in made.iter().step_by(7) {
        w.despawn(*e);
    }
    w.get_mut::<Transform>(made[1]).unwrap().position.x += 64.0;
    w.entity_mut(made[2]).insert(Npc::default());
    assert!(check(w) != first);
}
