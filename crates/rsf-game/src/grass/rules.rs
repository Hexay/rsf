//! Vanilla's per-cell foliage placement (the client's `FoliagePlacement` compute kernel
//! `CSMain`, read from its DXBC; our own code). One cell per square metre of Unity world; every
//! random draw is seeded from the cell's integer coordinates and the placement's seed, so a map
//! always grows the same foliage. Semantics: `docs/client/GRASS.md`.

/// Noise frequency (`FoliagePlacement.frequency`).
const NOISE_FREQUENCY: f32 = 0.05;
const F2: f32 = 0.366_025_42;
const G2: f32 = 0.211_324_87;
/// The kernel's simplex amplitude (`0x4203f5c3`).
const NOISE_AMPLITUDE: f32 = 32.99;
const UNIT: f32 = 1.0 / 4_294_967_296.0;
const ANGLE: f32 = std::f32::consts::TAU / 4_294_967_296.0;

/// `SpawnFilter`: enum masks, -1 = any.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Filter {
    pub splat: i32,
    pub biome: i32,
    pub topology_any: i32,
    pub topology_all: i32,
    pub topology_not: i32,
}

/// One `FoliagePlacement`'s placement inputs.
#[derive(Debug, Clone, PartialEq)]
pub struct Rule {
    pub filter: Filter,
    /// Instances per cell; fractional part is a probability.
    pub density: f32,
    pub height_offset: f32,
    pub cutoff: f32,
    pub fade: f32,
    pub filter_scaling: f32,
    pub random_scaling: f32,
    pub range: (f32, f32),
    pub range_fade: f32,
    pub distance_scaling: f32,
    pub seed: u32,
}

/// What a cell's centre reads from the map layers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cell {
    pub topology: u32,
    /// One `TerrainBiome` bit.
    pub biome: u32,
    pub splat: [f32; 8],
    pub noise: f32,
}

/// One instance in its cell, before the camera-distance fade.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spot {
    /// Offset from the cell's corner, 0..1 on Unity x and z.
    pub offset: [f32; 2],
    /// Random and filter scaling.
    pub scale: f32,
    /// Yaw as a fraction of a turn.
    pub rotation: f32,
    /// The cell's density draw and this instance's index, for the distance fade.
    pub rand: f32,
    pub index: u32,
}

pub fn hash2(x: u32, y: u32) -> u32 {
    (x.wrapping_mul(0x5f35_6495) ^ y.wrapping_mul(0xe336_beb9)).wrapping_mul(0x5f35_6495)
}

/// The cell seed: `hash2` of its integer Unity coordinates.
pub fn cell_seed(cx: i32, cz: i32) -> u32 {
    hash2(cx as u32, cz as u32)
}

fn pcg_out(s: u32) -> u32 {
    let w = ((s >> ((s >> 28) + 4)) ^ s).wrapping_mul(277_803_737);
    (w >> 22) ^ w
}

fn lcg(s: u32) -> u32 {
    s.wrapping_mul(747_796_405).wrapping_add(2_891_336_453)
}

fn unit(s: u32) -> f32 {
    pcg_out(s) as f32 * UNIT
}

/// Corner gradient: the hash of the corner's float bit patterns as an angle.
fn grad(ix: f32, iy: f32, x: f32, y: f32) -> f32 {
    let a = hash2(ix.to_bits(), iy.to_bits()) as f32 * ANGLE;
    a.cos() * x + a.sin() * y
}

/// The kernel's 2D simplex noise at Unity (x, z), in about 0..1.
pub fn noise(x: f32, z: f32) -> f32 {
    let (px, py) = (x * NOISE_FREQUENCY, z * NOISE_FREQUENCY);
    let s = px + py;
    let (ix, iy) = ((px + s * F2).floor(), (py + s * F2).floor());
    let t = ix + iy;
    let (x0, y0) = (px - ix + t * G2, py - iy + t * G2);
    let (ox, oy) = if x0 >= y0 { (1.0, 0.0) } else { (0.0, 1.0) };
    let (x1, y1) = (x0 - ox + G2, y0 - oy + G2);
    let (x2, y2) = (x0 - 0.577_350_26, y0 - 0.577_350_26);
    let k = |x: f32, y: f32| (0.5 - x * x - y * y).max(0.0).powi(3);
    let n = k(x0, y0) * grad(ix, iy, x0, y0)
        + k(x1, y1) * grad(ix + ox, iy + oy, x1, y1)
        + k(x2, y2) * grad(ix + 1.0, iy + 1.0, x2, y2);
    n * NOISE_AMPLITUDE * 0.5 + 0.5
}

/// `SpawnFilter` topology tests; false rejects.
fn topology_ok(f: &Filter, topology: u32) -> bool {
    let t = topology as i32;
    if f.topology_any == 0 || (f.topology_any != -1 && t & f.topology_any == 0) {
        return false;
    }
    if f.topology_not != 0 && t & f.topology_not != 0 {
        return false;
    }
    f.topology_all == 0 || t & f.topology_all == f.topology_all
}

