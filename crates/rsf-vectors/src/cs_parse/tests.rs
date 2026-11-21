#![allow(clippy::unwrap_used)]

use super::{int32, single, to_float, to_vector3, uint64};

fn bits(s: &str) -> Option<u32> {
    (s != "-").then(|| u32::from_str_radix(s.trim_start_matches("0x"), 16).unwrap())
}

/// Every row of vanilla.txt: GetFloat (`single`), ToFloat and ToVector3, bit for bit.
#[test]
fn matches_vanilla_rows() {
    let mut bad = Vec::new();
    for line in include_str!("vanilla.txt").lines().filter(|l| !l.starts_with('#')) {
        let (cmd, reply) = line.split_once(" -> parse ").unwrap();
        let text = cmd.strip_prefix("rsf.parse \"").and_then(|s| s.strip_suffix('"')).unwrap();
        let mut f = reply.split(' ').map(|kv| kv.split_once('=').unwrap().1);
        let (want_f, want_d, want_v) = (bits(f.next().unwrap()), bits(f.next().unwrap()), f.next().unwrap());
        let got_f = single(text).map(f32::to_bits);
        let (d1, d2) = (to_float(text, 1.0).to_bits(), to_float(text, 2.0).to_bits());
        let got_d = (d1 == d2).then_some(d1);
        let got_v = to_vector3(text).map(|x| format!("0x{:08x}", x.to_bits())).join(",");
        // vanilla's NaN is the negative quiet NaN
        let got_f = got_f.map(|b| if f32::from_bits(b).is_nan() { 0xffc0_0000 } else { b });
        if got_f != want_f || got_d != want_d || got_v != want_v {
            bad.push(format!("{text:?}: f {got_f:x?} vs {want_f:x?}, d {got_d:x?} vs {want_d:x?}, v {got_v} vs {want_v}"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Every row of vanilla-int.txt: GetInt (`int32`) and GetUInt64 (`uint64`).
#[test]
fn integers_match_vanilla_rows() {
    let mut bad = Vec::new();
    for line in include_str!("vanilla-int.txt").lines().filter(|l| !l.starts_with('#')) {
        let (cmd, reply) = line.split_once(" -> parseint ").unwrap();
        let text = cmd.strip_prefix("rsf.parseint \"").and_then(|s| s.strip_suffix('"')).unwrap();
        let (i, u) = reply.split_once(' ').unwrap();
        let (want_i, want_u) = (i.strip_prefix("i=").unwrap(), u.strip_prefix("u=").unwrap());
        let show = |v: Option<String>| v.unwrap_or_else(|| "-".into());
        let (got_i, got_u) = (show(int32(text).map(|v| v.to_string())), show(uint64(text).map(|v| v.to_string())));
        if got_i != want_i || got_u != want_u {
            bad.push(format!("{text:?}: i {got_i} vs {want_i}, u {got_u} vs {want_u}"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// gatherfarm30's deaths4-corpseorder-s8 `global.teleportpos` argument: garbage is the origin.
#[test]
fn garbage_vector_is_the_origin() {
    for s in ["\u{ff}\u{fe}\u{c0}", "\u{fffd}\u{fffd}\u{fffd}"] {
        assert_eq!(to_vector3(s).map(f32::to_bits), [0; 3]);
    }
}
