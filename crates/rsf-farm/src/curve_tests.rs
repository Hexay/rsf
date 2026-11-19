use super::{evaluate, evaluate_loop};

fn f(b: u32) -> f32 {
    f32::from_bits(b)
}

fn keys(k: &[[u32; 4]]) -> Vec<[f32; 4]> {
    k.iter().map(|k| k.map(f)).collect()
}

#[test]
fn hermite_hits_its_keys_and_clamps() {
    let k = [[0.0, 1.0, 0.0, 0.0], [1.0, 2.0, 0.0, 0.0]];
    assert_eq!(evaluate(&k, -1.0), 1.0);
    assert_eq!(evaluate(&k, 0.0), 1.0);
    assert_eq!(evaluate(&k, 2.0), 2.0);
    assert!((evaluate(&k, 0.5) - 1.5).abs() < 1e-6);
}

/// Temperate's climate segment: the `1/dx²` form gives 18.251392.
#[test]
fn native_cache_form() {
    let (m1, m2) = (f(0x4047_2652), f(0xbb74_ff93));
    let k = [[f(0x40e9_560b), f(0x4174_5d4c), m1, m1], [f(0x4164_ef3f), f(0x41b3_e7c8), m2, m2]];
    assert_eq!(evaluate(&k, f(0x4106_c34d)).to_bits(), 0x4192_02d9);
}

/// gf22's truth curves random row 0, now `data/oracle/curve-random` (the old `1/dx²` form misses a quarter of those rows).
#[test]
fn random_oracle_row() {
    let k = keys(&[[0x40bfcce6, 0xc21070b0, 0xc111c6b1, 0x3fbde23f], [0x428a6fca, 0x420d712c, 0xc094ecb1, 0xc05b17ca]]);
    assert_eq!(evaluate(&k, f(0x41190509)).to_bits(), 0xc1eed178);
}

/// `data/oracle/curve-climate`: the live Arctic and Arid temperature curves (Loop both sides) past their
/// last key, before their first, and on the last key (wraps to the first).
#[test]
fn loop_wrap_oracle() {
    let arctic = keys(&[
        [0x3f11117c, 0xc20c0000, 0x3c513edf, 0x3c513edf],
        [0x40b335fe, 0xc20c0000, 0x3c66cb71, 0x3c66cb71],
        [0x40f5a32d, 0xc1bc6514, 0x40bcce18, 0x40bcce18],
        [0x4150c9b1, 0xc151bf24, 0x3b2a9dc6, 0x3b2a9dc6],
        [0x419587e9, 0xc1bc5b2e, 0xc0b95e7a, 0xc0b95e7a],
        [0x41a80247, 0xc20bb2eb, 0x3cb8cd37, 0x3cb8cd37],
    ]);
    let arid = keys(&[
        [0x3e6c9540, 0xc116b7fc, 0, 0],
        [0x40b00000, 0xc116acec, 0x3afde033, 0x3afde033],
        [0x40fa9802, 0x4159f53e, 0x4118cefb, 0x4118cefb],
        [0x416deafd, 0x420b8289, 0xbac7cc2b, 0xbac7cc2b],
        [0x41af50c9, 0x4165e643, 0xc1111702, 0xc1111702],
        [0x41c1d74e, 0xc116bc64, 0x3c924468, 0x3c924468],
    ]);
    for (k, t, v) in [
        (&arctic, 0x41b329a6, 0xc20bfa7f),
        (&arctic, 0x3f0b36ba, 0xc20bb15c),
        (&arctic, 0x41a80247, 0xc20c0000),
        (&arctic, 0x40b335fb, 0xc20c0000),
        (&arid, 0x3e05db23, 0xc11548c3),
        (&arid, 0x41c1d74e, 0xc116b7fc),
        // Wraps onto the last key: upper bound picks the segment (last, last).
        (&arid, 0x3e6c953d, 0xc116bc64),
    ] {
        assert_eq!(evaluate_loop(k, f(t)).to_bits(), v, "t {t:#x}");
    }
}
