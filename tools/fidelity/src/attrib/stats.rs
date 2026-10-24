//! Per-class error statistics of one aligned frame pair. "Shade" error is what a colour offset
//! removes: per class over the frame (`de_global`), or per class within each `TILE` px tile
//! (`de_local`, also absorbing smooth lighting gradients). What survives the local offset is
//! texture, structure and placement: content the two renderers draw differently.

use super::classes::Class;
use crate::color::{Lab, ciede2000, luminance, srgb_to_lab, srgb_to_linear};
use serde::Serialize;
use std::collections::HashMap;

/// Tile edge for the local shade offset, in reference pixels.
pub const TILE: usize = 48;

#[derive(Debug, Clone, Serialize)]
pub struct ClassStats {
    pub class: Class,
    pub pixels: usize,
    /// Share of the compared pixels.
    pub area: f64,
    pub de_mean: f64,
    /// Share of the frame's summed ΔE (= the class's contribution to `de_mean`).
    pub de_share: f64,
    /// Contribution to the frame's mean ΔE (de_mean × area).
    pub de_contrib: f64,
    /// Ours − vanilla: CIELAB L*, chroma C*, a*, b* means.
    pub d_l: f64,
    pub d_c: f64,
    pub d_a: f64,
    pub d_b: f64,
    /// log2 of the mean linear luminance ratio, ours / vanilla.
    pub ev: f64,
    pub ssim: f64,
    /// ΔE after removing the class's mean Lab offset.
    pub de_global: f64,
    /// ΔE after removing the class's mean Lab offset per tile.
    pub de_local: f64,
}

/// Per-pixel inputs at the reference's size; `keep` false = not compared.
pub struct PairPixels<'a> {
    pub w: usize,
    pub reference: &'a [[f32; 3]],
    pub ours: &'a [[f32; 3]],
    pub classes: &'a [Class],
    pub keep: &'a [bool],
    pub ssim: &'a [f32],
}

pub struct Analysis {
    pub stats: Vec<ClassStats>,
    /// ΔE per pixel after the local shade offset (0 where not compared).
    pub de_local: Vec<f32>,
    /// L* ours − vanilla per pixel.
    pub d_l: Vec<f32>,
}

#[derive(Default, Clone, Copy)]
struct Sum {
    n: usize,
    d: [f64; 3],
}

impl Sum {
    fn add(&mut self, a: &Lab, b: &Lab) {
        self.n += 1;
        (0..3).for_each(|c| self.d[c] += f64::from(b[c] - a[c]));
    }
    fn mean(&self) -> [f32; 3] {
        self.d.map(|v| (v / self.n.max(1) as f64) as f32)
    }
}

fn shifted(b: &Lab, off: [f32; 3]) -> Lab {
    [b[0] - off[0], b[1] - off[1], b[2] - off[2]]
}

fn chroma(l: &Lab) -> f32 {
    l[1].hypot(l[2])
}

pub fn analyse(p: &PairPixels) -> Analysis {
    let lab_a: Vec<Lab> = p.reference.iter().map(|c| srgb_to_lab(*c)).collect();
    let lab_b: Vec<Lab> = p.ours.iter().map(|c| srgb_to_lab(*c)).collect();
    let tile = |i: usize| ((i % p.w) / TILE, (i / p.w) / TILE);
    let mut global: HashMap<Class, Sum> = HashMap::new();
    let mut local: HashMap<(Class, (usize, usize)), Sum> = HashMap::new();
    for i in (0..lab_a.len()).filter(|i| p.keep[*i]) {
        global
            .entry(p.classes[i])
            .or_default()
            .add(&lab_a[i], &lab_b[i]);
        local
            .entry((p.classes[i], tile(i)))
            .or_default()
            .add(&lab_a[i], &lab_b[i]);
    }
    let mut de_local = vec![0.0f32; lab_a.len()];
    let mut d_l = vec![0.0f32; lab_a.len()];
    #[derive(Default)]
    struct Acc {
        de: f64,
        dc: f64,
        lum: [f64; 2],
        ssim: f64,
        de_g: f64,
        de_l: f64,
    }
    let mut acc: HashMap<Class, Acc> = HashMap::new();
    let mut total_de = 0.0;
    for i in (0..lab_a.len()).filter(|i| p.keep[*i]) {
        let (a, b, class) = (&lab_a[i], &lab_b[i], p.classes[i]);
        let de = f64::from(ciede2000(*a, *b));
        let g = global[&class].mean();
        let l = local[&(class, tile(i))].mean();
        de_local[i] = ciede2000(*a, shifted(b, l));
        d_l[i] = b[0] - a[0];
        let e = acc.entry(class).or_default();
        e.de += de;
        e.dc += f64::from(chroma(b) - chroma(a));
        e.lum[0] += f64::from(luminance(p.reference[i].map(srgb_to_linear)));
        e.lum[1] += f64::from(luminance(p.ours[i].map(srgb_to_linear)));
        e.ssim += f64::from(p.ssim[i]);
        e.de_g += f64::from(ciede2000(*a, shifted(b, g)));
        e.de_l += f64::from(de_local[i]);
        total_de += de;
    }
    let kept = p.keep.iter().filter(|k| **k).count().max(1) as f64;
    let stats = Class::ALL
        .iter()
        .filter_map(|c| {
            let (e, s) = (acc.get(c)?, global.get(c)?);
            let n = s.n as f64;
            let m = s.mean();
            Some(ClassStats {
                class: *c,
                pixels: s.n,
                area: n / kept,
                de_mean: e.de / n,
                de_share: e.de / total_de.max(1e-9),
                de_contrib: e.de / kept,
                d_l: f64::from(m[0]),
                d_c: e.dc / n,
                d_a: f64::from(m[1]),
                d_b: f64::from(m[2]),
                ev: (e.lum[1].max(1e-9) / e.lum[0].max(1e-9)).log2(),
                ssim: e.ssim / n,
                de_global: e.de_g / n,
                de_local: e.de_l / n,
            })
        })
        .collect();
    Analysis {
        stats,
        de_local,
        d_l,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_uniform_offset_is_all_shade() {
        let n = 64;
        let reference: Vec<[f32; 3]> = (0..n).map(|i| [0.2 + 0.005 * i as f32, 0.4, 0.3]).collect();
        let ours: Vec<[f32; 3]> = reference.iter().map(|c| c.map(|v| v * 0.8)).collect();
        let classes = vec![Class::Terrain; n];
        let p = PairPixels {
            w: 8,
            reference: &reference,
            ours: &ours,
            classes: &classes,
            keep: &vec![true; n],
            ssim: &vec![1.0; n],
        };
        let a = analyse(&p);
        let s = &a.stats[0];
        assert_eq!((s.class, s.pixels), (Class::Terrain, n));
        assert!(s.de_mean > 3.0 && s.d_l < 0.0 && s.ev < -0.3, "{s:?}");
        assert!(s.de_global < 0.25 * s.de_mean, "{s:?}");
        assert!((s.de_share - 1.0).abs() < 1e-9);
    }
}
