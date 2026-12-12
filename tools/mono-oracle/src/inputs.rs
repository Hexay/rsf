//! Fuzz inputs as f32 bit patterns: ordinary ranges mixed with the values ports get wrong (NaN,
//! ±inf, ±0, denormals, halves, values a few ulps off integers and angle boundaries).

pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed)
    }

    /// splitmix64.
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    pub fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }

    /// Uniform in [-m, m).
    pub fn sym(&mut self, m: f32) -> f32 {
        ((self.next() >> 40) as f32 / (1u64 << 24) as f32 * 2.0 - 1.0) * m
    }

    /// Nudges `x` by up to ±3 ulps.
    fn ulps(&mut self, x: f32) -> u32 {
        (x.to_bits() as i64 + self.below(7) as i64 - 3) as u32
    }
}

const SPECIALS: &[u32] = &[
    0x0000_0000, 0x8000_0000, 0x7f80_0000, 0xff80_0000, 0x7fc0_0000, 0xffc0_0000, 0x7f80_0001, 0x0000_0001,
    0x8000_0001, 0x007f_ffff, 0x0080_0000, 0x7f7f_ffff, 0xff7f_ffff, 0x3f00_0000, 0x3fc0_0000, 0x4020_0000,
    0xbf00_0000, 0x4334_0000, 0x43b4_0000, 0xc334_0000, 0xc3b4_0000, 0x4f00_0000, 0xcf00_0000, 0x4effffff,
    0x3f80_0000, 0xbf80_0000, 0x4b00_0000, 0x4b80_0000, 0x3400_0000,
];

fn special(r: &mut Rng) -> u32 {
    SPECIALS[r.below(SPECIALS.len() as u64) as usize]
}

/// Nudges `x` by up to ±3 ulps.
fn nudge(x: f32, r: &mut Rng) -> u32 {
    r.ulps(x)
}

pub fn f32_any(r: &mut Rng) -> u32 {
    match r.below(10) {
        0 => special(r),
        1 => r.next() as u32,
        2 => nudge(f32::from_bits(special(r)), r),
        3 => r.sym(1.0).to_bits(),
        4 => r.sym(1e4).to_bits(),
        5 => nudge(r.sym(2000.0).round() * 0.5, r),
        6 => r.sym(1e-3).to_bits(),
        _ => r.sym(720.0).to_bits(),
    }
}

/// Angles: mostly around multiples of 90°/180°/360° and ±1e5°, plus anything.
pub fn angle(r: &mut Rng) -> u32 {
    match r.below(4) {
        0 => nudge((r.below(17) as f32 - 8.0) * 90.0, r),
        1 => r.sym(1e5).to_bits(),
        _ => f32_any(r),
    }
}

pub fn angles<const N: usize>(r: &mut Rng) -> Vec<u32> {
    (0..N).map(|_| angle(r)).collect()
}

/// A `(min, max)` clamp pair as gun prefabs hold them (`min <= max`, sometimes swapped or NaN), then N angles.
pub fn clamp_angles<const N: usize>(r: &mut Rng) -> Vec<u32> {
    let (a, b) = (r.sym(180.0), r.sym(180.0));
    let mut v = match r.below(8) {
        0 => vec![f32_any(r), f32_any(r)],
        1 => vec![a.max(b).to_bits(), a.min(b).to_bits()],
        _ => vec![a.min(b).to_bits(), a.max(b).to_bits()],
    };
    v.extend(angles::<N>(r));
    v
}

/// Small ints, extremes and anything.
pub fn int(r: &mut Rng) -> u32 {
    match r.below(4) {
        0 => [0, 1, -1, i32::MIN, i32::MAX][r.below(5) as usize] as u32,
        1 => r.next() as u32,
        _ => (r.below(200) as i32 - 100) as u32,
    }
}

pub fn near_ints(r: &mut Rng) -> Vec<u32> {
    let x = match r.below(4) {
        0 => nudge(r.sym(1e9).round(), r),
        1 => nudge(r.sym(100.0).round() + 0.5, r),
        2 => nudge(f32::from_bits(0x4f00_0000) * if r.below(2) == 0 { 1.0 } else { -1.0 }, r),
        _ => f32_any(r),
    };
    vec![x]
}

fn vec3(r: &mut Rng) -> [u32; 3] {
    match r.below(5) {
        0 => [f32_any(r), f32_any(r), f32_any(r)],
        1 => {
            let k = r.below(3) as usize;
            let mut v = [0; 3];
            v[k] = if r.below(2) == 0 { 0x3f80_0000 } else { 0xbf80_0000 };
            v
        }
        2 => [r.sym(1e-5).to_bits(), r.sym(1e-5).to_bits(), r.sym(1e-5).to_bits()],
        _ => [r.sym(1.0).to_bits(), r.sym(1.0).to_bits(), r.sym(1.0).to_bits()],
    }
}

/// Two vectors: unrelated, equal, nearly equal, or anti-parallel.
pub fn vec_pair(r: &mut Rng) -> Vec<u32> {
    let a = vec3(r);
    let b = match r.below(6) {
        0 => a,
        1 => a.map(|x| r.ulps(f32::from_bits(x))),
        2 => a.map(|x| x ^ 0x8000_0000),
        _ => vec3(r),
    };
    [a, b].concat()
}

/// Inputs for one signature code (cases.rs `sig`).
pub fn code(c: char, r: &mut Rng) -> Vec<u32> {
    match c.to_ascii_lowercase() {
        'i' => vec![int(r)],
        'v' => vec3(r).to_vec(),
        'q' => quat(r),
        'w' => {
            let v = vec3(r);
            vec![v[0], v[1]]
        }
        _ => vec![f32_any(r)],
    }
}

pub fn quat(r: &mut Rng) -> Vec<u32> {
    match r.below(4) {
        0 => (0..4).map(|_| f32_any(r)).collect(),
        1 => {
            let k = r.below(4) as usize;
            (0..4).map(|i| if i == k { r.ulps(1.0) } else { r.sym(1e-3).to_bits() }).collect()
        }
        _ => (0..4).map(|_| r.sym(1.0).to_bits()).collect(),
    }
}
