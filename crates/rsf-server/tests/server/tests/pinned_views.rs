//! `player_view_angles` (`entity::player_pins`).

use bevy_ecs::prelude::*;

use super::harness::*;
use crate::entity::Networkable;
use crate::entity::player::Player;
use crate::gather::pins::SpawnPins;

/// The players as every query over them finds them.
fn stored(w: &mut World) -> Vec<u64> {
    w.query_filtered::<&Networkable, With<Player>>().iter(w).map(|n| n.id.0).collect()
}

/// The pin's insert moves each player to another archetype: in the same order every run.
#[test]
fn pinned_view_angles_store_the_players_in_the_same_order_every_time() {
    let pinned = || {
        let mut h = Harness::new();
        for conn in 1..=12 {
            h.join(conn, 100 + conn);
        }
        let w = h.sim.world_mut();
        let view: serde_json::Map<_, _> =
            stored(w).iter().map(|id| (id.to_string(), serde_json::json!([0.0, 90.0, 0.0]))).collect();
        let mut pins = SpawnPins::default();
        pins.players = serde_json::from_value(serde_json::json!({"player_view_angles": view})).unwrap();
        w.insert_resource(pins);
        crate::entity::player_pins::apply_view_angles(w);
        stored(w)
    };
    assert_eq!(pinned(), pinned());
}
