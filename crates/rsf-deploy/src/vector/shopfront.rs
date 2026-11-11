//! Shop front vectors: the trade state (flags, both sides' lock flags, traders, invokes) from the
//! shop front node, the port run, the same fields after. A swap with items on either side is
//! skipped: the containers' item hooks (each re-entering `ResetTrade`) are the engine's.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use rsf_vectors::check::Observed;
use rsf_vectors::format::f32_of;
use rsf_vectors::{Node, Trace, Vector};
use serde_json::{Map, Value};

use super::oracle::{Oracle, UNRECORDED};
use super::vending_env::skip;
use crate::env::{Env, Ret};
use crate::vending::shopfront::{self as sf, ShopEnv, ShopFront};

const KNOWN: [&str; 10] = [
    "ShopFront.AcceptClicked", "ShopFront.CancelClicked", "ShopFront.CompleteTrade", "ShopFront.ResetTrade",
    "ShopFront.IsTradingPlayer", "ShopFront.IsPlayerVendor", "ShopFront.IsPlayerCustomer", "ShopFront.LootEligable",
    "ShopFront.PlayerInVendorPos", "ShopFront.PlayerInCustomerPos",
];

/// The prefab's `maxUseAngle` (27, every shop front prefab).
const MAX_USE_ANGLE: f32 = 27.0;

struct ShopOracle<'a> {
    o: Oracle<'a>,
    v: &'a Vector,
    inv: BTreeMap<u64, BTreeSet<String>>,
}

fn pos(n: &Node) -> Option<[f32; 3]> {
    let a = n.v.get("transform.position")?.as_array()?;
    Some([f32_of(a.first()?)?, f32_of(a.get(1)?)?, f32_of(a.get(2)?)?])
}

impl Env for ShopOracle<'_> {
    fn can_build(&mut self, _player: u64) -> bool {
        skip("BasePlayer.CanBuild")
    }

    fn trace(&mut self) -> Option<&mut Trace> {
        Some(&mut self.o.trace)
    }

    fn answer(&mut self, f: &str) -> Option<Value> {
        self.o.answer(f)
    }
}

impl ShopEnv for ShopOracle<'_> {
    /// `transform.right` taken as +x: the scenario spawns shop fronts unrotated (rotation is not
    /// recorded).
    fn right_dot(&mut self, s: u64, player: u64) -> f32 {
        let (Some(a), Some(b)) = (self.v.pre.node(s).and_then(pos), self.v.pre.node(player).and_then(pos)) else { skip("positions") };
        let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let mag = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        if mag > 1e-5 { d[0] / mag } else { 0.0 }
    }

    fn invoke(&mut self, ent: u64, method: &'static str, _delay: f32) {
        self.inv.entry(ent).or_default().insert(method.into());
    }

    fn cancel_invoke(&mut self, ent: u64, method: &'static str) {
        if let Some(s) = self.inv.get_mut(&ent) {
            s.remove(method);
        }
    }

    fn slot(&mut self, _s: u64, _customer: bool, _slot: i32) -> Option<u64> {
        None
    }

    fn give(&mut self, _player: u64, _s: u64, _customer: bool, _uid: u64) {
        skip("shop front swap")
    }
}

pub fn run(v: &Vector, probed: &HashSet<String>) -> Option<Result<Observed, String>> {
    if !KNOWN.contains(&v.f.as_str()) {
        return None;
    }
    let mut env = ShopOracle {
        o: Oracle::new(v, probed),
        v,
        inv: v.pre.nodes.iter().filter_map(|n| Some((n.id?, n.inv.iter().flatten().cloned().collect()))).collect(),
    };
    let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| call(&mut env, v)));
    Some(run.unwrap_or_else(|e| match e.downcast_ref::<String>() {
        Some(m) if m.starts_with(UNRECORDED) => Err(m.clone()),
        _ => std::panic::resume_unwind(e),
    }))
}

fn int(n: &Node, k: &str) -> Result<i64, String> {
    n.v.get(k).and_then(Value::as_i64).ok_or_else(|| format!("{k} not recorded"))
}

fn trader(n: &Node, k: &str) -> Option<u64> {
    n.v.get(k).and_then(Value::as_u64).filter(|&x| x != 0)
}

fn empty(n: &Node, k: &str) -> bool {
    n.v.get(&format!("{k}.itemList.*.info.itemid")).and_then(Value::as_array).is_some_and(Vec::is_empty)
}

fn call(env: &mut ShopOracle, v: &Vector) -> Result<Observed, String> {
    let n = v.this().ok_or("no this node")?;
    let mut s = ShopFront {
        id: n.id.ok_or("node id")?,
        flags: int(n, "flags")? as i32,
        vendor: trader(n, "vendorPlayer"),
        customer: trader(n, "customerPlayer"),
        vendor_inv_flags: int(n, "inventory.flags")? as i32,
        customer_inv_flags: int(n, "customerInventory.flags")? as i32,
        capacity: int(n, "inventory.capacity")? as i32,
        angle_dot: 1.0 - MAX_USE_ANGLE / 90.0,
    };
    let arg = v.args.get("player").and_then(Value::as_u64);
    // an RPCMessage argument is not recorded: its player is the first callee's
    let rpc_player = || v.calls.first().and_then(|c| c.args.get("player")).and_then(Value::as_u64);
    let player = || arg.ok_or_else(|| "arg player".to_string());
    let ret = match v.f.as_str() {
        "ShopFront.AcceptClicked" => {
            sf::accept_clicked(env, &mut s, rpc_player());
            None
        }
        "ShopFront.CancelClicked" => {
            sf::cancel_clicked(env, &mut s, rpc_player());
            None
        }
        "ShopFront.CompleteTrade" => {
            if !(empty(n, "inventory") && empty(n, "customerInventory")) {
                return Err(format!("{UNRECORDED}shop front swap"));
            }
            sf::complete_trade(env, &mut s);
            None
        }
        "ShopFront.ResetTrade" => {
            sf::reset_trade(env, &mut s);
            None
        }
        "ShopFront.IsTradingPlayer" => sf::is_trading_player(env, &s, arg).ret(),
        "ShopFront.IsPlayerVendor" => sf::is_player_vendor(env, &s, arg).ret(),
        "ShopFront.IsPlayerCustomer" => sf::is_player_customer(env, &s, arg).ret(),
        "ShopFront.LootEligable" => sf::loot_eligable(env, &s, arg).ret(),
        "ShopFront.PlayerInVendorPos" => sf::player_in_vendor_pos(env, &s, player()?).ret(),
        "ShopFront.PlayerInCustomerPos" => sf::player_in_customer_pos(env, &s, player()?).ret(),
        f => return Err(format!("not ported: {f}")),
    };
    let mut f = Map::new();
    f.insert("flags".into(), Value::from(s.flags));
    f.insert("inventory.flags".into(), Value::from(s.vendor_inv_flags));
    f.insert("customerInventory.flags".into(), Value::from(s.customer_inv_flags));
    f.insert("vendorPlayer".into(), Value::from(s.vendor));
    f.insert("customerPlayer".into(), Value::from(s.customer));
    let mut o = Observed { ret, calls: std::mem::take(&mut env.o.trace.calls), ..Default::default() };
    o.nodes.insert(s.id, f);
    if n.inv.is_some() {
        o.inv.insert(s.id, env.inv.get(&s.id).map(|x| x.iter().cloned().collect()).unwrap_or_default());
    }
    Ok(o)
}