/// The summed weight of the filter's splats, saturated; 1 for any splat.
fn splat_factor(mask: i32, splat: &[f32; 8]) -> f32 {
    if mask == -1 {
        return 1.0;
    }
    let sum: f32 = (0..8)
        .filter(|i| mask & (1 << i) != 0)
        .map(|i| splat[i])
        .sum();
    sum.clamp(0.0, 1.0)
}

/// Every instance `rule` grows in a cell, at full density (the distance fade is per frame).
pub fn spots(rule: &Rule, cell: &Cell, seed: u32, out: &mut impl FnMut(Spot)) {
    let s0 = seed ^ rule.seed;
    let rand = unit(s0);
    if rand >= rule.density {
        return;
    }
    let s1 = lcg(s0);
    let f = &rule.filter;
    if !topology_ok(f, cell.topology) || (f.biome != -1 && f.biome & cell.biome as i32 == 0) {
        return;
    }
    let cutoff = rule.cutoff + rule.fade * unit(s1);
    let range_fade = rule.range_fade * unit(lcg(s1));
    let factor = splat_factor(f.splat, &cell.splat);
    let n = cell.noise * factor;
    if factor < cutoff || n < rule.range.0 - range_fade || n > rule.range.1 + range_fade {
        return;
    }
    let filter_scale = if rule.filter_scaling < 1.0 {
        factor * (1.0 - rule.filter_scaling) + rule.filter_scaling
    } else {
        1.0
    };
    let rs = rule.random_scaling;
    let mut s = s1;
    for index in 0..(rule.density as u32).max(1) { // as-ok: render
        let s_z = lcg(s);
        let s_scale = lcg(s_z);
        let s_rot = lcg(s_scale);
        out(Spot {
            offset: [unit(s), unit(s_z)],
            scale: (unit(s_scale) * 2.0 * rs - rs + 1.0) * filter_scale,
            rotation: unit(s_rot),
            rand,
            index,
        });
        s = lcg(s_rot);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule() -> Rule {
        Rule {
            filter: Filter {
                splat: 16,
                biome: 2,
                topology_any: -1,
                topology_all: 0,
                topology_not: 2048,
            },
            density: 3.0,
            height_offset: 0.0,
            cutoff: 0.25,
            fade: 0.05,
            filter_scaling: 1.0,
            random_scaling: 0.3,
            range: (0.0, 1.0),
            range_fade: 0.1,
            distance_scaling: 2.0,
            seed: 12345,
        }
    }

    fn cell() -> Cell {
        Cell {
            topology: 1,
            biome: 2,
            splat: [0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0],
            noise: 0.5,
        }
    }

    /// Jarzynski & Olano's `pcg_hash`, which the kernel splits into `lcg` and `pcg_out`.
    fn pcg_hash(input: u32) -> u32 {
        let state = input.wrapping_mul(747_796_405).wrapping_add(2_891_336_453);
        let word = ((state >> ((state >> 28) + 4)) ^ state).wrapping_mul(277_803_737);
        (word >> 22) ^ word
    }

    #[test]
    fn pcg_split_matches_the_reference_hash() {
        for x in [0u32, 1, 77, 0xdead_beef, u32::MAX] {
            assert_eq!(pcg_out(lcg(x)), pcg_hash(x));
        }
    }

    #[test]
    fn noise_stays_in_range_and_is_smooth() {
        let mut lo = f32::MAX;
        let mut hi = f32::MIN;
        for i in 0..2000 {
            let v = noise(i as f32 * 0.73 - 400.0, i as f32 * 1.31 - 300.0);
            lo = lo.min(v);
            hi = hi.max(v);
        }
        assert!(lo > -0.1 && hi < 1.1 && hi - lo > 0.4, "{lo}..{hi}");
        assert!((noise(10.0, 10.0) - noise(10.05, 10.0)).abs() < 0.02);
    }

    #[test]
    fn spots_are_deterministic_and_filtered() {
        let (r, c) = (rule(), cell());
        let mut a = Vec::new();
        spots(&r, &c, cell_seed(17, -4), &mut |s| a.push(s));
        let mut b = Vec::new();
        spots(&r, &c, cell_seed(17, -4), &mut |s| b.push(s));
        assert_eq!(a, b);
        assert_eq!(a.len(), 3);
        assert!(a.iter().all(|s| (0.7..=1.3).contains(&s.scale)));
        assert!(a.iter().all(|s| (0.0..=1.0).contains(&s.offset[0])));
        let mut road = c;
        road.topology = 2048;
        let mut n = 0;
        spots(&r, &road, cell_seed(17, -4), &mut |_| n += 1);
        assert_eq!(n, 0, "topology_not rejects");
        let mut sand = c;
        sand.splat = [0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        spots(&r, &sand, cell_seed(17, -4), &mut |_| n += 1);
        assert_eq!(n, 0, "splat factor below the cutoff rejects");
    }

    #[test]
    fn fractional_density_is_a_probability() {
        let mut r = rule();
        r.density = 0.25;
        let mut n = 0;
        for z in 0..100 {
            for x in 0..100 {
                spots(&r, &cell(), cell_seed(x, z), &mut |_| n += 1);
            }
        }
        assert!((2000..3000).contains(&n), "{n} of 10000 cells");
    }
}
