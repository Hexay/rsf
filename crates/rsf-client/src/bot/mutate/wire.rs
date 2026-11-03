//! Inventory RPCs with edge fields (`MoveItem`, `ItemCmd`), ticks with edge fields (encoded in the
//! bot's own tick stream), and raw messages a bot never sends otherwise (World, VoiceData, EAC,
//! a second Ready, unknown message ids).

use rsf_net::junk::{JunkRng, proto_fields};
use rsf_net::{MessageType, NetWriter, WIRE_OFFSET};
use rsf_proto::generated::global::{ItemId, NetworkableId, PlayerTick};
use rsf_proto::generated::unityengine::Vector3;
use serde_json::{Value, json};

use super::super::agent::Bot;
use super::super::rng::Rng;
use super::edge::{IdKind, Pools, wrong_id};
use crate::action::ids::ITEM_CMD;
use crate::error::Result;
use crate::inventory::ids::MOVE_ITEM;
use crate::movement::TICK_INTERVAL;

/// `ItemCmd` verbs: ItemMod `RunCommand` names, then junk.
const ITEM_VERBS: [&str; 10] = ["drop", "consume", "unwrap", "study", "upgrade_item", "light", "", "DROP", "nosuchcommand", "drop\0"];

fn pools(bot: &Bot) -> Pools {
    Pools::of(&bot.view(), &bot.board().borrow().gone)
}

/// One of ours most of the time, else a wrong id; with its label.
fn ours_or_wrong(r: &mut Rng, mine: &[u64], p: &Pools, kind: IdKind) -> (u64, &'static str) {
    match r.pick(mine) {
        Some(id) if r.chance(0.6) => (*id, "ours"),
        _ => wrong_id(r, p, kind),
    }
}

/// `PlayerInventory.MoveItem` or `ItemCmd` on our player with edge ids, slots and amounts.
pub async fn item(bot: &mut Bot, r: &mut Rng, seed: u64) -> Result<()> {
    let p = pools(bot);
    let own = p.own;
    let (item, item_note) = ours_or_wrong(r, &p.items, &p, IdKind::Item);
    let mut args = item.to_le_bytes().to_vec();
    let (key, id, detail) = if r.chance(0.6) {
        let (cont, cont_note) = ours_or_wrong(r, &p.containers, &p, IdKind::Container);
        let slot = *r.pick(&[-1i8, -128, 127, 0, 5, 6, 24, 99]).unwrap_or(&-1);
        let amount = *r.pick(&[0u32, 1, u32::MAX, 0x8000_0000, 1000, 65_536]).unwrap_or(&0);
        let modifier = r.edge_int() as i32;
        args.extend(cont.to_le_bytes());
        args.push(slot as u8);
        args.extend(amount.to_le_bytes());
        args.extend(modifier.to_le_bytes());
        let d = json!({"item": [item, item_note], "container": [cont, cont_note], "slot": slot, "amount": amount, "modifier": modifier});
        ("PlayerInventory.MoveItem", MOVE_ITEM, d)
    } else {
        let verb = *r.pick(&ITEM_VERBS).unwrap_or(&"drop");
        let amount = r.edge_int() as i32;
        args.extend((verb.len() as u32).to_le_bytes());
        args.extend(verb.as_bytes());
        args.extend(amount.to_le_bytes());
        ("PlayerInventory.ItemCmd", ITEM_CMD, json!({"item": [item, item_note], "cmd": verb, "amount": amount}))
    };
    let mut detail = detail;
    detail["hex"] = super::hex(&args);
    super::send(bot, (seed, "inventory"), key, detail, own, |c| c.rpc(own, id, args)).await.map(drop)
}

fn edge_vec(r: &mut Rng, around: &Vector3) -> Vector3 {
    let mut f = |base: f32| if r.chance(0.5) { r.edge_f32() } else { base + r.range_f32(-1.0, 1.0) * if r.chance(0.2) { 1000.0 } else { 1.0 } };
    Vector3 { x: f(around.x), y: f(around.y), z: f(around.z) }
}

