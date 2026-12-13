//! Client-sent builders against what real clients sent: fixed packets copied from the captures
//! (numbers only), and every matching packet of the local captures, byte for byte.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;

use md5::{Digest, Md5};
use rsf_client::msg::console::split;
use rsf_client::msg::report::captures;
use rsf_client::msg::send::{CALLS, Call, Command, ids};
use rsf_net::tap::{Line, parse_line};
use rsf_net::{Direction, NetReader, Packet};

fn manifest_hash(name: &str) -> u32 {
    let d = Md5::digest(name.to_lowercase().as_bytes());
    u32::from_le_bytes([d[0], d[1], d[2], d[3]])
}

#[test]
fn ids_are_the_pooled_hashes_of_the_handler_names() {
    for (handler, id) in CALLS {
        let name = handler.rsplit('.').next().unwrap();
        assert_eq!(manifest_hash(name), *id, "{handler}");
    }
}

/// The arguments of a captured RPC read back into the builder's fields.
fn call_from(id: u32, args: &[u8]) -> Option<Call> {
    let mut r = NetReader::new(args);
    Some(match id {
        ids::MOVE_ITEM => {
            let call = Call::MoveItem { item: r.u64().ok()?, container: r.u64().ok()?, slot: r.i8().ok()?, amount: r.u32().ok()? };
            // The trailing split modifier: the builder always sends 0.
            (r.i32().ok()? == 0).then_some(call)?
        }
        ids::ITEM_CMD => Call::ItemCmd { item: r.u64().ok()?, command: r.string().ok()?, amount: r.i32().ok()? },
        ids::PICKUP => Call::Pickup,
        ids::RPC_OPEN_LOOT => Call::OpenLoot,
        ids::RPC_LOOT_PLAYER => Call::LootPlayer,
        ids::RPC_LOOT_CORPSE => Call::LootCorpse,
        ids::RPC_OPEN_DOOR => Call::OpenDoor,
        ids::RPC_CLOSE_DOOR => Call::CloseDoor,
        ids::RPC_KNOCK_DOOR => Call::KnockDoor,
        ids::RPC_ASSIST => Call::Assist,
        ids::REQUEST_RESPAWN_INFORMATION => Call::RequestRespawnInformation,
        ids::BROADCAST_SIGNAL_FROM_CLIENT => Call::Signal { signal: r.i32().ok()?, arg: r.string().ok()? },
        ids::ON_PLAYER_LANDED => Call::Landed { velocity: r.f32().ok()? },
        ids::CLIENT_LOADING_COMPLETE => Call::LoadingComplete,
        ids::CLIENT_KEEP_CONNECTION_ALIVE => Call::KeepAlive,
        _ => return None,
    })
}

fn command_from(line: &str) -> Option<Command> {
    let (name, args) = split(line);
    let num = |i: usize| args.get(i).and_then(|a| a.parse::<u64>().ok());
    Some(match name.as_str() {
        "craft.add" => Command::CraftAdd {
            item: args.first()?.parse().ok()?,
            amount: args.get(1)?.parse().ok()?,
            skin: num(2)?,
            up_to: args.get(3)? == "True",
            attachment: num(4)?,
        },
        "craft.canceltask" => Command::CraftCancel { task: args.first()?.parse().ok()? },
        "chat.say" => Command::Chat(args.first()?.clone()),
        "chat.teamsay" => Command::TeamChat(args.first()?.clone()),
        "respawn" => Command::Respawn,
        "inventory.endloot" => Command::EndLoot,
        _ => return None,
    })
}

fn hex(s: &str) -> Vec<u8> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

/// Real-client packets from out/tap/25675327-realclient and w5-vanilla (argument bytes only).
#[test]
fn fixed_packets_rebuild_byte_exact() {
    for (id, args) in [
        (ids::MOVE_ITEM, "76130000000000007113000000000000000000000000000000"),
        (ids::BROADCAST_SIGNAL_FROM_CLIENT, "0400000000000000"),
        (ids::ON_PLAYER_LANDED, "68a803c1"),
        (ids::PICKUP, ""),
        (ids::REQUEST_RESPAWN_INFORMATION, ""),
        (ids::CLIENT_LOADING_COMPLETE, ""),
    ] {
        let args = hex(args);
        let call = call_from(id, &args).expect("a builder for the id");
        assert_eq!(call.name_id(), id);
        assert_eq!(call.args(), args, "{call:?}");
    }
    let line = r#"craft.add "1525520776" "1" "0" "True" "0""#;
    assert_eq!(command_from(line).unwrap().line(), line);
    assert_eq!(Command::Chat(r#"say "hi""#.into()).line(), r#"chat.say "say \"hi\"""#);
}

#[test]
fn captured_client_packets_rebuild_byte_exact() {
    let found = captures(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../out/tap"));
    if found.is_empty() {
        println!("msg send: SKIPPED, no captures under out/tap");
        return;
    }
    let (mut rebuilt, mut other) = (0u64, 0u64);
    for path in &found {
        for line in BufReader::new(File::open(path).unwrap()).lines() {
            let Ok(Line::Packet(rec)) = parse_line(&line.unwrap()) else { continue };
            if rec.dir != "in" {
                continue;
            }
            match Packet::decode(Direction::ClientToServer, &rec.raw) {
                Ok(Packet::RpcMessage(m)) => match call_from(m.name_id, &m.args) {
                    Some(call) => {
                        assert_eq!(call.packet(m.entity).unwrap(), rec.raw, "{call:?}");
                        rebuilt += 1;
                    }
                    None => other += 1,
                },
                Ok(Packet::ConsoleCommandC2S(c)) => match command_from(&c.0) {
                    Some(command) => {
                        assert_eq!(command.line(), c.0);
                        rebuilt += 1;
                    }
                    None => other += 1,
                },
                _ => {}
            }
        }
    }
    println!("msg send: {rebuilt} client packets rebuilt byte-exact, {other} without a builder");
    assert!(rebuilt > 0);
}
