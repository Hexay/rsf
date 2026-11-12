//! Mailbox vectors: the box node of `pre` with its inventory and InputContainer (the item engine
//! of [`super::bag`]) built, the port run, its flags and both containers after. Engine leaves
//! answer from the vector's recorded callees: `CanBuild`, `DropBox.PlayerBehind`, the base
//! `PlayerOpenLoot`. An `ApartmentMailbox` outside an apartment has no `Room`.

use std::collections::{HashMap, HashSet};

use rsf_vectors::check::Observed;
use rsf_vectors::{Node, Trace, Vector};
use serde_json::{Map, Value};

use super::bag::Bags;
use super::oracle::{Oracle, UNRECORDED};
use crate::env::{Env, Ret};
use crate::mailbox::{self, Kind, Mailbox, MailboxDef, MailboxEnv, flags};

const KNOWN: [&str; 12] = [
    "Mailbox.RPC_Submit", "Mailbox.SubmitInputItems", "Mailbox.PlayerIsOwner", "DropBox.PlayerIsOwner",
    "ApartmentMailbox.PlayerIsOwner", "Mailbox.PlayerStoppedLooting", "Mailbox.PlayerOpenLoot",
    "Mailbox.CanOpenLootPanel", "Mailbox.IsFull", "Mailbox.HasFreeSpace", "Mailbox.MarkFull",
    "Mailbox.OnItemAddedOrRemoved",
];

const INV: &str = "inventory";
const INPUT: &str = "InputContainer";

pub fn run(v: &Vector, probed: &HashSet<String>) -> Option<Result<Observed, String>> {
    if !KNOWN.contains(&v.f.as_str()) && v.f != "Mailbox.ItemFilter" {
        return None;
    }
    let id = v.ent?;
    let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| -> Result<Observed, String> {
        let mut env = MailOracle::new(v, probed, id)?;
        let ret = call(&mut env, v)?;
        Ok(env.observe(ret))
    }));
    Some(match run {
        Ok(r) => r,
        Err(e) => match e.downcast_ref::<String>() {
            Some(m) if m.starts_with(UNRECORDED) => Err(m.clone()),
            _ => std::panic::resume_unwind(e),
        },
    })
}

fn kind_of(ty: &str) -> Result<Kind, String> {
    Ok(match ty {
        "Mailbox" => Kind::Mailbox,
        "DropBox" => Kind::DropBox,
        "ApartmentMailbox" => Kind::ApartmentMailbox,
        t => return Err(format!("not a mailbox: {t}")),
    })
}

fn mailbox_of(n: &Node) -> Result<Mailbox, String> {
    let b = |k: &str| n.v.get(k).and_then(Value::as_bool).unwrap_or(false);
    let allowed = n.v.get("allowedItems.*.itemid").and_then(Value::as_array);
    Ok(Mailbox {
        id: n.id.ok_or("node id")?,
        kind: kind_of(&n.ty)?,
        flags: n.v.get("flags").and_then(Value::as_i64).unwrap_or(0) as i32,
        def: MailboxDef {
            should_mark_as_full: b("shouldMarkAsFull"),
            auto_submit_when_closed: b("autoSubmitWhenClosed"),
            allowed_items: allowed.into_iter().flatten().filter_map(Value::as_i64).map(|x| x as i32).collect(),
            owner_panel: n.v.get("ownerPanel").and_then(Value::as_str).unwrap_or_default().to_owned(),
        },
    })
}

/// A player param's (net id, SteamID) from `<name>` / `<name>.UserIDString`; the SteamID (only an
/// apartment's room reads it) is 0 when not watched.
fn player(v: &Vector, name: &str) -> Result<(u64, u64), String> {
    let id = v.args.get(name).and_then(Value::as_u64).ok_or_else(|| format!("{UNRECORDED}{name}"))?;
    let user = v.args.get(&format!("{name}.UserIDString")).and_then(Value::as_str).and_then(|s| s.parse().ok());
    Ok((id, user.unwrap_or(0)))
}

fn str_arg<'a>(v: &'a Vector, name: &str) -> Result<&'a str, String> {
    v.args.get(name).and_then(Value::as_str).ok_or_else(|| format!("arg {name}"))
}

