//! Texture slots and the edit history.

use serde_json::Value;

use super::{Class, Sign};
use crate::env::{Env, traced};

/// port: Signage.EnsureInitialized
/// port: CarvablePumpkin.EnsureInitialized
/// — `textureIDs` resized (kept prefix, zero fill) to `Max(paintableSources.Length, 1)`.
pub fn ensure_initialized(env: &mut dyn Env, s: &mut Sign) {
    traced(env, &format!("{}.EnsureInitialized", s.class.name()), s.id, &[], |_| {
        let n = s.texture_count.max(1);
        let ids = s.texture_ids.get_or_insert_with(Vec::new);
        if ids.len() != n {
            ids.resize(n, 0);
        }
    })
}

/// port: Signage.ServerInit
/// port: CarvablePumpkin.ServerInit
/// — after the base's: `EnsureInitialized`.
pub fn server_init(env: &mut dyn Env, s: &mut Sign) {
    traced(env, &format!("{}.ServerInit", s.class.name()), s.id, &[], |env| {
        if s.class.has_slots() {
            ensure_initialized(env, s);
        }
    })
}

/// port: Signage.PostInitShared — its server side only evaluates `GetParentEntity() is
/// RentableShop` and drops it.
pub fn post_init_shared(env: &mut dyn Env, s: &Sign) {
    traced(env, "Signage.PostInitShared", s.id, &[], |_| ())
}

/// port: Signage.Load
/// port: CarvablePumpkin.Load
/// — the ids (`imageIds` over the slots, else the old
/// single `imageid`) and the history. Not ported: the FileStorage pass that clears an id whose file
/// is gone and unlocks a sign left with none.
pub fn load_sign(env: &mut dyn Env, s: &mut Sign, image_ids: &[u32], imageid: u32, history: &[u64]) {
    ensure_initialized(env, s);
    let ids = s.texture_ids.get_or_insert_with(Vec::new);
    if image_ids.is_empty() {
        ids[0] = imageid;
    } else {
        let n = image_ids.len().min(ids.len());
        ids[..n].copy_from_slice(&image_ids[..n]);
    }
    s.edit_history = history.to_vec();
}

/// port: Signage.LogEdit
/// port: CarvablePumpkin.LogEdit
/// port: PhotoFrame.LogEdit
/// — newest first, at most five (ten removals per call).
pub fn log_edit(env: &mut dyn Env, s: &mut Sign, player: u64, userid: u64) {
    traced(env, &format!("{}.LogEdit", s.class.name()), s.id, &[("byPlayer", Value::from(player))], |_| {
        if s.edit_history.contains(&userid) {
            return;
        }
        s.edit_history.insert(0, userid);
        let mut n = 0;
        while s.edit_history.len() > 5 && n < 10 {
            s.edit_history.remove(5);
            n += 1;
        }
    })
}

/// Signage.UpdateSign / CarvablePumpkin.UpdateSign past their checks: the frame's slot (`Some(0)`:
/// no image, cleared; `None`: an upload, whose FileStorage CRC is not computed, keeps it), then
/// `LogEdit`.
pub fn update_slot(env: &mut dyn Env, s: &mut Sign, frame: usize, crc: Option<u32>, player: u64, userid: u64) {
    ensure_initialized(env, s);
    if let (Some(c), Some(slot)) = (crc, s.texture_ids.as_mut().and_then(|t| t.get_mut(frame))) {
        *slot = c;
    }
    log_edit(env, s, player, userid);
}

/// port: Signage.SetTextureCRCs
/// port: CarvablePumpkin.SetTextureCRCs
/// port: PhotoFrame.SetTextureCRCs
/// — the pumpkin's a copy; the frame's first, if any, becomes the overlay. Each sends the network
/// update (the frame only with a first; [`super::send_network_update`]).
pub fn set_texture_crcs(env: &mut dyn Env, s: &mut Sign, crcs: &[u32]) {
    let args = [("crcs", Value::from(crcs.to_vec()))];
    traced(env, &format!("{}.SetTextureCRCs", s.class.name()), s.id, &args, |env| {
        if s.class.has_slots() {
            s.texture_ids = Some(crcs.to_vec());
        } else if let Some(&c) = crcs.first() {
            s.overlay_crc = c;
        } else {
            return;
        }
        super::send_network_update(env, s);
    })
}

/// port: Signage.ClearContent
/// port: CarvablePumpkin.ClearContent
/// port: PhotoFrame.ClearContent
/// — the slotted ones `SetTextureCRCs([])` (no slots at all until the next `EnsureInitialized`),
/// the frame's overlay 0.
pub fn clear_content(env: &mut dyn Env, s: &mut Sign) {
    traced(env, &format!("{}.ClearContent", s.class.name()), s.id, &[], |env| {
        if s.class == Class::PhotoFrame {
            s.overlay_crc = 0;
        } else {
            set_texture_crcs(env, s, &[]);
        }
    })
}
