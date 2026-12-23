//! The family's `[Sync(Autosave = true)]` vars, weaver ids in declaration order: `EaselId` (0) of
//! Signage and PhotoFrame, OrnateFrame's `FrameText` (1) / `TextColour` (2), ShutterFrame's
//! `IsShutterOpen` (1). Encodings are `NetworkWriteEx.WriteObject`'s: entity id u64 LE, string
//! u32 LE byte length + UTF-8 (null and "" alike), Color four f32 LE, bool one byte.

use serde_json::Value;

use super::{Class, Frame, Sign};
use crate::env::{Env, traced};

/// One `OnSyncVar` value; `None` = the read threw (`OnSyncVar` logs it, the var keeps its value).
pub trait SyncRead {
    fn entity_id(&mut self) -> Option<u64>;
    /// `NetRead.String()` (max 256).
    fn string(&mut self) -> Option<String>;
    fn color(&mut self) -> Option<[f32; 4]>;
    fn bool(&mut self) -> Option<bool>;
}

/// `TextColour`'s `Color.black`.
pub const BLACK: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

fn has_easel(s: &Sign) -> bool {
    matches!(s.class, Class::Signage | Class::PhotoFrame)
}

/// A `Color` argument as the probes record it: null (no encoding for the struct).
fn color_val(_c: [f32; 4]) -> Value {
    Value::Null
}

/// port: Signage.__GetWeaverID
/// port: PhotoFrame.__GetWeaverID
/// port: OrnateFrame.__GetWeaverID
/// port: ShutterFrame.__GetWeaverID
/// — the most derived declaration's (each class's own names only; 255 = none).
pub fn weaver_id(env: &mut dyn Env, s: &Sign, name: &str) -> u8 {
    let (f, id) = match (s.frame, name) {
        (Frame::Ornate, "FrameText") => ("OrnateFrame", 1),
        (Frame::Ornate, "TextColour") => ("OrnateFrame", 2),
        (Frame::Shutter, "IsShutterOpen") => ("ShutterFrame", 1),
        (_, "EaselId") if has_easel(s) => (s.class.name(), 0),
        _ => (s.class.name(), u8::MAX),
    };
    traced(env, &format!("{f}.__GetWeaverID"), s.id, &[("propertyName", Value::from(name))], |_| id)
}

fn queue(env: &mut dyn Env, s: &Sign, name: &str) {
    let id = weaver_id(env, s, name);
    traced(env, "BaseEntity.QueueSyncVar", s.id, &[("nameID", Value::from(id))], |env| env.queue_sync_var(id));
}

/// port: Signage.set_EaselId
/// port: PhotoFrame.set_EaselId
/// — queued when it changes.
pub fn set_easel_id(env: &mut dyn Env, s: &mut Sign, value: u64) {
    traced(env, &format!("{}.set_EaselId", s.class.name()), s.id, &[("value", Value::from(value))], |env| {
        if s.easel_id != value {
            s.easel_id = value;
            queue(env, s, "EaselId");
        }
    })
}

/// port: OrnateFrame.set_FrameText — null and "" differ (`EqualityComparer<string>`).
pub fn set_frame_text(env: &mut dyn Env, s: &mut Sign, value: Option<String>) {
    let arg = value.clone().map_or(Value::Null, Value::from);
    traced(env, "OrnateFrame.set_FrameText", s.id, &[("value", arg)], |env| {
        if s.frame_text != value {
            s.frame_text = value;
            queue(env, s, "FrameText");
        }
    })
}

/// port: OrnateFrame.set_TextColour — `Color.Equals`: per component `float.Equals` (NaN equals NaN).
pub fn set_text_colour(env: &mut dyn Env, s: &mut Sign, value: [f32; 4]) {
    traced(env, "OrnateFrame.set_TextColour", s.id, &[("value", color_val(value))], |env| {
        let same = s.text_colour.iter().zip(value).all(|(&a, b)| a == b || (a.is_nan() && b.is_nan()));
        if !same {
            s.text_colour = value;
            queue(env, s, "TextColour");
        }
    })
}

/// port: ShutterFrame.set_IsShutterOpen
pub fn set_shutter_open(env: &mut dyn Env, s: &mut Sign, value: bool) {
    traced(env, "ShutterFrame.set_IsShutterOpen", s.id, &[("value", Value::from(value))], |env| {
        if s.shutter_open != value {
            s.shutter_open = value;
            queue(env, s, "IsShutterOpen");
        }
    })
}

/// port: OrnateFrame.SetFrameText
pub fn ornate_set_frame_text(env: &mut dyn Env, s: &mut Sign, text: Option<String>) {
    let arg = text.clone().map_or(Value::Null, Value::from);
    traced(env, "OrnateFrame.SetFrameText", s.id, &[("text", arg)], |env| set_frame_text(env, s, text))
}

