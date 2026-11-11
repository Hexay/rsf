//! What the family's `Save` overrides (and `BaseEntity.Save`'s owner info for them) write.

use serde_json::Value;

use super::{Class, Sign};
use crate::env::{Env, traced};

/// `ProtoBuf.Sign` (`imageid` is always 0).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignSave {
    pub image_ids: Vec<u32>,
    pub edit_history: Option<Vec<u64>>,
}

fn history(s: &Sign, write: bool) -> Option<Vec<u64>> {
    (write && !s.edit_history.is_empty()).then(|| s.edit_history.clone())
}

/// port: Signage.Save / CarvablePumpkin.Save — Signage keeps its edit history on disk only.
pub fn save_sign(s: &Sign, for_disk: bool) -> SignSave {
    SignSave {
        image_ids: s.texture_ids.clone().unwrap_or_default(),
        edit_history: history(s, for_disk || s.class == Class::CarvablePumpkin),
    }
}

/// port: PhotoFrame.Save — `(photoEntityId, overlayImageCrc, editHistory)`, history in both forms.
pub fn save_photo_frame(s: &Sign) -> (u64, u32, Option<Vec<u64>>) {
    (s.photo_entity, s.overlay_crc, history(s, true))
}

/// port: Signage.ShouldNetworkOwnerInfo / CarvablePumpkin.ShouldNetworkOwnerInfo /
/// PhotoFrame.ShouldNetworkOwnerInfo
pub fn should_network_owner_info(env: &mut dyn Env, s: &Sign) -> bool {
    traced(env, &format!("{}.ShouldNetworkOwnerInfo", s.class.name()), s.id, &[], |_| true)
}

/// `BaseEntity.Save`'s `ownerInfo.steamid` for a `ShouldNetworkOwnerInfo` type: the owner on
/// disk, else the viewer's own id when it owns the entity, else 0.
pub fn owner_info(owner: u64, for_disk: bool, viewer_userid: u64) -> u64 {
    if for_disk || owner == viewer_userid { owner } else { 0 }
}

/// port: Signage.WriteSyncVar / PhotoFrame.WriteSyncVar — var 0 is `EaselId`
/// (`NetWrite.EntityID`: u64 LE); no base class declares another.
pub fn write_sync_var(env: &mut dyn Env, s: &Sign, id: u8, out: &mut Vec<u8>) -> bool {
    traced(env, &format!("{}.WriteSyncVar", s.class.name()), s.id, &[("id", Value::from(id))], |_| {
        if id != 0 || !matches!(s.class, Class::Signage | Class::PhotoFrame) {
            return false;
        }
        out.extend_from_slice(&s.easel_id.to_le_bytes());
        true
    })
}
