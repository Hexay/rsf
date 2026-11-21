//! What the family's `Save` overrides (and `BaseEntity.Save`'s owner info for them) write.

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

/// port: Signage.Save
/// port: CarvablePumpkin.Save
/// — Signage keeps its edit history on disk only.
pub fn save_sign(s: &Sign, for_disk: bool) -> SignSave {
    crate::env::mark(if s.class == Class::CarvablePumpkin { "CarvablePumpkin.Save" } else { "Signage.Save" });
    SignSave {
        image_ids: s.texture_ids.clone().unwrap_or_default(),
        edit_history: history(s, for_disk || s.class == Class::CarvablePumpkin),
    }
}

/// port: PhotoFrame.Save — `(photoEntityId, overlayImageCrc, editHistory)`, history in both forms.
pub fn save_photo_frame(s: &Sign) -> (u64, u32, Option<Vec<u64>>) {
    crate::env::mark("PhotoFrame.Save");
    (s.photo_entity, s.overlay_crc, history(s, true))
}

/// port: Signage.ShouldNetworkOwnerInfo
/// port: CarvablePumpkin.ShouldNetworkOwnerInfo
/// port: PhotoFrame.ShouldNetworkOwnerInfo
pub fn should_network_owner_info(env: &mut dyn Env, s: &Sign) -> bool {
    traced(env, &format!("{}.ShouldNetworkOwnerInfo", s.class.name()), s.id, &[], |_| true)
}

/// `BaseEntity.Save`'s `ownerInfo.steamid` for a `ShouldNetworkOwnerInfo` type: the owner on
/// disk, else the viewer's own id when it owns the entity, else 0.
pub fn owner_info(owner: u64, for_disk: bool, viewer_userid: u64) -> u64 {
    if for_disk || owner == viewer_userid { owner } else { 0 }
}
