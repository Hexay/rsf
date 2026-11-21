//! The family's easel link, `DoServerDestroy` and the IO frames' `ServerInit`.

use serde_json::Value;

use super::{Class, Frame, Sign};
use crate::env::{Env, Ret, traced};
use crate::file_storage::{FileStorage, remove_all_by_entity};

/// What the destroy / init ports ask the engine besides [`Env`].
pub trait SignEnv: Env {
    /// `new EntityRef<EaselDeployable>(id).Get(serverside: true)`: `id` when it is a live easel.
    fn find_easel(&mut self, id: u64) -> Option<u64>;
    /// Unity's `!= null` on a held entity reference (false once destroyed).
    fn is_alive(&mut self, ent: u64) -> bool;
    /// `EaselDeployable.RemovePainting(sign)`.
    fn remove_painting(&mut self, easel: u64, sign: u64);
    /// The base class's `DoServerDestroy` (IOEntity, BaseOven, StorageContainer).
    fn base_do_server_destroy(&mut self, ent: u64);
    /// The base class's `ServerInit` (StorageContainer for the frames).
    fn base_server_init(&mut self, ent: u64);
    /// `net != null`
    fn has_net(&mut self, ent: u64) -> bool;
    fn file_storage(&mut self) -> &mut FileStorage;
    /// `Rust.Application.isLoadingSave`
    fn is_loading_save(&mut self) -> bool;
    /// `ShutterFrame/FlagTogglePhotoFrame.SpawnIOEnt` (rsf-server deployable/signs/frame_io.rs).
    fn spawn_io_ent(&mut self, frame: u64);
}

struct Easel(Option<u64>);

impl Ret for Easel {
    fn ret(&self) -> Option<Value> {
        Some(self.0.map_or(Value::Null, Value::from))
    }
}

fn has_easel(s: &Sign) -> bool {
    matches!(s.class, Class::Signage | Class::PhotoFrame)
}

/// port: Signage.get_parentEasel
/// port: PhotoFrame.get_parentEasel
/// — the cache is refetched only once it is null, not when `EaselId` changes.
pub fn parent_easel(env: &mut dyn SignEnv, s: &mut Sign) -> Option<u64> {
    if !has_easel(s) {
        return None;
    }
    traced(env, &format!("{}.get_parentEasel", s.class.name()), s.id, &[], |env| {
        if s.easel_id == 0 {
            return Easel(None);
        }
        if !s.cached_easel.is_some_and(|e| env.is_alive(e)) {
            s.cached_easel = env.find_easel(s.easel_id);
        }
        Easel(s.cached_easel)
    })
    .0
}

/// port: Signage.RemoveFromEasel
/// port: PhotoFrame.RemoveFromEasel
pub fn remove_from_easel(env: &mut dyn SignEnv, s: &mut Sign) {
    traced(env, &format!("{}.RemoveFromEasel", s.class.name()), s.id, &[], |env| {
        if let Some(easel) = parent_easel(env, s).filter(|&e| env.is_alive(e)) {
            env.remove_painting(easel, s.id);
        }
        super::set_easel_id(env, s, 0);
    })
}

/// port: Signage.DoServerDestroy
/// port: CarvablePumpkin.DoServerDestroy
/// port: PhotoFrame.DoServerDestroy
/// — the pumpkin has no easel; the frame clears its overlay, the others zero their slots in place.
pub fn do_server_destroy(env: &mut dyn SignEnv, s: &mut Sign) {
    traced(env, &format!("{}.DoServerDestroy", s.class.name()), s.id, &[], |env| {
        env.base_do_server_destroy(s.id);
        if has_easel(s) {
            remove_from_easel(env, s);
        }
        if env.has_net(s.id) {
            remove_all_by_entity(env.file_storage(), s.id);
        }
        if s.class == Class::PhotoFrame {
            s.overlay_crc = 0;
        } else if let Some(ids) = s.texture_ids.as_mut() {
            ids.fill(0);
        }
    })
}

/// port: ShutterFrame.ServerInit
/// port: FlagTogglePhotoFrame.ServerInit
/// — the IO child only on a fresh spawn. Other signs: nothing.
pub fn frame_server_init(env: &mut dyn SignEnv, s: &Sign) {
    let class = match (s.class, s.frame) {
        (Class::PhotoFrame, Frame::Shutter) => "ShutterFrame",
        (Class::PhotoFrame, Frame::Plain) if s.has_toggle => "FlagTogglePhotoFrame",
        _ => return,
    };
    traced(env, &format!("{class}.ServerInit"), s.id, &[], |env| {
        env.base_server_init(s.id);
        if !env.is_loading_save() {
            env.spawn_io_ent(s.id);
        }
    })
}

#[cfg(test)]
#[path = "destroy_tests.rs"]
mod tests;
