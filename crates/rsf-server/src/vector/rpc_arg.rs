//! A `deployable::ctx::Rpc` param from a recorded `RPCMessage` arg (`{player, read}`): the sender,
//! vanilla's `this` as the target, the unread stream as the arguments.

use super::{Cx, FromProbe, RpcRead};
use crate::deployable::ctx::Rpc;

impl FromProbe for Rpc<'static> {
    fn from_probe(cx: &mut Cx, name: &str) -> Result<Self, String> {
        let player = cx.rpc_player().flatten().ok_or_else(|| format!("arg {name}: no player"))?;
        let player = cx.entity(player)?;
        let target = cx.host()?;
        // vanilla names the param `msg` or `rpc`: it is the one that is an RPCMessage
        let msg = cx.v.args.iter().find(|(_, a)| a.get("read").is_some());
        // `read` null from `enc` 3 on: a call without a stream (a scenario's of an RPC that reads nothing)
        let args = match msg {
            Some((_, a)) if cx.v.enc >= 3 && a["read"].is_null() => Vec::new(),
            Some((msg, _)) => RpcRead::from_probe(cx, msg)?.0,
            None => return Err(format!("arg {name} not recorded")),
        };
        // leaked: an Rpc borrows its call's bytes, and the bench runs each vector once
        let args: &'static [u8] = args.leak();
        let key: &'static str = cx.v.f.clone().leak();
        Ok(Rpc { player, target, key, args })
    }
}
