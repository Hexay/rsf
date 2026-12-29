//! MapEntity.ImageUpdate through its RPC: what the map's next save carries.

use std::time::Duration;

use bevy_ecs::prelude::Entity;
use rsf_deploy::file_storage::{Kind, crc};

use super::harness::{Harness, kicked};
use super::metabolism_fixture::{BANDAGE, fight, give, rpc};
use crate::entity::save::{SaveInfo, save};
use crate::entity::{NetId, NetIndex, file_storage};
use crate::truth::Prefabs;

const BANDAGE_ENTITY: u32 = 1_383_987_667;
const PNG: &[u8] = &[137, 80, 78, 71, 1, 2, 3];

fn map() -> (Harness, u64, Entity) {
    let mut h = fight().h;
    let mut prefabs = h.sim.world_mut().resource_mut::<Prefabs>();
    prefabs.get_mut(BANDAGE_ENTITY).unwrap().chain.insert(0, "MapEntity".into());
    let (_, id) = give(&mut h, 1, BANDAGE, 1);
    let e = h.sim.world().resource::<NetIndex>().0[&NetId(id)];
    (h, id, e)
}

fn upload(h: &mut Harness, conn: u64, id: u64, kind: u8, index: u8, have: u32) -> Option<String> {
    let name_id = *crate::rpc_surface::by_id().iter().find(|(_, d)| d.iter().any(|d| d.key == "MapEntity.ImageUpdate")).unwrap().0;
    let len = PNG.len() as u32;
    let args = [&[kind, index][..], &have.to_le_bytes(), &len.to_le_bytes(), PNG].concat();
    let mut out = h.send(conn, rpc(id, name_id, args));
    out.extend(h.advance(Duration::from_millis(1100)));
    kicked(&out, conn)
}

fn images(h: &Harness, e: Entity) -> (Vec<u32>, Vec<u32>) {
    let info = SaveInfo { for_connection: SaveInfo::NO_CONNECTION, time: 0.0, frame: 0, for_disk: false, real: None };
    let m = save(h.sim.world(), e, info).unwrap().map_entity.unwrap();
    (m.fog_images.clone(), m.paint_images.clone())
}

#[test]
fn an_uploaded_map_image_is_in_the_maps_save() {
    let (mut h, id, e) = map();
    let stored = crc(PNG, Kind::Png);
    let mut paint = vec![0; 144];
    assert_eq!(images(&h, e), (vec![0], paint.clone()));

    assert_eq!(upload(&mut h, 1, id, 1, 143, 7), None);
    paint[143] = stored;
    assert_eq!(images(&h, e), (vec![0], paint.clone()));
    let kept = file_storage::get(h.sim.world_mut(), e, stored, Kind::Png as u8, 1143);
    assert_eq!(kept.as_deref(), Some(PNG));

    assert_eq!(upload(&mut h, 1, id, 0, 0, 0), None);
    assert_eq!(images(&h, e), (vec![0], paint.clone()), "the client already has image 0");
    upload(&mut h, 2, id, 0, 0, 7);
    assert_eq!(images(&h, e), (vec![0], paint.clone()), "not the owner");
    assert_eq!(upload(&mut h, 1, id, 0, 0, 7), None);
    assert_eq!(images(&h, e), (vec![stored], paint));
}

#[test]
fn an_image_index_outside_the_map_kicks() {
    let (mut h, id, _) = map();
    assert!(upload(&mut h, 1, id, 0, 1, 7).is_some_and(|r| r.contains("ImageUpdate")));
}