/// port: OrnateFrame.SetTextColour
pub fn ornate_set_text_colour(env: &mut dyn Env, s: &mut Sign, colour: [f32; 4]) {
    traced(env, "OrnateFrame.SetTextColour", s.id, &[("colour", color_val(colour))], |env| set_text_colour(env, s, colour))
}

/// port: OrnateFrame.ServerInit — after the base's (`Signage`-less PhotoFrame: nothing of ours),
/// `TextColour = Color.black`.
pub fn ornate_server_init(env: &mut dyn Env, s: &mut Sign) {
    traced(env, "OrnateFrame.ServerInit", s.id, &[], |env| set_text_colour(env, s, BLACK))
}

/// port: ShutterFrame.RPC_ToggleShutter
pub fn toggle_shutter(env: &mut dyn Env, s: &mut Sign) {
    traced(env, "ShutterFrame.RPC_ToggleShutter", s.id, &[], |env| {
        let open = !s.shutter_open;
        set_shutter_open(env, s, open)
    })
}

/// port: ShutterFrame.OnFlagToggled — its IO child's flag: open while that is off.
pub fn shutter_flag_toggled(env: &mut dyn Env, s: &mut Sign, state: bool) {
    traced(env, "ShutterFrame.OnFlagToggled", s.id, &[("state", Value::from(state))], |env| {
        if s.shutter_open == state {
            set_shutter_open(env, s, !state);
        }
    })
}

/// The Signage / PhotoFrame declaration of `WriteSyncVar` (a subclass's `base.` call).
pub fn base_write(env: &mut dyn Env, s: &Sign, id: u8, out: &mut Vec<u8>) -> bool {
    traced(env, &format!("{}.WriteSyncVar", s.class.name()), s.id, &[("id", Value::from(id))], |_| {
        if id != 0 || !has_easel(s) {
            return false;
        }
        out.extend_from_slice(&s.easel_id.to_le_bytes());
        true
    })
}

fn write_string(out: &mut Vec<u8>, v: Option<&str>) {
    let b = v.unwrap_or_default().as_bytes();
    out.extend_from_slice(&(b.len() as u32).to_le_bytes());
    out.extend_from_slice(b);
}

/// port: Signage.WriteSyncVar
/// port: PhotoFrame.WriteSyncVar
/// port: OrnateFrame.WriteSyncVar
/// port: ShutterFrame.WriteSyncVar
/// — the most derived declaration's vars, else its base's; false = no such var.
pub fn write_sync_var(env: &mut dyn Env, s: &Sign, id: u8, out: &mut Vec<u8>) -> bool {
    let args = [("id", Value::from(id))];
    match s.frame {
        Frame::Ornate => traced(env, "OrnateFrame.WriteSyncVar", s.id, &args, |env| match id {
            1 => {
                write_string(out, s.frame_text.as_deref());
                true
            }
            2 => {
                s.text_colour.iter().for_each(|c| out.extend_from_slice(&c.to_le_bytes()));
                true
            }
            _ => base_write(env, s, id, out),
        }),
        Frame::Shutter => traced(env, "ShutterFrame.WriteSyncVar", s.id, &args, |env| match id {
            1 => {
                out.push(u8::from(s.shutter_open));
                true
            }
            _ => base_write(env, s, id, out),
        }),
        Frame::Plain => base_write(env, s, id, out),
    }
}

/// The derived class's own autosaved var ids, after its base's `EaselId`.
fn own_vars(s: &Sign) -> &'static [u8] {
    match s.frame {
        Frame::Ornate => &[1, 2],
        Frame::Shutter => &[1],
        Frame::Plain => &[],
    }
}

fn derived_name(s: &Sign) -> &'static str {
    match s.frame {
        Frame::Ornate => "OrnateFrame",
        Frame::Shutter => "ShutterFrame",
        Frame::Plain => s.class.name(),
    }
}

/// The Signage / PhotoFrame declaration of `WriteAutoSaveSyncVars` (a subclass's `base.` call):
/// `EaselId` through the virtual `WriteSyncVar`.
pub fn write_autosave_base(env: &mut dyn Env, s: &Sign, out: &mut Vec<u8>) {
    traced(env, &format!("{}.WriteAutoSaveSyncVars", s.class.name()), s.id, &[], |env| {
        write_sync_var(env, s, 0, out);
    })
}

/// port: Signage.WriteAutoSaveSyncVars
/// port: PhotoFrame.WriteAutoSaveSyncVars
/// port: OrnateFrame.WriteAutoSaveSyncVars
/// port: ShutterFrame.WriteAutoSaveSyncVars
/// — the base's then the class's own, each through the virtual `WriteSyncVar`.
pub fn write_autosave(env: &mut dyn Env, s: &Sign, out: &mut Vec<u8>) {
    if !has_easel(s) {
        return;
    }
    if s.frame == Frame::Plain {
        return write_autosave_base(env, s, out);
    }
    traced(env, &format!("{}.WriteAutoSaveSyncVars", derived_name(s)), s.id, &[], |env| {
        write_autosave_base(env, s, out);
        for &id in own_vars(s) {
            write_sync_var(env, s, id, out);
        }
    })
}

