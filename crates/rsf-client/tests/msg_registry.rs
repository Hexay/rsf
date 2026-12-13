//! The typed decoders against the server census, and the state model on hand-built packets.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::HashSet;

use rsf_client::msg::console::{self, ConsoleEvent};
use rsf_client::msg::{Depth, Event, Kind, PlayerEvent, Session, census, decode, protos, typed};
use rsf_client::world::EntityCache;
use rsf_net::{ConsoleCommandS2C, Packet, RpcMessage};

#[test]
fn every_typed_decoder_names_a_census_rpc_and_one_of_its_writers() {
    let mut names = HashSet::new();
    for def in typed() {
        assert!(names.insert(def.name.to_lowercase()), "{} has two decoders", def.name);
        let named = census().by_name(def.name).unwrap_or_else(|| panic!("{} is not in the census", def.name));
        assert_eq!(named.name, def.name, "spelled as the server spells it");
        assert!(named.callers().any(|c| c == def.writer), "{}: {} does not send it; the census has {:?}", def.name, def.writer, named.callers().collect::<Vec<_>>());
    }
}

#[test]
fn census_layouts_are_readable() {
    assert!(census().len() > 300, "the census loaded");
    for named in census().names() {
        for sent in &named.sent {
            for (i, kind) in sent.layout.iter().enumerate() {
                assert!(!matches!(kind, Kind::Opaque(_)), "{}: argument {i} has a write the layout reader does not know: {kind:?}", named.name);
                if let Kind::Proto(name) = kind {
                    assert_eq!(i + 1, sent.layout.len(), "{}: a message is written bare, so only last", named.name);
                    assert!(protos::NAMES.contains(&name.as_str()), "{}: no codec for {name}", named.name);
                }
            }
        }
    }
}

fn rpc(entity: u64, name: &str, args: Vec<u8>) -> RpcMessage {
    RpcMessage { entity, name_id: census().by_name(name).unwrap().id, args }
}

#[test]
fn strict_about_length() {
    let (depth, event) = decode(&rpc(1, "StartLoading", vec![])).unwrap().unwrap();
    assert_eq!((depth, event), (Depth::Typed, Event::Player(PlayerEvent::StartLoading)));
    assert!(decode(&rpc(1, "ForcePositionTo", vec![0; 11])).unwrap().is_err(), "short");
    assert!(decode(&rpc(1, "ForcePositionTo", vec![0; 13])).unwrap().is_err(), "trailing");
    assert!(decode(&RpcMessage { entity: 1, name_id: 1, args: vec![] }).is_none(), "not a server name");
}

#[test]
fn untyped_rpcs_read_by_census_layout() {
    let open = census().names().into_iter().find(|n| typed().all(|d| !d.name.eq_ignore_ascii_case(&n.name)) && n.sent.iter().any(|s| s.layout.is_empty()));
    let Some(named) = open else { return };
    let (depth, event) = decode(&RpcMessage { entity: 1, name_id: named.id, args: vec![] }).unwrap().unwrap();
    assert_eq!(depth, Depth::Layout);
    assert!(matches!(event, Event::Rpc { args, .. } if args.is_empty()));
}

#[test]
fn console_commands_from_the_captures_parse() {
    assert_eq!(console::parse(r#"note.inv "-151838493" "5" "" "1""#).unwrap(), ConsoleEvent::ItemNote { item: -151_838_493, amount: 5, name: String::new(), reason: 1 });
    assert!(matches!(console::parse("debug.setinvis_ui True").unwrap(), ConsoleEvent::Other { .. }));
    assert!(console::parse(r#"note.craft_add "x""#).is_err(), "a typed command with unreadable arguments");
}

#[test]
fn session_folds_the_craft_queue_and_emits_events() {
    let cache = EntityCache::new(7);
    let mut s = Session::default();
    let run = |s: &mut Session, line: &str| s.apply(&cache, &Packet::ConsoleCommandS2C(Box::new(ConsoleCommandS2C(line.into()))));
    run(&mut s, r#"note.craft_add "3" "1525520776" "2" "0""#);
    run(&mut s, r#"note.craft_add "4" "99" "1" "0""#);
    run(&mut s, r#"note.craft_start "3" "30" "2""#);
    assert_eq!(s.own.crafting.len(), 2);
    assert_eq!((s.own.crafting[0].task, s.own.crafting[0].seconds), (3, Some(30.0)));
    run(&mut s, r#"note.craft_done "3" "1" "1""#);
    assert_eq!((s.own.crafting[0].amount, s.own.crafting[0].seconds), (1, None));
    run(&mut s, r#"note.craft_done "3" "1" "0""#);
    run(&mut s, r#"note.craft_done "4" "0""#);
    assert!(s.own.crafting.is_empty());
    assert_eq!(s.drain_events().count(), 6);

    s.apply(&cache, &Packet::RpcMessage(Box::new(rpc(9, "ForcePositionTo", vec![0; 13]))));
    assert_eq!((s.stats.rpcs, s.stats.errors), (1, 1));
    assert!(s.last_error.is_some());
}
