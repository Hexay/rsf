//! Mecanim animation for Generic rigs, Bevy-free and in Unity space: curves decoded from an
//! `AnimationClip`'s muscle clip, bindings mapped to transform properties by path CRC32, an
//! AnimatorController interpreter (`Animator`: parameters, state machine, blend trees,
//! cross-fades) and a pose mixer. Humanoid muscle retargeting is not implemented.
//! docs/client/ANIMATION.md.

mod animator;
mod blend;
mod clip;
mod curves;
mod graph;
mod machine;
mod mix;
mod params;
mod paths;

pub use animator::{Animator, Sample};
pub use blend::{Leaf, cycle_length, leaves, weights_1d};
pub use clip::{Channel, Clip, Property, value};
pub use curves::{Curves, Dense, Key, parse_streamed};
pub use graph::{Graph, LayerDef};
pub use machine::{LayerRun, Playing, crossed};
pub use mix::Mixer;
pub use params::{ParamKind, ParamValue, Params, smooth_damp};
pub use paths::{PathIndex, avatar_root, relative};

/// CRC-32 (IEEE, reflected): how Unity hashes transform paths, parameter and state names
/// (`Animator.StringToHash`).
pub const fn crc32(s: &str) -> u32 {
    let (bytes, mut crc, mut i) = (s.as_bytes(), !0u32, 0);
    while i < bytes.len() {
        crc ^= bytes[i] as u32;
        let mut k = 0;
        while k < 8 {
            crc = (crc >> 1) ^ (0xedb8_8320 & (crc & 1).wrapping_neg());
            k += 1;
        }
        i += 1;
    }
    !crc
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_census;
#[cfg(test)]
mod tests_controller;
#[cfg(test)]
mod tests_install;
#[cfg(test)]
mod tests_machine;
