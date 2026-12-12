//! The speaker link of AudioVisualisationEntity (AV light, disco floor, laser light) and
//! ConnectedSpeaker: when power arrives (Reserved8) each looks upstream along its inputs for an
//! audio source and tells clients which one it plays.

use std::collections::BTreeMap;

use crate::graph::{Io, RESERVED8};

pub const PLAY_AUDIO_FROM: &str = "Client_PlayAudioFrom";
pub const STOP_PLAYING_AUDIO: &str = "Client_StopPlayingAudio";

/// `BoomBox.BacktrackLength` (a saved convar, default 30).
const BACKTRACK_LENGTH: i32 = 30;

/// Each listener's `connectedTo` uid (absent = unset), and the `ClientRPC`s in call order:
/// (listener, rpc, net id argument).
#[derive(Debug, Default)]
pub struct Audio {
    pub links: BTreeMap<u64, u64>,
    pub rpcs: Vec<(u64, &'static str, u64)>,
}

/// `TryGetComponent<AudioVisualisationEntity>`: the class and its subclasses.
fn is_visualiser(ty: &str) -> bool {
    matches!(ty, "AudioVisualisationEntity" | "AudioVisualisationEntityLight" | "DiscoFloor" | "LaserLight")
}

/// `IAudioConnectionSource`.
fn is_source(io: &Io, id: u64) -> bool {
    matches!(io.n(id).ty.as_str(), "DeployableBoomBox" | "MicrophoneStandIOEntity")
}

pub fn is_listener(ty: &str) -> bool {
    is_visualiser(ty) || ty == "ConnectedSpeaker"
}

/// port: AudioVisualisationEntity.OnFlagsChanged — on a
/// Reserved8 change.
/// port: ConnectedSpeaker.OnFlagsChanged
pub fn on_flags_changed(io: &mut Io, id: u64, old: i32) {
    crate::trace::mark("ConnectedSpeaker.OnFlagsChanged");
    let on = io.n(id).has(RESERVED8);
    if on == (old & RESERVED8 != 0) {
        return;
    }
    if is_visualiser(&io.n(id).ty) {
        if on {
            let mut depth = BACKTRACK_LENGTH * 4;
            let src = visualiser_source(io, id, id, &mut depth);
            if let Some(s) = src {
                io.audio.rpcs.push((id, PLAY_AUDIO_FROM, s));
            }
            set_link(io, id, src);
        }
    } else if on {
        let mut depth = BACKTRACK_LENGTH;
        if let Some(s) = speaker_source(io, id, id, &mut depth) {
            io.audio.rpcs.push((id, PLAY_AUDIO_FROM, s));
            set_link(io, id, Some(s));
        }
    } else if let Some(&uid) = io.audio.links.get(&id) {
        io.audio.rpcs.push((id, STOP_PLAYING_AUDIO, uid));
        set_link(io, id, None);
    }
}

fn set_link(io: &mut Io, id: u64, to: Option<u64>) {
    match to {
        Some(t) => io.audio.links.insert(id, t),
        None => io.audio.links.remove(&id),
    };
}

/// port: AudioVisualisationEntity.GetAudioSource — a linked visualiser upstream answers with its
/// link's entity (null when gone, ending the search).
fn visualiser_source(io: &Io, this: u64, at: u64, depth: &mut i32) -> Option<u64> {
    if *depth <= 0 {
        return None;
    }
    for i in 0..io.n(at).inputs.len() {
        let c = io.connected(at, i, true);
        if c == Some(this) {
            return None;
        }
        let Some(c) = c else { continue };
        if is_source(io, c) {
            return Some(c);
        }
        if is_visualiser(&io.n(c).ty)
            && let Some(&l) = io.audio.links.get(&c)
        {
            return io.nodes.get(&l).filter(|n| !n.destroyed).map(|_| l);
        }
        *depth -= 1;
        if let Some(r) = visualiser_source(io, this, c, depth).filter(|&r| is_source(io, r)) {
            return Some(r);
        }
    }
    None
}

/// port: ConnectedSpeaker.GetConnectionSource
fn speaker_source(io: &Io, this: u64, at: u64, depth: &mut i32) -> Option<u64> {
    crate::trace::mark("ConnectedSpeaker.GetConnectionSource");
    if *depth <= 0 {
        return None;
    }
    for i in 0..io.n(at).inputs.len() {
        let c = io.connected(at, i, true);
        if c == Some(this) {
            return None;
        }
        let Some(c) = c else { continue };
        if is_source(io, c) {
            return Some(c);
        }
        *depth -= 1;
        if let Some(r) = speaker_source(io, this, c, depth) {
            return Some(r);
        }
    }
    None
}
