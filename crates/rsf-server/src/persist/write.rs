//! `SaveRestore.Save`'s bytes and disk part: `WriteHeader`, `WriteEntities` over the save list,
//! `ShiftSaveBackups`, then the file through `<path>.new`.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use bevy_ecs::prelude::*;
use rsf_proto::Message;

use super::Persist;
use super::save_list::{SaveList, Slot};
use crate::entity::save::SaveInfo;
use crate::sim::SimTime;
use crate::world::sav::SAVE_PROTOCOL;

/// port: SaveRestore.WriteHeader — "SAVR", 'J' + the extra data as a BinaryWriter string,
/// 'D' + `SaveCreatedTime`, the save protocol.
#[crate::probe::hit]
pub fn header(p: &Persist) -> Vec<u8> {
    let mut out = b"SAVR".to_vec();
    out.push(b'J');
    let json = serde_json::to_string(&p.extra).unwrap_or_default();
    dotnet_len(&mut out, json.len());
    out.extend_from_slice(json.as_bytes());
    out.push(b'D');
    out.extend_from_slice(&p.created.to_le_bytes());
    out.extend_from_slice(&SAVE_PROTOCOL.to_le_bytes());
    out
}

/// BinaryWriter's 7-bit length prefix.
fn dotnet_len(out: &mut Vec<u8>, mut n: usize) {
    while n >= 0x80 {
        out.push((n as u8) | 0x80);
        n >>= 7;
    }
    out.push(n as u8);
}

/// Every save-list entry's disk record, in save-list order: `Save(forDisk)` of a live entity
/// (`GetSaveCache`), a dormant record as it loaded.
pub fn records(world: &World) -> Vec<rsf_proto::generated::protobuf::Entity> {
    let decode = |b: Vec<u8>| rsf_proto::generated::protobuf::Entity::decode(&b, rsf_proto::Limits::NONE).ok();
    record_bytes(world).into_iter().filter_map(decode).collect()
}

fn record_bytes(world: &World) -> Vec<Vec<u8>> {
    let clock = *world.resource::<SimTime>();
    let info = SaveInfo::disk(clock.seconds(), clock.frame);
    let Some(list) = world.get_resource::<SaveList>() else {
        return Vec::new();
    };
    list.iter()
        .filter_map(|s| match s {
            Slot::Live(e) => {
                let bytes = crate::entity::stream::save_bytes(world, *e).0;
                (!bytes.is_empty()).then_some(bytes)
            }
            Slot::Dormant(r) => {
                let mut r = r.as_ref().clone();
                super::clocks::advance(world, info, &mut r);
                r.to_bytes().inspect_err(|e| tracing::warn!("Skipping saving entity: {e}")).ok().filter(|b| !b.is_empty())
            }
        })
        .collect()
}

/// port: SaveRestore.WriteHeader — `[u32 len][ProtoBuf.Entity]` per record; a
/// record that fails to encode is skipped (vanilla: "Skipping saving entity"). The count written.
/// port: SaveRestore.WriteEntities
#[crate::probe::hit]
pub fn to_bytes(world: &World) -> (Vec<u8>, usize) {
    let mut out = world.get_resource::<Persist>().map_or_else(Vec::new, header);
    let records = record_bytes(world);
    for b in &records {
        out.extend_from_slice(&(b.len() as u32).to_le_bytes());
        out.extend_from_slice(b);
    }
    (out, records.len())
}

pub fn numbered(path: &Path, i: i32) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(format!(".{i}"));
    PathBuf::from(s)
}

/// port: SaveRestore.ShiftSaveBackups — `<path>.1` is the previous save, at most
/// `max(backups, 2)` kept.
#[crate::probe::hit]
pub fn shift_backups(path: &Path, backups: i32) -> std::io::Result<()> {
    let num = backups.max(2);
    if !path.exists() {
        return Ok(());
    }
    let existing = (1..=num).take_while(|&j| numbered(path, j).exists()).count() as i32;
    let mut text = numbered(path, existing + 1);
    for i in (1..=existing).rev() {
        let text2 = numbered(path, i);
        if i == num {
            std::fs::remove_file(&text2)?;
        } else if text2.exists() {
            if text.exists() {
                std::fs::remove_file(&text)?;
            }
            std::fs::rename(&text2, &text)?;
        }
        text = text2;
    }
    std::fs::copy(path, &text)?;
    Ok(())
}

/// The disk part of SaveRestore.Save: backups shifted, the bytes to `<path>.new`, flushed, then
/// renamed over `path` (vanilla copies and deletes; a rename cannot leave a torn file).
pub fn write_file(path: &Path, bytes: &[u8], backups: i32) -> std::io::Result<DiskTimes> {
    let start = Instant::now();
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)?;
    }
    shift_backups(path, backups)?;
    let backup = start.elapsed();
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".new");
    let tmp = PathBuf::from(tmp);
    if tmp.exists() {
        std::fs::remove_file(&tmp)?;
    }
    let written = (|| -> std::io::Result<DiskTimes> {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        let write = start.elapsed();
        f.sync_all()?;
        Ok(DiskTimes { backup, write: write - backup, flush: start.elapsed() - write })
    })();
    if written.is_err() {
        _ = std::fs::remove_file(&tmp);
    }
    let times = written?;
    std::fs::rename(&tmp, path)?;
    Ok(times)
}

/// What [`write_file`]'s parts took.
#[derive(Debug)]
pub struct DiskTimes {
    backup: Duration,
    write: Duration,
    flush: Duration,
}

impl std::fmt::Display for DiskTimes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "backup {:.1?}, write {:.1?}, flush {:.1?}", self.backup, self.write, self.flush)
    }
}
