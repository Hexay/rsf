//! The spawn yaw behind EnterGame's `ForceViewAnglesTo` (`transform.forward`): `atan2` alone lands
//! some ulps off the drawn yaw, and ours' forward then differs from the payload it came from.

use rsf_server::entity::body_facing::yaw_forward;

/// How far from `atan2`'s value to look, in f32 steps (its own error is a few).
const REACH: usize = 256;

/// The yaw nearest `atan2(x, z)` whose forward is (`x`, `z`) to the bit; `atan2`'s own when none is.
pub fn of_forward(x: f32, z: f32) -> f32 {
    let near = x.atan2(z).to_degrees().rem_euclid(360.0);
    let hits = |yaw: f32| {
        let f = yaw_forward(yaw);
        f.x.to_bits() == x.to_bits() && f.z.to_bits() == z.to_bits()
    };
    let (mut up, mut down) = (near, near);
    for _ in 0..REACH {
        if let Some(yaw) = [up, down].into_iter().find(|&y| hits(y)) {
            return yaw;
        }
        (up, down) = (up.next_up(), down.next_down());
    }
    near
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Vanilla's payloads (x, z bits) of eight regress entries.
    #[test]
    fn vanilla_forwards_have_a_yaw() {
        let sent = [
            (0x3e74e1d8, 0x3f78926f), // quarry-run
            (0x3ec2aa78, 0x3f6cc658), // deaths4-corpseorder-s8
            (0xbf4f6a2f, 0x3f160ce5), // vehicles2-horseupdate
            (0x3e2fd33f, 0x3f7c32b2),
            (0x3f7ddeb8, 0xbe03d1e0), // gather8-siege-s7
            (0x3e43a25b, 0x3f7b48dc), // inv4-partialname-s28
            (0x3f5f6e4d, 0x3ef9ead0), // combat2-eats-s18
            (0xbedfff20, 0xbf663366), // dropmove-holster-s3
        ];
        let off: Vec<String> = sent
            .iter()
            .filter_map(|&(x, z)| {
                let f = yaw_forward(of_forward(f32::from_bits(x), f32::from_bits(z)));
                ((f.x.to_bits(), f.z.to_bits()) != (x, z)).then(|| format!("{x:08x} {z:08x}: ours {:08x} {:08x}", f.x.to_bits(), f.z.to_bits()))
            })
            .collect();
        assert!(off.is_empty(), "{off:#?}");
    }
}
