//! A clip ready to sample: its curves plus which transform property each binding drives.

use super::curves::Curves;
use crate::reader::bad;
use crate::typed::{AnimationClip, GenericBinding};
use std::io;

const TYPE_TRANSFORM: i32 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Property {
    /// Local position, 3 curves.
    Position,
    /// Local rotation quaternion x, y, z, w; 4 curves.
    Rotation,
    Scale,
    /// Local Euler angles in degrees (Unity order z, x, y); 3 curves.
    Euler,
}

impl Property {
    fn of(b: &GenericBinding) -> Option<Self> {
        if b.type_id != TYPE_TRANSFORM {
            return None;
        }
        match b.attribute {
            1 => Some(Self::Position),
            2 => Some(Self::Rotation),
            3 => Some(Self::Scale),
            4 => Some(Self::Euler),
            _ => None,
        }
    }

    pub fn width(self) -> usize {
        match self {
            Self::Rotation => 4,
            _ => 3,
        }
    }
}

/// One animated transform property: `width` curves from `curve`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Channel {
    /// CRC32 of the transform path relative to the Animator's GameObject.
    pub path: u32,
    pub property: Property,
    pub curve: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Clip {
    pub name: String,
    pub start: f32,
    pub stop: f32,
    pub looping: bool,
    pub curves: Curves,
    pub channels: Vec<Channel>,
    /// Bindings that are not transform properties (muscles, materials, ...): not sampled.
    pub other_bindings: usize,
}

impl Clip {
    pub fn from_typed(c: &AnimationClip<'_>) -> io::Result<Self> {
        let curves = Curves::from_muscle(&c.muscle)?;
        let (mut channels, mut other_bindings, mut next) = (Vec::new(), 0, 0);
        for b in &c.bindings {
            match Property::of(b) {
                Some(property) => {
                    channels.push(Channel {
                        path: b.path,
                        property,
                        curve: next,
                    });
                    next += property.width();
                }
                None => {
                    other_bindings += 1;
                    next += 1;
                }
            }
        }
        if next != curves.len() {
            return Err(bad(format!(
                "clip {}: bindings take {next} curves, the clip has {}",
                c.name,
                curves.len()
            )));
        }
        Ok(Self {
            name: c.name.to_string(),
            start: c.muscle.start_time,
            stop: c.muscle.stop_time,
            looping: c.muscle.loop_time,
            curves,
            channels,
            other_bindings,
        })
    }

    pub fn duration(&self) -> f32 {
        (self.stop - self.start).max(0.0)
    }

    /// Clip time for `t` seconds of playback: wrapped when looping, else held at the end.
    pub fn time_at(&self, t: f32) -> f32 {
        let d = self.duration();
        if d <= 0.0 {
            return self.start;
        }
        if self.looping {
            self.start + t.rem_euclid(d)
        } else {
            self.start + t.clamp(0.0, d)
        }
    }

    /// Every curve at clip time `t` (see [`Self::time_at`]); read a channel with [`value`].
    pub fn sample(&self, t: f32, out: &mut Vec<f32>) {
        self.curves.sample(t, out);
    }
}

/// A channel's components out of [`Clip::sample`]'s values (unused lanes 0).
pub fn value(values: &[f32], ch: &Channel) -> [f32; 4] {
    let mut v = [0.0; 4];
    let n = ch.property.width();
    v[..n].copy_from_slice(&values[ch.curve..ch.curve + n]);
    v
}
