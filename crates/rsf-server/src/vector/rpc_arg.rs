//! A `deployable::ctx::Rpc` param from a recorded `RPCMessage` arg (`{player, read}`): the sender,
//! vanilla's `this` as the target, the unread stream as the arguments.

use super::{Cx, FromProbe, RpcRead};
use crate::deployable::ctx::Rpc;

impl FromProbe for Rpc<'static> {
    fn from_probe(cx: &mut Cx, name: &str) -> Result<Self, String> {
        let player = cx.rpc_player().flatten().ok_or_else(|| format!("arg {name}: no player"))?;
        let player = cx.entity(player)?;
        let target = cx.host()?;
        // leaked: an Rpc borrows its call's bytes, and the bench runs each vector once
        let args: &'static [u8] = RpcRead::from_probe(cx, name)?.0.leak();
        let key: &'static str = cx.v.f.clone().leak();
        Ok(Rpc { player, target, key, args })
    }
}
