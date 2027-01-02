//! Looting another player in or from a safe zone.

use rsf_net::{Payload, RpcMessage};
use serde_json::{Value, json};

use super::corpse_rejoin::kill_b;
use super::damage_fixture::{CORPSE, Fight, player, truth_files};
use super::safe_zone_harm::{In, zone};
use crate::combat::corpse::PlayerCorpse;
use crate::combat::corpse_loot::RPC_LOOT_CORPSE;
use crate::deployable::ctx::net_id;
use crate::loot::panel::Looting;
use crate::persist::sleeper_loot::RPC_LOOT_PLAYER;
use crate::sim::Content;

/// The fight's with bounds on the player corpse, for `IsVisible`.
fn content() -> Content {
    let mut files = truth_files();
    let mut c: Value = serde_json::from_str(&files[2]).unwrap();
    c["prefabs"].as_array_mut().unwrap().push(json!({"prefabID": CORPSE, "components": [],
        "bounds": {"center": {"x": 0.0, "y": 0.0, "z": 0.0}, "extents": {"x": 3.0, "y": 3.0, "z": 3.0}}}));
    files[2] = c.to_string();
    Content { truth: crate::truth::parse(&files).unwrap(), ..super::damage_fixture::content() }
}

/// Whether A gets to loot B, asleep or as a corpse.
fn loots(who: In, corpse: bool) -> bool {
    let mut f = Fight::with(content());
    zone(&mut f, who);
    let b = f.b();
    let (target, name_id) = if corpse {
        kill_b(&mut f);
        f.wait(0.6);
        let w = f.h.sim.world_mut();
        let mut q = w.query_filtered::<bevy_ecs::prelude::Entity, bevy_ecs::prelude::With<PlayerCorpse>>();
        (q.iter(w).next().expect("a corpse"), RPC_LOOT_CORPSE)
    } else {
        f.h.disconnect(2);
        f.h.advance(std::time::Duration::from_millis(600));
        (b, RPC_LOOT_PLAYER)
    };
    let entity = net_id(f.h.sim.world(), target);
    f.h.send(1, RpcMessage { entity, name_id, args: Vec::new() }.encode().unwrap());
    f.h.sim.world().get::<Looting>(player(&f.h, 1)).and_then(|l| l.source) == Some(target)
}

#[test]
fn nobody_loots_a_sleeper_in_or_from_a_safe_zone() {
    assert!(loots(In::Nobody, false));
    assert_eq!([In::A, In::B, In::Both].map(|who| loots(who, false)), [false; 3]);
}

#[test]
fn nobody_loots_a_players_corpse_from_a_safe_zone() {
    assert!(loots(In::Nobody, true));
    assert_eq!([In::A, In::Both].map(|who| loots(who, true)), [false; 2]);
}
