//! `Cassette`, the entity of a tape item. Its fields are its record's `cassette`, `holder` being `currentCassettePlayer`.

use bevy_ecs::prelude::*;
use rsf_deploy::file_storage::Kind;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{Cassette, Entity as ProtoEntity};

use super::{Timer, cassette_player as player, timer};
use crate::conn::convars::ConsoleVars;
use crate::console::Arg;
use crate::deployable::ctx::{self, Rpc};
use crate::deployable::signs::signage::bytes_or_null;
use crate::entity::rpc_server::RpcError;
use crate::entity::save::SaveInfo;
use crate::entity::saved::Restored;
use crate::entity::{NetId, NetIndex, file_storage, held};

/// The scriptable's `ShortTapeContent`, `MediumTapeContent` and `LongTapeContent` have two sounds each.
const TAPE_CONTENTS: i32 = 2;

pub fn is_cassette(world: &World, e: Entity) -> bool {
    ctx::is(world, e, "Cassette")
}

pub fn record(world: &World, e: Entity) -> Option<&Cassette> {
    world.get::<Restored>(e)?.0.cassette.as_deref()
}

fn edit(world: &mut World, e: Entity, f: impl FnOnce(&mut Cassette)) {
    if let Some(mut r) = world.get_mut::<Restored>(e) {
        f(r.0.cassette.get_or_insert_with(Default::default));
    }
}

/// A numeric field of the prefab (`MaxCassetteLength`, `MaximumVoicemailSlots`).
pub fn field(world: &World, e: Entity, name: &str) -> f32 {
    ctx::prefab(world, e).and_then(|p| p.io.as_ref()?.get(name)?.as_f64()).map_or(0.0, |v| v as f32)
}

/// port: PreloadedCassetteContent.GetSoundContentId — of `PreloadedAudio`: the short, medium and long sounds in one row.
#[crate::probe::hit]
pub fn sound_content_id(world: &World, e: Entity) -> u32 {
    let kind = ctx::prefab(world, e).and_then(|p| p.io.as_ref()?.get("PreloadType")?.as_str());
    let first = match kind {
        Some("Medium") => TAPE_CONTENTS,
        Some("Long") => TAPE_CONTENTS * 2,
        _ => 0,
    };
    (first + record(world, e).map_or(0, |c| c.preload_audio_id)).cast_unsigned()
}

/// port: ItemModCassette.OnAssociatedItemCreated
/// port: Cassette.AssignPreloadContent
#[crate::probe::hit]
pub fn assign_preload_content(world: &mut World, e: Entity) {
    if is_cassette(world, e) {
        let id = crate::rand::range_int(world, "Cassette.AssignPreloadContent", 0, TAPE_CONTENTS);
        edit(world, e, |c| c.preload_audio_id = id);
    }
}

/// `currentCassettePlayer`
fn current_player(world: &World, e: Entity) -> Option<Entity> {
    let id = record(world, e)?.holder.0;
    world.resource::<NetIndex>().0.get(&NetId(id)).copied().filter(|_| id != 0)
}

/// port: Cassette.OnParentChanging — the old player loses it now, the new one learns of it 0.1 s later.
#[crate::probe::hit]
pub fn on_parent_changing(world: &mut World, e: Entity, parent: Option<Entity>) {
    if !is_cassette(world, e) {
        return;
    }
    if let Some(old) = current_player(world, e) {
        player::on_cassette_removed(world, old);
    }
    let new = parent.filter(|&p| player::is_player(world, p));
    if new.is_some() {
        ctx::invoke(world, e, timer(Timer::CassetteInserted), 0.1);
    }
    let holder = new.map_or(0, |p| ctx::net_id(world, p));
    edit(world, e, |c| c.holder = NetworkableId(holder));
}

/// port: Cassette.DelayedCassetteInserted
#[crate::probe::hit]
pub fn delayed_cassette_inserted(world: &mut World, e: Entity) {
    if let Some(p) = current_player(world, e) {
        player::on_cassette_inserted(world, p, e);
    }
}

/// port: Cassette.Load — `BaseEntity.Load`'s SetParent runs `OnParentChanging`, so a player hears of its cassette again.
/// Not for a snapshot of a running server, which vanilla never loaded.
#[crate::probe::hit]
fn load(world: &mut World, e: Entity) {
    if record(world, e).is_none() {
        return;
    }
    let parent = crate::children::parent_of(world, e).filter(|&p| player::is_player(world, p));
    if let Some(p) = parent {
        ctx::invoke(world, e, timer(Timer::CassetteInserted), 0.1);
        if current_player(world, e).is_none() {
            let id = ctx::net_id(world, p);
            edit(world, e, |c| c.holder = NetworkableId(id));
        }
    }
}

pub fn load_all(world: &mut World, es: &[(u64, Entity)]) {
    if world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.live_save) {
        return;
    }
    let tapes: Vec<Entity> = es.iter().map(|&(_, e)| e).filter(|&e| is_cassette(world, e)).collect();
    for e in tapes {
        load(world, e);
    }
}

