//! `SaveRestore.Save`'s bytes and disk part: `WriteHeader`, `WriteEntities` over the save list,
//! `ShiftSaveBackups`, then the file through `<path>.new`.

use std::io::Write as _;
use std::path::{Path, PathBuf};

use bevy_ecs::prelude::*;
use rsf_proto::Message;

use super::Persist;
use super::save_list::{SaveList, Slot};
use crate::entity::save::{SaveInfo, save};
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
    let clock = *world.resource::<SimTime>();
    let info = SaveInfo::disk(clock.seconds(), clock.frame);
    let Some(list) = world.get_resource::<SaveList>() else {
        return Vec::new();
    };
    list.iter()
        .filter_map(|s| match s {
            Slot::Live(e) => save(world, *e, info),
            Slot::Dormant(r) => {
                let mut r = r.as_ref().clone();
                super::clocks::advance(world, info, &mut r);
                Some(r)
            }
        })
        .collect()
}

/// port: SaveRestore.WriteHeader + WriteEntities — `[u32 len][ProtoBuf.Entity]` per record; a
/// record that fails to encode is skipped (vanilla: "Skipping saving entity"). The count written.
#[crate::probe::hit]
pub fn to_bytes(world: &World) -> (Vec<u8>, usize) {
    let mut out = world.get_resource::<Persist>().map_or_else(Vec::new, header);
    let mut n = 0;
    for r in records(world) {
        match r.to_bytes() {
            Ok(b) if !b.is_empty() => {
                out.extend_from_slice(&(b.len() as u32).to_le_bytes());
                out.extend_from_slice(&b);
                n += 1;
            }
            Ok(_) => {}
            Err(e) => tracing::warn!("Skipping saving entity: {e}"),
        }
    }
    (out, n)
}

fn numbered(path: &Path, i: i32) -> PathBuf {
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
pub fn write_file(path: &Path, bytes: &[u8], backups: i32) -> std::io::Result<()> {
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)?;
    }
    shift_backups(path, backups)?;
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".new");
    let tmp = PathBuf::from(tmp);
    if tmp.exists() {
        std::fs::remove_file(&tmp)?;
    }
    let written = (|| {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()
    })();
    if let Err(e) = written {
        _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backups_shift_newest_first_and_keep_at_most_the_count() {
        let dir = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../out/persist"))
            .join(format!("test-backups-{}", std::process::id()));
        _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("w.sav");
        for n in 0..4u8 {
            write_file(&path, &[n], 2).unwrap();
        }
        let read = |p: PathBuf| std::fs::read(p).unwrap();
        assert_eq!(read(path.clone()), vec![3]);
        assert_eq!(read(numbered(&path, 1)), vec![2]);
        assert_eq!(read(numbered(&path, 2)), vec![1]);
        assert!(!numbered(&path, 3).exists());
        assert!(!dir.join("w.sav.new").exists());
        _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn header_round_trips_through_the_reader() {
        let p = Persist {
            path: None,
            interval: 600.0,
            backups: 2,
            last_save: 0.0,
            extra: crate::world::sav::SaveExtraData {
                wipe_id: Some("1a4d31af5bf84adab2928728eed78539".into()),
                discovered_livestock_specials: Some(Vec::new()),
            },
            created: 1_792_832_140,
            epoch0: 0.0,
            loaded: false,
        };
        let h = header(&p);
        let json = br#"{"WipeId":"1a4d31af5bf84adab2928728eed78539","DiscoveredLivestockSpecials":[]}"#;
        assert_eq!(&h[5..6], &[json.len() as u8]);
        assert_eq!(&h[6..6 + json.len()], json);
        let sav = crate::world::sav::from_bytes(&h).unwrap();
        assert_eq!(sav.extra, Some(p.extra));
        assert_eq!(sav.created, Some(p.created));
    }
}