/// One tick field set to an edge value; its log line.
fn tick_field(t: &mut PlayerTick, r: &mut Rng, p: &Pools) -> String {
    let here = t.position.clone();
    match r.below(9) {
        0 => {
            t.position = edge_vec(r, &here);
            format!("position {:?}", t.position)
        }
        1 => {
            t.eye_pos = edge_vec(r, &here);
            format!("eye_pos {:?}", t.eye_pos)
        }
        2 => {
            let input = t.input_state.get_or_insert_with(Default::default);
            input.aim_angles = edge_vec(r, &Vector3::default());
            input.buttons = r.next_u64() as i32;
            format!("input {:?}", input)
        }
        3 => {
            let ms = t.model_state.get_or_insert_with(Default::default);
            ms.flags = r.next_u64() as i32;
            ms.pose_type = r.edge_int() as i32;
            format!("model flags {} pose {}", ms.flags, ms.pose_type)
        }
        4 => {
            let ms = t.model_state.get_or_insert_with(Default::default);
            ms.water_level = r.edge_f32();
            ms.ducking = r.edge_f32();
            ms.look_dir = edge_vec(r, &Vector3::default());
            format!("model water {:?} ducking {:?} look {:?}", ms.water_level, ms.ducking, ms.look_dir)
        }
        5 => {
            let (id, note) = wrong_id(r, p, IdKind::Item);
            t.active_item = ItemId(id);
            format!("active_item {id} {note}")
        }
        6 => {
            let (id, note) = wrong_id(r, p, IdKind::Entity);
            t.parent_id = NetworkableId(id);
            format!("parent_id {id} {note}")
        }
        7 => {
            t.delta_ms = *r.pick(&[0, 1, u32::MAX, 1 << 31, 100_000]).unwrap_or(&0);
            format!("delta_ms {}", t.delta_ms)
        }
        // Gotcha: `inputState` is a required field; leaving it out fails our own encoder.
        _ => {
            t.input_state = Some(Default::default());
            t.model_state = Some(Default::default());
            "default input/model state".into()
        }
    }
}

/// One extra tick with 1–3 edge fields.
pub async fn tick(bot: &mut Bot, r: &mut Rng, seed: u64) -> Result<()> {
    let p = pools(bot);
    let Some(mut t) = bot.client()?.mover_mut().map(|m| m.build(0, TICK_INTERVAL)) else { return Ok(()) };
    let n = 1 + r.below(3);
    let fields: Vec<String> = (0..n).map(|_| tick_field(&mut t, r, &p)).collect();
    let detail = json!({"fields": fields});
    super::send(bot, (seed, "tick"), "Tick", detail, 0, |c| c.send_tick(&t)).await.map(drop)
}

/// A raw message of a type the game client sends rarely or never once in game.
pub async fn message(bot: &mut Bot, r: &mut Rng, seed: u64) -> Result<()> {
    let (label, packet, note): (&str, Vec<u8>, Value) = match r.below(6) {
        0 => {
            let v = r.edge_int() as i32;
            let mut w = NetWriter::new(MessageType::World);
            w.i32(v).raw(&proto_fields(r, true));
            ("World", w.finish(), json!({"int": v}))
        }
        1 => {
            let n = *r.pick(&[0usize, 1, 8096, 8097, 65_536]).unwrap_or(&0);
            let mut w = NetWriter::new(MessageType::VoiceData);
            w.bytes_with_size(&r.bytes(n));
            ("VoiceData", w.finish(), json!({"bytes": n}))
        }
        2 => {
            let n = r.below(64);
            let mut w = NetWriter::new(MessageType::EAC);
            w.bytes_with_size(&r.bytes(n));
            ("EAC", w.finish(), json!({"bytes": n}))
        }
        3 => {
            let mut w = NetWriter::new(MessageType::Ready);
            w.raw(&proto_fields(r, false));
            ("Ready", w.finish(), json!("second Ready"))
        }
        4 => {
            let mut w = NetWriter::new(MessageType::VoiceData);
            w.u32(u32::MAX).raw(&r.bytes(4));
            ("VoiceData", w.finish(), json!("length u32::MAX"))
        }
        _ => {
            let id = *r.pick(&[29u8, 99, 255 - WIRE_OFFSET]).unwrap_or(&99);
            let mut p = vec![id.wrapping_add(WIRE_OFFSET)];
            let n = r.below(16);
            p.extend(r.bytes(n));
            ("unknown", p, json!({"type": id}))
        }
    };
    let detail = json!({"msg": note, "hex": super::hex(&packet)});
    super::send(bot, (seed, "message"), &format!("msg:{label}"), detail, 0, |c| c.send_packet(packet)).await.map(drop)
}
