//! The fisherman's tackle box: its loot, its whitelist, both on the wire and in the disk save.

use std::path::PathBuf;
use std::time::Duration;

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::Whitelist;
use serde_json::json;

use super::missions_fixture::*;
use crate::entity::player::Player;
use crate::entity::save::{SaveInfo, save};
use crate::entity::saved::Restored;
use crate::entity::{Networkable, Transform};
use crate::loot::panel::{Looting, RPC_OPEN_LOOT};

struct Found {
    t: Talk,
    e: Entity,
    dir: PathBuf,
}

impl Drop for Found {
    fn drop(&mut self) {
        _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// The mission accepted, its box one metre from the player.
fn found(name: &str) -> Option<Found> {
    let t = Talk::new(None)?;
    let at = t.h.sim.world().get::<Transform>(t.me).unwrap().position;
    drop(t);
    let dir = std::env::temp_dir().join(format!("rsf-mission-points-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let bits = [at.x, at.y, at.z - 1.0].map(|v| format!("{:08x}", v.to_bits()));
    let points = json!({"missionPoints": [{"flags": 1, "owner": "", "position": bits}]});
    std::fs::write(dir.join(format!("missionpoints.{}.{}.json", super::harness::SIZE, super::harness::SEED)), points.to_string()).unwrap();
    let content = content_with(|m| {
        m["positionGenerators"] = json!([{"identifier": "movepos1", "positionType": "MissionPoint", "Flags": "EasyMonument", "ExclusionFlags": "0",
            "relativeTo": "Provider", "minDistForMovePoint": 0.0, "maxDistForMovePoint": 150.0}]);
    })?;
    let mut t = Talk::on(content, |c| c.truth = dir.clone());
    t.accept();
    let w = t.h.sim.world_mut();
    let e = w.query::<(Entity, &Networkable)>().iter(w).find(|(_, n)| n.prefab_id == BOX).unwrap().0;
    Some(Found { t, e, dir })
}

#[test]
fn the_tackle_box_holds_the_tackle_and_opens_for_its_player_only() {
    let Some(mut f) = found("open") else { return };
    let (me, e, t) = (f.t.me, f.e, &mut f.t);
    let held: Vec<_> = t.h.sim.world().get::<crate::loot::LootInventory>(e).unwrap().0.items.iter().map(|i| i.itemid).collect();
    assert_eq!(held, [TACKLE_ITEM]);
    let looted = |t: &Talk| t.h.sim.world().get::<Looting>(me).and_then(|l| l.source);
    let accepted = std::mem::take(&mut t.h.sim.world_mut().get_mut::<Player>(me).unwrap().missions.accepted);
    let out = t.rpc_on(e, RPC_OPEN_LOOT, &[]);
    assert_eq!(looted(t), None);
    assert!(lines(&out).iter().any(|l| l.contains("whitelistcontainer.noloot")));
    t.h.sim.world_mut().get_mut::<Player>(me).unwrap().missions.accepted = accepted;
    t.h.advance(Duration::from_secs(1));
    t.rpc_on(e, RPC_OPEN_LOOT, &[]);
    assert_eq!(looted(t), Some(e));
}

/// WhitelistLootContainer.Load: the save's users are on the list, whatever missions there are now.
#[test]
fn a_loaded_box_opens_for_the_users_it_was_saved_with() {
    let Some(mut f) = found("loaded") else { return };
    let (me, e, t) = (f.t.me, f.e, &mut f.t);
    let w = t.h.sim.world_mut();
    let mut p = w.get_mut::<Player>(me).unwrap();
    p.missions.accepted.clear();
    let userid = p.userid;
    let mut record = w.get::<Restored>(e).map(|r| r.0.clone()).unwrap_or_default();
    record.whitelist = Some(Box::new(Whitelist { users: vec![userid] }));
    w.entity_mut(e).insert(Restored(record));
    t.rpc_on(e, RPC_OPEN_LOOT, &[]);
    assert_eq!(t.h.sim.world().get::<Looting>(me).and_then(|l| l.source), Some(e));
}

#[test]
fn the_box_names_its_player_in_the_disk_save_only() {
    let Some(f) = found("save") else { return };
    let w = f.t.h.sim.world();
    let userid = w.get::<Player>(f.t.me).unwrap().userid;
    let disk = SaveInfo::disk(1.0, 1);
    assert_eq!(save(w, f.e, disk).unwrap().whitelist.unwrap().users, [userid]);
    assert!(save(w, f.e, SaveInfo { for_disk: false, ..disk }).unwrap().whitelist.is_none());
}
