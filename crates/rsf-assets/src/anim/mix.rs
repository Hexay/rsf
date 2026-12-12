//! Weighted blending of sampled clip channels per (target, property), in Unity space.

use super::clip::{Clip, Property, value};

const PROPS: usize = 4;

fn slot(p: Property) -> usize {
    match p {
        Property::Position => 0,
        Property::Rotation => 1,
        Property::Scale => 2,
        Property::Euler => 3,
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct Acc {
    v: [f32; 4],
    w: f32,
}

/// Accumulates `Σ w·value` per target and property. Quaternions are sign-aligned to the first
/// one added before summing (so q and -q do not cancel) and normalized on read.
#[derive(Debug, Default)]
pub struct Mixer {
    acc: Vec<[Acc; PROPS]>,
    touched: Vec<usize>,
    values: Vec<f32>,
}

impl Mixer {
    pub fn clear(&mut self) {
        for &t in &self.touched {
            self.acc[t] = [Acc::default(); PROPS];
        }
        self.touched.clear();
    }

    pub fn add(&mut self, target: usize, property: Property, mut v: [f32; 4], w: f32) {
        if self.acc.len() <= target {
            self.acc.resize(target + 1, [Acc::default(); PROPS]);
        }
        if w <= 0.0 {
            return;
        }
        if self.acc[target].iter().all(|a| a.w == 0.0) {
            self.touched.push(target);
        }
        let a = &mut self.acc[target][slot(property)];
        if property == Property::Rotation && a.w > 0.0 {
            let dot: f32 = (0..4).map(|i| a.v[i] * v[i]).sum();
            if dot < 0.0 {
                v = v.map(|x| -x);
            }
        }
        for (s, x) in a.v.iter_mut().zip(v) {
            *s += x * w;
        }
        a.w += w;
    }

    /// Samples `clip` at clip time `t` and adds every channel whose `targets` entry is bound.
    pub fn add_clip(&mut self, clip: &Clip, t: f32, w: f32, targets: &[Option<usize>]) {
        let mut values = std::mem::take(&mut self.values);
        clip.sample(clip.time_at(t), &mut values);
        for (ch, target) in clip.channels.iter().zip(targets) {
            if let Some(target) = *target {
                self.add(target, ch.property, value(&values, ch), w);
            }
        }
        self.values = values;
    }

    /// The blended value (weight-normalized) and total weight; None when nothing drove it.
    pub fn get(&self, target: usize, property: Property) -> Option<([f32; 4], f32)> {
        let a = self.acc.get(target)?[slot(property)];
        if a.w <= 0.0 {
            return None;
        }
        let mut v = a.v.map(|x| x / a.w);
        if property == Property::Rotation {
            let n = v.iter().map(|x| x * x).sum::<f32>().sqrt();
            if n > 0.0 {
                v = v.map(|x| x / n);
            }
        }
        Some((v, a.w))
    }
}
