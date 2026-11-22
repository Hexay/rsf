//! `BaseCardGameEntity` seat storage lookups and `CardGamePlayerStorage`'s table link. The
//! controller itself: rsf-vehicle games.rs (`game_controller_cached`). Breadth pass: unwired.

use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::SimpleUID;

/// port: CardGamePlayerStorage.Save (after base) — `simpleUID.uid = cardTableRef.uid`.
#[crate::probe::hit]
pub fn player_storage_save(card_table_ref: u64) -> SimpleUID {
    SimpleUID { uid: NetworkableId(card_table_ref) }
}

/// port: CardGamePlayerStorage.Load (after base) — the saved table uid, if any.
#[crate::probe::hit]
pub fn player_storage_load(card_table_ref: &mut u64, simple_uid: Option<&SimpleUID>) {
    if let Some(s) = simple_uid {
        *card_table_ref = s.uid.0;
    }
}

/// port: BaseCardGameEntity.GetPlayerStorage(System.Int32) — `playerStoragePoints[i].GetStorage()`;
/// `is_valid_storage` is that point's `storageInstance` resolving to a live `CardGamePlayerStorage`.
#[crate::probe::hit]
pub fn get_player_storage(storage_uids: &[u64], storage_index: i32, is_valid_storage: impl Fn(u64) -> bool) -> Option<u64> {
    // TODO(exact): an index past the points throws in vanilla
    let uid = *storage_uids.get(usize::try_from(storage_index).ok()?)?;
    is_valid_storage(uid).then_some(uid)
}

/// port: BaseCardGameEntity.GetPlayerStorage(System.UInt64) — by the player's mount point; none when not seated.
#[crate::probe::hit]
pub fn get_player_storage_for(storage_uids: &[u64], mount_point_index: i32, is_valid_storage: impl Fn(u64) -> bool) -> Option<u64> {
    if mount_point_index < 0 {
        return None;
    }
    get_player_storage(storage_uids, mount_point_index, is_valid_storage)
}

/// port: BaseCardGameEntity.InitShared (after base) — `_gameCont = GameController` (created on first use).
#[crate::probe::hit]
pub fn init_shared<C>(game_cont: &mut Option<C>, game_controller: impl FnOnce() -> Option<C>) {
    if game_cont.is_none() {
        *game_cont = game_controller();
    }
}