/// port: Signage.AutoSaveSyncVars
/// port: PhotoFrame.AutoSaveSyncVars
/// port: OrnateFrame.AutoSaveSyncVars
/// port: ShutterFrame.AutoSaveSyncVars
/// — the vars into `_autosaveBuffer` (`buffer`: replaced by an exact-size one only when too
/// short, so a shorter write leaves the old tail), which becomes `baseEntity.syncVars` whole.
/// `None` for a class with no vars (the base's `false`: no `syncVars`).
pub fn auto_save(env: &mut dyn Env, s: &Sign, buffer: &mut Vec<u8>) -> Option<Vec<u8>> {
    if !has_easel(s) {
        return None;
    }
    traced(env, &format!("{}.AutoSaveSyncVars", derived_name(s)), s.id, &[], |env| {
        let mut w = Vec::new();
        write_autosave(env, s, &mut w);
        if buffer.len() < w.len() {
            *buffer = vec![0; w.len()];
        }
        buffer[..w.len()].copy_from_slice(&w);
        true
    });
    Some(buffer.clone())
}

fn base_on(env: &mut dyn Env, s: &mut Sign, id: u8, r: &mut dyn SyncRead) -> bool {
    traced(env, &format!("{}.OnSyncVar", s.class.name()), s.id, &[("id", Value::from(id))], |_| {
        if id != 0 || !has_easel(s) {
            return false;
        }
        if let Some(v) = r.entity_id() {
            s.easel_id = v;
        }
        true
    })
}

/// port: Signage.OnSyncVar
/// port: PhotoFrame.OnSyncVar
/// port: OrnateFrame.OnSyncVar
/// port: ShutterFrame.OnSyncVar
/// — the mirror of [`write_sync_var`]; a read that throws leaves the var.
pub fn on_sync_var(env: &mut dyn Env, s: &mut Sign, id: u8, r: &mut dyn SyncRead) -> bool {
    let args = [("id", Value::from(id))];
    match s.frame {
        Frame::Ornate => traced(env, "OrnateFrame.OnSyncVar", s.id, &args, |env| match id {
            1 => {
                if let Some(t) = r.string() {
                    s.frame_text = Some(t);
                }
                true
            }
            2 => {
                if let Some(c) = r.color() {
                    s.text_colour = c;
                }
                true
            }
            _ => base_on(env, s, id, r),
        }),
        Frame::Shutter => traced(env, "ShutterFrame.OnSyncVar", s.id, &args, |env| match id {
            1 => {
                if let Some(b) = r.bool() {
                    s.shutter_open = b;
                }
                true
            }
            _ => base_on(env, s, id, r),
        }),
        Frame::Plain => base_on(env, s, id, r),
    }
}

/// port: Signage.ReadAutoSaveSyncVars
/// port: PhotoFrame.ReadAutoSaveSyncVars
/// port: OrnateFrame.ReadAutoSaveSyncVars
/// port: ShutterFrame.ReadAutoSaveSyncVars
pub fn read_autosave(env: &mut dyn Env, s: &mut Sign, r: &mut dyn SyncRead) {
    if !has_easel(s) {
        return;
    }
    let class = s.class.name();
    let derived = derived_name(s);
    let own = own_vars(s);
    let base = |env: &mut dyn Env, s: &mut Sign, r: &mut dyn SyncRead| {
        traced(env, &format!("{class}.ReadAutoSaveSyncVars"), s.id, &[], |env| {
            on_sync_var(env, s, 0, r);
        })
    };
    if own.is_empty() {
        return base(env, s, r);
    }
    let id = s.id;
    traced(env, &format!("{derived}.ReadAutoSaveSyncVars"), id, &[], |env| {
        base(env, s, r);
        for &v in own {
            on_sync_var(env, s, v, r);
        }
    })
}

/// port: Signage.ResetSyncVars
/// port: PhotoFrame.ResetSyncVars
/// — BaseEntity.ResetState, as the destroyed sign goes to the prefab pool.
pub fn reset_sync_vars(s: &mut Sign) {
    s.easel_id = 0;
}

/// port: Signage.AutoLoadSyncVars
/// port: PhotoFrame.AutoLoadSyncVars
/// port: OrnateFrame.AutoLoadSyncVars
/// port: ShutterFrame.AutoLoadSyncVars
/// — `syncVars` present: read them in save order (a stale tail is never reached).
pub fn auto_load(env: &mut dyn Env, s: &mut Sign, sync_vars: Option<&mut dyn SyncRead>) -> bool {
    if !has_easel(s) {
        return false;
    }
    let id = s.id;
    traced(env, &format!("{}.AutoLoadSyncVars", derived_name(s)), id, &[], |env| {
        if let Some(r) = sync_vars {
            read_autosave(env, s, r);
        }
        true
    })
}
