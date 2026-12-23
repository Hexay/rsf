//! `BaseNetworkable`'s streams: an entity's `Save` as the bytes a snapshot (`_NetworkCache`) or a `.sav`
//! record (`_SaveCache`, `persist::boot_cache`) carries.

use base64::Engine as _;
use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::Entity as ProtoEntity;
use rsf_proto::{Limits, Message};

use super::net_cache;
use super::save::{SaveInfo, save};
use crate::probe::V;
use crate::vector::{Cx, FromProbe, ToWorld, Vector};

/// What a call wrote to its `Stream` param, or the bytes of the stream it returned.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Written(pub Vec<u8>);

impl Written {
    fn base64(&self) -> String {
        base64::engine::general_purpose::STANDARD.encode(&self.0)
    }
}

impl From<Written> for V {
    fn from(w: Written) -> V {
        V::Str(w.base64())
    }
}

impl crate::probe::ProbeArg for Written {
    fn probe_v(&self) -> V {
        V::Str(self.base64())
    }
}

impl FromProbe for Written {
    fn from_probe(cx: &mut Cx, name: &str) -> Result<Self, String> {
        held(cx.v, name)
    }
}

/// What the `Stream` arg `name` held at entry.
fn held(v: &Vector, name: &str) -> Result<Written, String> {
    let b64 = v.args.get(name).and_then(serde_json::Value::as_str).ok_or_else(|| format!("arg {name} not recorded"))?;
    base64::engine::general_purpose::STANDARD.decode(b64).map(Written).map_err(|e| format!("arg {name}: {e}"))
}

impl ToWorld for Written {
    fn put(mut self, _: &mut World, v: &Vector) -> Result<(), String> {
        let written = self.0.split_off(held(v, "stream")?.0.len());
        crate::vector::answers::put_out("stream", Written(written).into());
        Ok(())
    }
}

crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "_NetworkCache",
        read: |w, e| Some(net_cache::live(w, e).map_or(V::Null, |c| Written(c.0.to_vec()).into())),
        set: Some(|w, e, v| {
            let b64 = v.as_str().ok_or("not a stream")?;
            let bytes = base64::engine::general_purpose::STANDARD.decode(b64).map_err(|err| err.to_string())?;
            net_cache::fill(w, e, bytes.into());
            Ok(())
        }),
    }
}

/// port: BaseNetworkable.ToStream — `Save`, then the message's bytes. Its two LogErrors want a message without
/// `baseNetworkable` or `baseEntity`, which ours' `save` always writes.
#[crate::probe::hit]
pub fn to_stream(world: &World, e: Entity, stream: &mut Written, info: SaveInfo) {
    let Some(msg) = save(world, e, info) else { return };
    match msg.to_bytes() {
        Ok(b) => stream.0.extend_from_slice(&b),
        Err(err) => tracing::warn!("entity {e:?} did not encode: {err:?}"),
    }
}

/// port: BaseNetworkable.ToStreamForNetwork — the network cache, filled first when the viewer may use it and it is
/// empty; else a serialization of its own. Oxide's OnEntitySaved edits the message before it is cached.
#[crate::probe::hit]
pub fn to_stream_for_network(world: &mut World, e: Entity, stream: &mut Written, info: SaveInfo) {
    let conn = info.for_connection;
    let viewer = world.get_resource::<super::groups::SubscriberIndex>().and_then(|i| i.0.get(&conn).copied());
    let usable = viewer.is_some_and(|v| net_cache::can_use(world, e, v, conn));
    if let Some(c) = net_cache::live(world, e).filter(|_| usable) {
        stream.0.extend_from_slice(&c.0);
        return;
    }
    if !usable && !crate::plugins::net_hooks::edits_saves() {
        to_stream(world, e, stream, info);
        return;
    }
    let mut out = Written::default();
    to_stream(world, e, &mut out, info);
    if let Some(v) = viewer {
        edit(world, e, v, &mut out);
    }
    stream.0.extend_from_slice(&out.0);
    if usable && !out.0.is_empty() {
        net_cache::fill(world, e, out.0.into());
    }
}

fn edit(world: &mut World, e: Entity, viewer: Entity, out: &mut Written) {
    if !crate::plugins::net_hooks::edits_saves() {
        return;
    }
    let Ok(mut msg) = ProtoEntity::decode(&out.0, Limits::NONE) else { return };
    if crate::plugins::net_hooks::entity_saved(world, e, viewer, &mut msg)
        && let Ok(b) = msg.to_bytes()
    {
        out.0 = b;
    }
}

/// port: BaseNetworkable.GetSaveCache — the `.sav` record built by the last save, until `InvalidateNetworkCache`.
#[crate::probe::hit]
pub fn get_save_cache(world: &mut World, e: Entity) -> Written {
    let out = save_bytes(world, e);
    crate::persist::boot_cache::keep(world, e, &out.0);
    out
}

/// [`get_save_cache`]'s bytes, none kept.
pub fn save_bytes(world: &World, e: Entity) -> Written {
    if let Some(kept) = crate::persist::boot_cache::kept(world, e) {
        return Written(kept.to_vec());
    }
    let clock = world.resource::<crate::sim::SimTime>();
    let mut out = Written::default();
    to_stream(world, e, &mut out, SaveInfo::disk(clock.seconds(), clock.frame));
    out
}