fn call(env: &mut MailOracle, v: &Vector) -> Result<Option<Value>, String> {
    let mut m = env.m.clone();
    let ret = match v.f.as_str() {
        "Mailbox.RPC_Submit" => {
            mailbox::rpc_submit(env, &mut m, player(v, "msg.player")?);
            None
        }
        "Mailbox.SubmitInputItems" => {
            let from = player(v, "fromPlayer").ok();
            mailbox::submit_input_items(env, &mut m, from);
            None
        }
        "Mailbox.PlayerStoppedLooting" => {
            mailbox::player_stopped_looting(env, &mut m, player(v, "player")?);
            None
        }
        "Mailbox.MarkFull" => {
            let full = v.args.get("full").and_then(Value::as_bool).ok_or("arg full")?;
            mailbox::mark_full(env, &mut m, full);
            None
        }
        "Mailbox.OnItemAddedOrRemoved" => {
            let added = v.args.get("added").and_then(Value::as_bool).ok_or("arg added")?;
            mailbox::on_item_added_or_removed(env, &mut m, added);
            None
        }
        f if f.ends_with(".PlayerIsOwner") => mailbox::player_is_owner(env, &m, player(v, "player")?).ret(),
        "Mailbox.PlayerOpenLoot" => mailbox::player_open_loot(env, &mut m, player(v, "player")?, str_arg(v, "panelToOpen")?).ret(),
        "Mailbox.CanOpenLootPanel" => mailbox::can_open_loot_panel(env, &m, player(v, "player")?, str_arg(v, "panelName")?).ret(),
        "Mailbox.IsFull" => mailbox::is_full(env, &m).ret(),
        "Mailbox.HasFreeSpace" => mailbox::has_free_space(env, &m).ret(),
        "Mailbox.ItemFilter" => {
            let itemid = v.args.get("item.info.itemid").and_then(Value::as_i64).ok_or("arg item.info.itemid")? as i32;
            let slot = v.args.get("targetSlot").and_then(Value::as_i64).unwrap_or(-1) as i32;
            match mailbox::item_filter(env, &m, itemid, slot) {
                Some(b) => Some(Value::Bool(b)),
                None => return Err(format!("{UNRECORDED}StorageContainer.ItemFilter")),
            }
        }
        f => return Err(format!("not ported: {f}")),
    };
    env.m = m;
    Ok(ret)
}

struct MailOracle<'a> {
    o: Oracle<'a>,
    v: &'a Vector,
    m: Mailbox,
    bags: Bags,
    uids: HashMap<u64, u64>,
}

impl<'a> MailOracle<'a> {
    fn new(v: &'a Vector, probed: &HashSet<String>, id: u64) -> Result<Self, String> {
        let n = v.pre.node(id).ok_or("no this node")?;
        let mut bags = Bags::default();
        let mut uids = HashMap::new();
        for prefix in [INV, INPUT] {
            let cap = n.v.get(&format!("{prefix}.capacity")).and_then(Value::as_i64).ok_or("capacity")? as i32;
            bags.read(n, prefix, cap)?;
            let recorded = n.v.get(&format!("{prefix}.itemList.*.uid")).and_then(Value::as_array);
            if let (Some(bag), Some(r)) = (n.id.and_then(|id| bags.map.get(&(id, prefix))), recorded) {
                uids.extend(bag.items.iter().zip(r).filter_map(|(i, u)| Some((i.uid, u.as_u64()?))));
            }
        }
        Ok(Self { o: Oracle::new(v, probed), v, m: mailbox_of(n)?, bags, uids })
    }

    /// The bag's items' recorded uids (the item engine numbers its own).
    fn write_uids(&self, n: &Node, prefix: &'static str, out: &mut Map<String, Value>) {
        let k = format!("{prefix}.itemList.*.uid");
        if let (Some(bag), true) = (self.bag(prefix), n.v.get(&k).is_some_and(|v| !v.is_null())) {
            out.insert(k, Value::Array(bag.items.iter().map(|i| Value::from(self.uids.get(&i.uid).copied().unwrap_or(0))).collect()));
        }
    }

