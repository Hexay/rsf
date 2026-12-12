//! A Mecanim clip's curves, decoded once: streamed (cubic segments), dense (sampled frames,
//! linear between them) and constant, indexed in that order.

use crate::reader::bad;
use crate::typed::MuscleClip;
use std::io;

/// A streamed key: from `time` until the curve's next key the value is the cubic
/// `((c0 dt + c1) dt + c2) dt + c3`, `dt = t - time`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Key {
    pub time: f32,
    pub coeff: [f32; 4],
}

impl Key {
    pub fn eval(&self, t: f32) -> f32 {
        let [a, b, c, d] = self.coeff;
        // A key at -FLT_MAX holds the value before the first real key.
        if self.time < -1e30 {
            return d;
        }
        let dt = t - self.time;
        ((a * dt + b) * dt + c) * dt + d
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Dense {
    pub frames: usize,
    pub curves: usize,
    pub rate: f32,
    pub begin: f32,
    pub samples: Vec<f32>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Curves {
    /// Per streamed curve, its keys in time order.
    pub streamed: Vec<Vec<Key>>,
    pub dense: Dense,
    pub constant: Vec<f32>,
}

fn words(b: &[u8]) -> impl Iterator<Item = u32> + '_ {
    b.as_chunks::<4>().0.iter().map(|w| u32::from_le_bytes(*w))
}

fn floats(b: &[u8]) -> Vec<f32> {
    words(b).map(f32::from_bits).collect()
}

/// Frames of `{time f32, key count u32, keys {curve u32, coefficients 4 x f32}}`.
pub fn parse_streamed(data: &[u32], curve_count: usize) -> io::Result<Vec<Vec<Key>>> {
    let mut curves = vec![Vec::new(); curve_count];
    let mut at = 0;
    while at < data.len() {
        let header = data.get(at..at + 2).ok_or_else(|| bad("truncated streamed frame"))?;
        let (time, n) = (f32::from_bits(header[0]), header[1] as usize);
        at += 2;
        let keys = data
            .get(at..at + n * 5)
            .ok_or_else(|| bad(format!("streamed frame at {time} overruns its {n} keys")))?;
        for k in keys.as_chunks::<5>().0 {
            let curve = curves
                .get_mut(k[0] as usize)
                .ok_or_else(|| bad(format!("streamed key for curve {} of {curve_count}", k[0])))?;
            curve.push(Key {
                time,
                coeff: [1, 2, 3, 4].map(|i| f32::from_bits(k[i])),
            });
        }
        at += n * 5;
    }
    Ok(curves)
}

fn eval_streamed(keys: &[Key], t: f32) -> f32 {
    match keys.partition_point(|k| k.time <= t) {
        0 => keys.first().map_or(0.0, |k| k.coeff[3]),
        i => keys[i - 1].eval(t),
    }
}

impl Curves {
    pub fn from_muscle(m: &MuscleClip<'_>) -> io::Result<Self> {
        let raw: Vec<u32> = words(m.streamed).collect();
        let streamed = parse_streamed(&raw, m.streamed_curve_count as usize)?;
        let d = &m.dense;
        let dense = Dense {
            frames: d.frame_count.max(0) as usize,
            curves: d.curve_count as usize,
            rate: d.sample_rate,
            begin: d.begin_time,
            samples: floats(d.samples),
        };
        if dense.samples.len() < dense.frames * dense.curves {
            return Err(bad(format!(
                "dense clip has {} samples for {} x {}",
                dense.samples.len(),
                dense.frames,
                dense.curves
            )));
        }
        Ok(Self {
            streamed,
            dense,
            constant: floats(m.constant),
        })
    }

    pub fn len(&self) -> usize {
        self.streamed.len() + self.dense.curves + self.constant.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Every curve at clip time `t`; `out` is resized to [`Self::len`].
    pub fn sample(&self, t: f32, out: &mut Vec<f32>) {
        out.clear();
        out.extend(self.streamed.iter().map(|k| eval_streamed(k, t)));
        let d = &self.dense;
        if d.curves > 0 && d.frames > 0 {
            let f = ((t - d.begin) * d.rate).clamp(0.0, (d.frames - 1) as f32);
            let (i0, w) = (f.floor() as usize, f.fract());
            let i1 = (i0 + 1).min(d.frames - 1);
            let row = |i: usize| &d.samples[i * d.curves..(i + 1) * d.curves];
            out.extend(row(i0).iter().zip(row(i1)).map(|(a, b)| a + (b - a) * w));
        } else {
            out.extend(std::iter::repeat_n(0.0, d.curves));
        }
        out.extend_from_slice(&self.constant);
    }
}
