//! Spot checks; the full proof is tools/mono-oracle `sysrandom`.

use rsf_unity::dotnet_guid::Guid;
use rsf_unity::dotnet_random::DotnetRandom;

#[test]
fn legacy_subtractive_first_draw() {
    assert_eq!(DotnetRandom::new(0).next(), 1_559_595_546);
}

#[test]
fn seed_sign_and_min() {
    assert_eq!(DotnetRandom::new(5).next(), DotnetRandom::new(-5).next());
    assert_eq!(DotnetRandom::new(i32::MIN).next(), DotnetRandom::new(i32::MAX).next());
}

#[test]
fn guid_n_layout() {
    let b: [u8; 16] = std::array::from_fn(|i| i as u8);
    assert_eq!(Guid::from_bytes(b).to_string_n(), "030201000504070608090a0b0c0d0e0f");
}

#[test]
fn new_v4_bits() {
    let g = Guid::new_v4([0xff; 16]);
    assert_eq!((g.0[7], g.0[8]), (0x4f, 0xbf));
}