/// port: Cassette.Save
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, _info: SaveInfo, msg: &mut ProtoEntity) {
    let gone = current_player(world, e).is_none();
    let c = msg.cassette.get_or_insert_with(Default::default);
    if gone {
        c.holder = NetworkableId(0);
    }
}

/// port: Cassette.Server_MakeNewFile — only the player holding the recorder it is in.
#[crate::probe::hit]
pub fn make_new_file(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let e = rpc.target;
    let tool = crate::children::parent_of(world, e).filter(|&t| ctx::is(world, t, "RecorderTool"));
    let Some(tool) = tool.filter(|&t| held::owner_player(world, t) == Some(rpc.player)) else {
        rpc.reject("not in the player's recorder");
        return Ok(());
    };
    if player::cached_cassette(world, tool) != Some(e) {
        rpc.reject("cachedCassette");
        return Ok(());
    }
    let data = bytes_or_null(&mut rpc.read(), rpc)?;
    let Some(ogg) = data.filter(|d| is_ogg_valid(world, d, e)) else {
        rpc.reject("IsOggValid");
        return Ok(());
    };
    file_storage::remove_all_by_entity(world, e);
    let id = file_storage::store(world, e, &ogg, Kind::Ogg, 0);
    set_audio_id(world, e, id, ctx::userid(world, rpc.player));
    Ok(())
}

/// port: Cassette.ClearSavedAudio
#[crate::probe::hit]
fn clear_saved_audio(world: &mut World, e: Entity) -> bool {
    file_storage::remove_all_by_entity(world, e);
    if record(world, e).is_none_or(|c| c.audio_id == 0) {
        return false;
    }
    set_audio_id(world, e, 0, 0);
    true
}

/// Every tape, by net id (`serverEntities` is in spawn order).
fn all(world: &World) -> Vec<Entity> {
    let mut tapes: Vec<(NetId, Entity)> =
        world.resource::<NetIndex>().0.iter().map(|(&id, &e)| (id, e)).filter(|&(_, e)| is_cassette(world, e)).collect();
    tapes.sort_by_key(|&(id, _)| id.0);
    tapes.into_iter().map(|(_, e)| e).collect()
}

/// port: Cassette.ClearCassettes
#[crate::probe::hit]
pub fn clear_cassettes(world: &mut World, _arg: &Arg) -> String {
    let n = all(world).into_iter().filter(|&e| clear_saved_audio(world, e)).count();
    format!("Deleted the contents of {n} cassettes")
}

/// port: Cassette.ClearCassettesByUser
#[crate::probe::hit]
pub fn clear_cassettes_by_user(world: &mut World, arg: &Arg) -> String {
    let user = arg.args.uint64(0, 0);
    let mut tapes = all(world);
    tapes.retain(|&e| record(world, e).map_or(0, |c| c.creator_steam_id) == user);
    for &e in &tapes {
        clear_saved_audio(world, e);
    }
    format!("Deleted {} cassettes recorded by {user}", tapes.len())
}

/// port: Cassette.SetAudioId
#[crate::probe::hit]
fn set_audio_id(world: &mut World, e: Entity, id: u32, user: u64) {
    edit(world, e, |c| {
        c.audio_id = id;
        c.creator_steam_id = user;
    });
    ctx::update(world, e);
}

/// port: Cassette.IsOggValid(byte[],Cassette)
#[crate::probe::hit]
pub fn is_ogg_valid(world: &World, data: &[u8], cassette: Entity) -> bool {
    let vars = world.get_resource::<ConsoleVars>();
    let max_mb = vars.and_then(|v| v.get("cassette.maxcassettefilesizemb")).and_then(rsf_vectors::cs_parse::single).unwrap_or(5.0);
    let mb = data.len() as f32 / 1024.0 / 1024.0;
    // NaN (0 / 0) is no longer than the limit, as in C#.
    let too_long = ogg_length(data) > f64::from(field(world, cassette, "MaxCassetteLength") * 1.2);
    mb < max_mb && !too_long
}

/// port: Cassette.GetOggLength — the last page's granule position over the first vorbis header's sample rate; -1 for
/// one that isn't there.
#[crate::probe::hit]
fn ogg_length(t: &[u8]) -> f64 {
    let bytes = |at: usize, n: usize| t.get(at..at + n);
    let end = t.len().saturating_sub(14);
    let granule = (0..end).rev().find(|&i| t[i..].starts_with(b"OggS")).and_then(|i| bytes(i + 6, 8)?.try_into().ok());
    let rate = (0..end).find(|&i| t[i..].starts_with(b"vorbis")).and_then(|i| bytes(i + 11, 4)?.try_into().ok());
    granule.map_or(-1, i64::from_le_bytes) as f64 / f64::from(rate.map_or(-1, i32::from_le_bytes))
}
