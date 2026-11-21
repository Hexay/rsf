//! `EntityFlag_Toggle` / `EntityFlag_ToggleNotify` vectors: the component `this` (a part of its
//! host), the host's flags, the notified parent's type naming the `OnFlagToggled` callee.

use std::collections::HashSet;

use rsf_vectors::check::Observed;
use rsf_vectors::Vector;
use serde_json::{Map, Value};

use super::oracle::Oracle;
use crate::env::{Env, traced};
use crate::signs::{self, Toggle};

pub fn run(v: &Vector, probed: &HashSet<String>) -> Option<Result<Observed, String>> {
    let f = v.f.as_str();
    if !matches!(f, "EntityFlag_Toggle.OnSendNetworkUpdate" | "EntityFlag_Toggle.DoUpdate" | "EntityFlag_ToggleNotify.OnStateToggled") {
        return None;
    }
    Some(build(v).and_then(|(mut t, host, at, flags, parent)| {
        let mut env = Oracle::new(v, probed);
        let mut notify = |env: &mut dyn Env, use_parent: bool, state: bool| {
            let target = if use_parent { parent.clone() } else { Some((host, v.pre.node(host).map(|n| n.ty.clone()).unwrap_or_default())) };
            if let Some((id, ty)) = target
                && matches!(ty.as_str(), "ShutterFrame" | "FlagTogglePhotoFrame")
            {
                traced(env, &format!("{ty}.OnFlagToggled"), id, &[("state", Value::from(state))], |_| ());
            }
        };
        match f {
            "EntityFlag_Toggle.OnSendNetworkUpdate" => signs::on_send_network_update(&mut env, host, &mut t, flags, &mut notify),
            "EntityFlag_Toggle.DoUpdate" => signs::do_update(&mut env, host, &mut t, flags, &mut notify),
            _ => {
                let state = v.args.get("state").and_then(Value::as_bool).ok_or("arg state")?;
                signs::on_state_toggled(&mut env, host, t.notify.ok_or("not a ToggleNotify")?, state, &mut notify);
            }
        }
        let mut o = Observed { calls: env.trace.calls, ..Default::default() };
        let mut m = Map::new();
        m.insert("hasRunOnce".into(), Value::from(t.has_run_once));
        m.insert("lastToggleOn".into(), Value::from(t.last_on));
        o.parts.insert((host, at), m);
        Ok(o)
    }))
}

type Built = (Toggle, u64, String, i32, Option<(u64, String)>);

fn build(v: &Vector) -> Result<Built, String> {
    let this = v.this().ok_or("no this node")?;
    let (host, at) = this.part().ok_or("toggle not located on a host")?;
    let n = |k: &str| this.v.get(k);
    let int = |k: &str| n(k).and_then(Value::as_i64).map(|x| x as i32).ok_or(format!("{k} not recorded"));
    let flag = |k: &str| n(k).and_then(Value::as_bool).ok_or(format!("{k} not recorded"));
    let notify = match this.ty.as_str() {
        "EntityFlag_Toggle" => None,
        "EntityFlag_ToggleNotify" => Some(flag("UseEntityParent")?),
        t => return Err(format!("{t}: a toggle subclass not ported")),
    };
    let t = Toggle {
        flag: int("flag")?,
        any: int("flagCheck")? == 1,
        not_flag: int("notFlag")?,
        run_serverside: flag("runServerside")?,
        notify,
        has_run_once: flag("hasRunOnce")?,
        last_on: flag("lastToggleOn")?,
    };
    let hn = v.pre.node(host).ok_or("host node missing")?;
    let flags = hn.v.get("flags").and_then(Value::as_i64).ok_or("host flags not recorded")? as i32;
    let parent = match hn.v.get("parentEntity.uid").and_then(Value::as_u64).filter(|&p| p != 0) {
        None => None,
        Some(p) => Some((p, v.pre.node(p).ok_or("parent node not recorded")?.ty.clone())),
    };
    Ok((t, host, at.to_owned(), flags, parent))
}
