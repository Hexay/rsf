//! CCTV vectors: the camera (`this`) from `pre`, the port, its `rcIdentifier` after.

use std::collections::HashSet;

use rsf_vectors::Vector;
use rsf_vectors::check::Observed;
use serde_json::{Map, Value};

use super::oracle::{Oracle, UNRECORDED};
use crate::cctv::{self, Camera};
use crate::env::{Env, Ret};

const FNS: [&str; 4] = [
    "PoweredRemoteControlEntity.SetID",
    "PoweredRemoteControlEntity.UpdateIdentifier",
    "PoweredRemoteControlEntity.CanChangeID",
    "ComputerStation.IsValidIdentifier",
];

pub fn run(v: &Vector, probed: &HashSet<String>) -> Option<Result<Observed, String>> {
    if !FNS.contains(&v.f.as_str()) {
        return None;
    }
    let mut cam = match camera(v) {
        Ok(c) => c,
        Err(e) => return Some(Err(e)),
    };
    let mut env = Oracle::new(v, probed);
    let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| call(&mut env, v, &mut cam)));
    let ret = match run {
        Ok(r) => r,
        Err(e) => match e.downcast_ref::<String>() {
            Some(m) if m.starts_with(UNRECORDED) => return Some(Err(m.clone())),
            _ => std::panic::resume_unwind(e),
        },
    };
    Some(ret.map(|ret| {
        let mut o = Observed { ret, calls: env.trace.calls, ..Default::default() };
        if v.ent.is_some() {
            let mut m = Map::new();
            m.insert("rcIdentifier".into(), Value::from(cam.identifier.clone()));
            o.nodes.insert(cam.id, m);
        }
        o
    }))
}

/// SetID's env: `IDInUse` sits under UpdateIdentifier (not a direct callee), so it is read off the
/// outcome (the identifier after ≠ newID); UpdateIdentifier's own vectors check it for real.
struct SetIdEnv<'a, 'b> {
    o: &'a mut Oracle<'b>,
    in_use: bool,
}

impl Env for SetIdEnv<'_, '_> {
    fn can_build(&mut self, player: u64) -> bool {
        self.o.can_build(player)
    }

    fn is_building_authed(&mut self, player: u64) -> bool {
        self.o.is_building_authed(player)
    }

    fn id_in_use(&mut self, _id: &str) -> bool {
        self.in_use
    }

    fn trace(&mut self) -> Option<&mut rsf_vectors::Trace> {
        self.o.trace()
    }

    fn answer(&mut self, f: &str) -> Option<Value> {
        self.o.answer(f)
    }
}

fn call(env: &mut Oracle, v: &Vector, cam: &mut Camera) -> Result<Option<Value>, String> {
    let s = |k: &str| v.args.get(k).and_then(Value::as_str).map(str::to_owned).ok_or(format!("arg {k}"));
    let player = || v.args.get("player").and_then(Value::as_u64).ok_or("arg player".to_string());
    Ok(match v.f.as_str() {
        "PoweredRemoteControlEntity.SetID" => {
            let bypass = v.args.get("bypassChecks").and_then(Value::as_bool).unwrap_or(false);
            let new = s("newID")?;
            let after = v.post.node(cam.id).and_then(|n| n.v.get("rcIdentifier")).and_then(Value::as_str).unwrap_or(&cam.identifier).to_owned();
            let mut env = SetIdEnv { o: env, in_use: after != new };
            cctv::set_id(&mut env, cam, player()?, &s("oldID")?, &new, bypass);
            None
        }
        "PoweredRemoteControlEntity.UpdateIdentifier" => {
            cctv::update_identifier(env, cam, &s("newID")?);
            None
        }
        "PoweredRemoteControlEntity.CanChangeID" => cctv::can_change_id(env, cam, player()?).ret(),
        _ => cctv::is_valid_identifier(env, &s("str")?).ret(),
    })
}

fn camera(v: &Vector) -> Result<Camera, String> {
    let Some(id) = v.ent else { return Ok(Camera::default()) };
    let this = v.this().ok_or("no this node")?;
    Ok(Camera {
        id,
        identifier: this.v.get("rcIdentifier").and_then(Value::as_str).ok_or("rcIdentifier not recorded")?.to_owned(),
        is_static: this.v.get("isStatic").and_then(Value::as_bool).unwrap_or(false),
    })
}
