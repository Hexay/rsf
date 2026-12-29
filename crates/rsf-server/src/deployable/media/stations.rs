//! A boom box's radio station, and the stations it may be set to.

use bevy_ecs::prelude::{Component, Entity, World};
use rsf_proto::generated::protobuf::Entity as ProtoEntity;

use crate::conn::convars::ConsoleVars;
use crate::deployable::ctx;
use crate::entity::saved::Restored;

/// `BoomBox` state beyond flags (`Volume` is a sync var: `sound::volume`).
#[derive(Component, Debug, Clone)]
pub struct BoomBox {
    pub radio_ip: String,
    pub assigned_by: u64,
}

impl Default for BoomBox {
    fn default() -> Self {
        Self { radio_ip: "rustradio.facepunch.com".into(), assigned_by: 0 }
    }
}

/// port: BoomBox.Load
#[crate::probe::hit(vector = super::vector_fields::load)]
fn load(record: &ProtoEntity) -> Option<BoomBox> {
    let b = record.boom_box.as_deref()?;
    Some(BoomBox { radio_ip: b.radio_ip.clone().unwrap_or_default(), assigned_by: b.assigned_radio_by })
}

/// The entity's `BoomBox`, `None` for a class without one.
pub(super) fn boom_box(world: &World, e: Entity) -> Option<BoomBox> {
    if !["DeployableBoomBox", "HeldBoomBox", "ModularCarRadio"].iter().any(|c| ctx::is(world, e, c)) {
        return None;
    }
    let loaded = || load(&world.get::<Restored>(e)?.0);
    world.get::<BoomBox>(e).cloned().or_else(loaded).or_else(|| Some(BoomBox::default()))
}

/// A loaded held box's station: its `Restored` does not stay (`persist::rehydrate::held`).
pub fn load_held(world: &mut World, e: Entity, record: &ProtoEntity) {
    if let Some(b) = load(record) {
        world.entity_mut(e).insert(b);
    }
}

/// port: BoomBox.IsStationValid
/// TODO(exact): the manifest's `RadioStations` and the game's built-in playlists are not in our data.
#[crate::probe::hit]
pub fn is_station_valid(world: &World, url: &str) -> bool {
    let list = world.get_resource::<ConsoleVars>().and_then(|v| v.get("boombox.serverurllist"));
    parse_server_url_list(list.unwrap_or_default()).iter().any(|s| s.1 == url)
}

/// port: BoomBox.ParseServerUrlList — (name, url) of `boombox.serverurllist`: none when a url is
/// missing, the first of two with one name. Vanilla's cache of the last list changes nothing.
#[crate::probe::hit(vector = super::vector_fields::parse_list)]
pub(super) fn parse_server_url_list(list: &str) -> Vec<(String, String)> {
    let parts: Vec<&str> = if list.is_empty() { Vec::new() } else { list.split(',').collect() };
    let mut out: Vec<(String, String)> = Vec::new();
    let (stations, []) = parts.as_chunks::<2>() else { return out };
    for [name, url] in stations {
        if !out.iter().any(|s| s.0 == *name) {
            out.push(((*name).to_owned(), (*url).to_owned()));
        }
    }
    out
}
