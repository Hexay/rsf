//! A darts board's game as its viewers see it: the dart sync vars and `dartsGame`.

use std::time::Duration;

use bevy_ecs::prelude::Entity;
use rsf_proto::generated::protobuf::DartsGame;
use serde_json::json;

use super::blueprints::{Extra, Lab, content};
use super::harness::Harness;
use crate::entity::save::{SaveInfo, save};
use crate::entity::sync_vars::SentLog;

const BOARD: u32 = 0x7711_0001;
const SEAT: u32 = 0x7711_0002;
const START: &str = "DartsGameBoard.RPC_StartSinglePlayerGame";
const END: &str = "DartsGameBoard.RPC_EndGame";

fn board() -> (Lab, Entity) {
    let extra = Extra {
        prefabs: vec![
            json!({"prefabID": BOARD, "path": "assets/test/dartsboard.prefab", "type": "DartsGameBoard",
                "typeChain": ["DartsGameBoard", "BaseCombatEntity", "BaseEntity"], "fields": {"startHealth": 100.0}}),
            json!({"prefabID": SEAT, "path": "assets/test/dartsmountable.prefab", "type": "DartsGameMountable",
                "typeChain": ["DartsGameMountable", "BaseMountable", "BaseCombatEntity", "BaseEntity"], "fields": {"startHealth": 100.0}}),
        ],
        ..Default::default()
    };
    let mut l = Lab::joined(Harness::with_content(|_| {}, content(&extra)));
    let e = l.spawn(BOARD, 1.5);
    let seat = l.spawn(SEAT, 1.5);
    crate::children::parenting::set_parent(l.c.h.sim.world_mut(), seat, Some(e), 0, true, false);
    l.c.h.sim.world_mut().insert_resource(SentLog::default());
    (l, e)
}

fn game(l: &Lab, e: Entity, for_disk: bool) -> Option<DartsGame> {
    let info = SaveInfo { for_connection: SaveInfo::NO_CONNECTION, time: 0.0, frame: 0, for_disk, real: None };
    save(l.c.h.sim.world(), e, info).unwrap().darts_game.map(|g| *g)
}

fn sent(l: &Lab) -> Vec<(u32, Vec<u8>)> {
    l.c.h.sim.world().resource::<SentLog>().0.iter().map(|(_, m, v)| (*m, v.clone())).collect()
}

#[test]
fn a_hit_without_a_game_throws() {
    let (mut l, e) = board();
    let out = l.call(e, "DartsGameBoard.RPC_ReceiveDartHit", vec![2, 0, 0, 0, 2, 0, 0, 0]);
    assert_eq!(super::harness::kicked(&out, 1).as_deref(), Some("RPC Error in RPC_ReceiveDartHit"));
}

#[test]
fn a_game_starts_and_ends_with_the_darts_reset() {
    let (mut l, e) = board();
    let reset = (7, (-999f32).to_le_bytes().repeat(9));
    let idle = game(&l, e, false).expect("an idle board sends its mountable");
    assert!(idle.mountable_id.0 != 0 && idle.players.is_empty());
    assert_eq!((idle.game_type, idle.state), (0, 0));

    l.call(e, START, Vec::new());
    let g = game(&l, e, false).unwrap();
    assert_eq!((g.game_type, g.state, g.players.len(), g.players[0].state), (1, 2, 1, 2));
    assert_ne!(g.players[0].userid, 0);
    assert!(game(&l, e, true).is_none(), "never on the disk");
    l.c.h.advance(Duration::from_millis(1400));
    assert_eq!(sent(&l), std::slice::from_ref(&reset));

    l.call(e, END, Vec::new());
    l.c.h.advance(Duration::from_millis(400));
    assert_eq!(game(&l, e, false), Some(idle));
    assert_eq!(sent(&l), [reset.clone(), reset]);
}
