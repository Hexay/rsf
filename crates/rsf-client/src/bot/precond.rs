//! Guard-driven preconditions (surface.json `guards` = vanilla's `RPC_Server` conditionals):
//! which targets can pass a call's ownership and mount guards, and the seat a `FromMounted` call
//! needs, taken before the call and left after it.

use rsf_net::Vector3;
use serde_json::json;

use super::agent::Bot;
use super::surface::RpcEntry;
use super::truth::Truth;
use super::view::{Near, View};
use crate::error::Result;

const MOUNTABLE: &str = "BaseMountable";

/// `FromOwner`: us, an entity parented to us, or one parented to such a child (a weapon's mod).
fn owned(v: &View, t: &Near) -> bool {
    t.id == v.own_id
        || t.parent == v.own_id
        || (t.parent != 0 && v.near.iter().any(|p| p.id == t.parent && p.parent == v.own_id))
}

/// `IsActiveItem`: us, or a held entity of ours (`run_rpc` makes its item the active one).
fn held(v: &View, t: &Near) -> bool {
    t.id == v.own_id || t.parent == v.own_id
}

/// The mountable `FromMounted` checks for `t`: `t` itself, else its parent.
pub fn mountable_of(truth: &Truth, v: &View, t: &Near) -> Option<Near> {
    if truth.is(t.prefab, MOUNTABLE) {
        return Some(t.clone());
    }
    v.near.iter().find(|p| t.parent != 0 && p.id == t.parent && truth.is(p.prefab, MOUNTABLE)).cloned()
}

/// Whether a call of `e` at `t` can pass its ownership and mount guards from this state.
pub fn fits(e: &RpcEntry, truth: &Truth, v: &View, t: &Near) -> bool {
    let mountable = || mountable_of(truth, v, t).is_some();
    (!e.has_guard("FromOwner") || owned(v, t))
        && (!e.has_guard("IsActiveItem") || held(v, t))
        && (!e.has_guard("FromMounted") || mountable())
        && (!e.has_guard("FromOwnerOrMounted") || owned(v, t) || mountable())
}

/// Whether the call must be made seated on `t`'s mountable.
pub fn needs_mount(e: &RpcEntry, v: &View, t: &Near) -> bool {
    e.has_guard("FromMounted") || (e.has_guard("FromOwnerOrMounted") && !owned(v, t))
}

/// Sits on the mountable `t`'s guard checks (walking up to it first); true once seated there.
pub async fn mount(bot: &mut Bot, t: &Near) -> Result<bool> {
    let v = bot.view();
    let Some(m) = mountable_of(&bot.sh.truth, &v, t) else { return Ok(false) };
    if v.mounted == m.id {
        return Ok(true);
    }
    dismount(bot).await?;
    if m.dist > 2.0 && !bot.go_to(&m.pos, 1.2).await? {
        return Ok(false);
    }
    bot.face(&Vector3 { y: m.pos.y + 0.5, ..m.pos.clone() })?;
    let Some(id) = bot.sh.surface.rpc_by_name("RPC_WantsMount").map(|e| e.id) else { return Ok(false) };
    bot.rpc_named(("BaseMountable", "RPC_WantsMount", id), m.id, Vec::new(), json!([]), 900).await?;
    Ok(bot.view().mounted != 0)
}

/// Gets off whatever we sit on; the mover follows the server's dismount position.
pub async fn dismount(bot: &mut Bot) -> Result<()> {
    let seat = bot.view().mounted;
    if seat == 0 || !bot.connected() {
        return Ok(());
    }
    let Some(id) = bot.sh.surface.rpc_by_name("RPC_WantsDismount").map(|e| e.id) else { return Ok(()) };
    let seen = bot.client()?.corrections();
    bot.rpc_named(("BaseMountable", "RPC_WantsDismount", id), seat, Vec::new(), json!([]), 900).await?;
    if bot.view().mounted == 0 && bot.client()?.corrections() == seen {
        bot.resync()?;
    }
    Ok(())
}
