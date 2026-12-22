//! The family's sync vars on the engine side (`rsf_deploy::signs` sync ports): the auto-saved
//! `syncVars` bytes on `Restored` are both the vars (read back through `AutoLoadSyncVars`) and
//! `_autosaveBuffer`; a setter rewrites them and queues its var (`entity::sync_vars`).

use std::ops::Range;

use bevy_ecs::prelude::*;
use rsf_deploy::env::Env;
use rsf_deploy::signs::{self, Frame, Sign, SyncRead};
use rsf_net::NetReader;

use super::state::{self, WorldEnv};
use crate::entity::saved::Restored;
use crate::entity::sync_vars::{self, Layout};

/// `NetRead` over `syncVars`: a read past the end throws (`BufferStream`).
pub struct Reader<'a>(pub NetReader<'a>);

impl SyncRead for Reader<'_> {
    fn entity_id(&mut self) -> Option<u64> {
        self.0.u64().ok()
    }

    fn string(&mut self) -> Option<String> {
        self.0.game_string(256).ok()
    }

    fn color(&mut self) -> Option<[f32; 4]> {
        if self.0.remaining() < 16 {
            return None;
        }
        Some([self.0.f32().ok()?, self.0.f32().ok()?, self.0.f32().ok()?, self.0.f32().ok()?])
    }

    fn bool(&mut self) -> Option<bool> {
        self.0.bool().ok()
    }
}

/// The ports' env, collecting `QueueSyncVar` ids.
struct QueueEnv<'w> {
    inner: WorldEnv<'w>,
    queued: u32,
}

impl Env for QueueEnv<'_> {
    fn can_build(&mut self, player: u64) -> bool {
        self.inner.can_build(player)
    }

    fn queue_sync_var(&mut self, id: u8) {
        self.queued |= 1 << id;
    }
}

/// `s`'s vars from `bytes` (`AutoLoadSyncVars` order; a stale tail is never reached).
pub fn read_vars(env: &mut dyn Env, s: &mut Sign, bytes: Option<&[u8]>) {
    let mut r = bytes.map(|b| Reader(NetReader::new(b)));
    signs::auto_load(env, s, r.as_mut().map(|r| r as &mut dyn SyncRead));
}

fn u32_at(b: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?) as usize)
}

/// Signage / PhotoFrame: `EaselId`.
fn layout_easel(b: &[u8]) -> Option<Vec<Range<usize>>> {
    let easel: Range<usize> = 0..8;
    (b.len() >= 8).then(|| vec![easel])
}

/// OrnateFrame: `EaselId`, `FrameText` (length-prefixed), `TextColour`.
fn layout_ornate(b: &[u8]) -> Option<Vec<Range<usize>>> {
    let text = 8..12 + u32_at(b, 8)?;
    let colour = text.end..text.end + 16;
    (b.len() >= colour.end).then(|| vec![0..8, text, colour])
}

/// ShutterFrame: `EaselId`, `IsShutterOpen`.
fn layout_shutter(b: &[u8]) -> Option<Vec<Range<usize>>> {
    (b.len() >= 9).then(|| vec![0..8, 8..9])
}

fn layout(f: Frame) -> Layout {
    match f {
        Frame::Plain => layout_easel,
        Frame::Ornate => layout_ornate,
        Frame::Shutter => layout_shutter,
    }
}

/// Runs a sync var port on `e`'s sign, writes the vars back (`AutoSaveSyncVars` over the stored
/// bytes) and queues what it queued; false when `e` is no sign.
pub fn edit(world: &mut World, e: Entity, f: impl FnOnce(&mut dyn Env, &mut Sign)) -> bool {
    let Some(mut s) = state::current(world, e) else { return false };
    let mut env = QueueEnv { inner: WorldEnv(world), queued: 0 };
    f(&mut env, &mut s);
    let queued = env.queued;
    store(world, e, &s);
    if let Some(mut kept) = world.get_mut::<state::SignState>(e) {
        kept.0.frame_text = s.frame_text.clone();
    }
    queue_all(world, e, s.frame, queued);
    true
}

/// `s`'s vars into `e`'s `syncVars` bytes, as `AutoSaveSyncVars` writes its buffer.
fn store(world: &mut World, e: Entity, s: &Sign) {
    let Some(mut r) = world.get_mut::<Restored>(e) else { return };
    let Some(b) = r.0.base_entity.as_deref_mut() else { return };
    let mut buf = b.sync_vars.clone().unwrap_or_default();
    if let Some(v) = signs::auto_save(&mut NoEnv, s, &mut buf) {
        b.sync_vars = Some(v);
    }
}

/// BaseEntity.ResetState's `ResetSyncVars` on a destroyed sign.
pub fn reset(world: &mut World, e: Entity) {
    let Some(mut s) = state::current(world, e) else { return };
    signs::reset_sync_vars(&mut s);
    store(world, e, &s);
}

/// An env for the bookkeeping writes (no player checks are reached).
struct NoEnv;

impl Env for NoEnv {
    fn can_build(&mut self, _player: u64) -> bool {
        false
    }
}

/// port: OrnateFrame.ServerInit — `TextColour` black, queued. On a loading save it runs on the
/// fresh entity before `Load` restores the saved vars (ours loaded them already): only the queue
/// stays. A loaded sign's `_autosaveBuffer` starts empty, so its stored bytes drop any tail.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    let Some(s) = state::current(world, e) else { return };
    let loading = world.contains_resource::<crate::stability::LoadingSave>();
    if loading {
        let mut fresh = Vec::new();
        signs::write_autosave(&mut NoEnv, &s, &mut fresh);
        if let Some(mut r) = world.get_mut::<Restored>(e)
            && let Some(b) = r.0.base_entity.as_deref_mut()
            && b.sync_vars.as_ref().is_some_and(|v| v.len() > fresh.len())
        {
            b.sync_vars = Some(fresh);
        }
    }
    if s.frame != Frame::Ornate {
        return;
    }
    if !loading {
        world.entity_mut(e).insert(state::SignState(s));
        edit(world, e, |env, s| signs::ornate_server_init(env, s));
        return;
    }
    let mut spawned = Sign { frame_text: None, text_colour: [0.0; 4], ..s };
    let mut env = QueueEnv { inner: WorldEnv(world), queued: 0 };
    signs::ornate_server_init(&mut env, &mut spawned);
    let queued = env.queued;
    queue_all(world, e, Frame::Ornate, queued);
}

fn queue_all(world: &mut World, e: Entity, frame: Frame, queued: u32) {
    for id in (0..32).filter(|i| queued & 1 << i != 0) {
        sync_vars::queue(world, e, id, layout(frame));
    }
}