    fn bag(&self, prefix: &'static str) -> Option<&super::bag::Bag> {
        self.bags.map.get(&(self.m.id, prefix))
    }

    fn slot(&self, prefix: &'static str, slot: i32) -> Option<(u64, i32)> {
        self.bag(prefix)?.items.iter().find(|i| i.position == slot).map(|i| (i.uid, i.itemid))
    }

    fn recorded(&mut self, f: &str) -> bool {
        match self.o.answer(f).and_then(|v| v.as_bool()) {
            Some(b) => b,
            None => std::panic::panic_any(format!("{UNRECORDED}{f}")),
        }
    }

    fn observe(mut self, ret: Option<Value>) -> Observed {
        let mut o = Observed { ret, calls: std::mem::take(&mut self.o.trace.calls), ..Default::default() };
        let mut out = Map::new();
        out.insert("flags".into(), Value::from(self.m.flags));
        if let Some(n) = self.v.post.node(self.m.id) {
            for prefix in [INV, INPUT] {
                self.bags.write(n, prefix, &mut out);
                self.write_uids(n, prefix, &mut out);
            }
        }
        o.nodes.insert(self.m.id, out);
        // Item.Drop's world item is the engine's
        if self.v.f != "Mailbox.PlayerStoppedLooting" {
            o.rng = self.v.pre.rng.map(|s| s.map(i64::from));
        }
        o
    }
}

impl Env for MailOracle<'_> {
    fn can_build(&mut self, _player: u64) -> bool {
        self.recorded("BasePlayer.CanBuild")
    }

    fn trace(&mut self) -> Option<&mut Trace> {
        Some(&mut self.o.trace)
    }

    fn answer(&mut self, f: &str) -> Option<Value> {
        self.o.answer(f)
    }
}

impl MailboxEnv for MailOracle<'_> {
    fn inventory_full(&mut self, _m: &Mailbox) -> bool {
        self.bag(INV).is_some_and(|b| b.items.len() as i32 >= b.cap)
    }

    fn input_capacity(&mut self, _m: &Mailbox) -> i32 {
        self.bag(INPUT).map_or(0, |b| b.cap)
    }

    fn input_slot(&mut self, _m: &Mailbox, slot: i32) -> Option<(u64, i32)> {
        self.slot(INPUT, slot)
    }

    fn inventory_slot(&mut self, _m: &Mailbox, slot: i32) -> Option<u64> {
        self.slot(INV, slot).map(|s| s.0)
    }

    fn move_to_inventory(&mut self, m: &Mailbox, uid: u64) -> bool {
        let Some(item) = self.bags.take(uid) else { return false };
        let (pos, amount) = (item.position, item.amount);
        match self.bags.move_to(item, (m.id, INV)) {
            Ok(()) => true,
            Err(mut back) => {
                let moved = back.amount < amount;
                back.position = pos;
                if let Some(b) = self.bags.map.get_mut(&(m.id, INPUT)) {
                    b.items.push(back);
                }
                moved
            }
        }
    }

    fn drop_item(&mut self, _m: &Mailbox, uid: u64) {
        self.bags.take(uid);
    }

    fn drop_sound(&mut self, _m: &Mailbox) {}

    fn give_achievement(&mut self, _player: u64, _name: &str) {}

    fn player_behind(&mut self, _m: &Mailbox, _player: u64) -> bool {
        self.recorded("DropBox.PlayerBehind")
    }

    fn room_authed(&mut self, _m: &Mailbox, _user: u64) -> Option<bool> {
        None
    }

    fn set_flag(&mut self, _m: &Mailbox, _flag: i32, _on: bool) {}

    fn send_network_update(&mut self, _m: &Mailbox) {}

    fn base_stopped_looting(&mut self, m: &mut Mailbox, _player: u64) {
        m.flags &= !flags::OPEN;
    }

    fn base_can_open_loot_panel(&mut self, _m: &Mailbox, _player: u64, _panel: &str) -> bool {
        true
    }

    fn base_player_open_loot(&mut self, m: &mut Mailbox, _player: u64, _panel: &str) -> bool {
        let opened = self.recorded("StorageContainer.PlayerOpenLoot");
        if opened {
            m.flags |= flags::OPEN;
        }
        opened
    }
}
