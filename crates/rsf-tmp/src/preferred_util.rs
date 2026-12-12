//! Code point classes and small math the preferred-size pass reads.

/// port: TMP_TextParsingUtilities.IsBaseGlyph
pub(crate) fn is_base_glyph(c: u32) -> bool {
    let mark = matches!(
        c,
        768..=879
            | 6832..=6911
            | 7616..=7679
            | 8400..=8447
            | 65056..=65071
            | 3633
            | 3636..=3642
            | 3655..=3662
            | 1425..=1469
            | 1471
            | 1473
            | 1474
            | 1476..=1477
            | 1479
            | 1552..=1562
            | 1611..=1631
            | 1648
            | 1750..=1756
            | 1759..=1764
            | 1767..=1768
            | 1770..=1773
            | 2259..=2273
            | 2275..=2303
            | 64434..=64449
    );
    !mark
}

/// port: TMP_TextParsingUtilities.IsHangul
pub(crate) fn is_hangul(c: u32) -> bool {
    matches!(c, 4352..=4607 | 43360..=43391 | 55216..=55295 | 12592..=12687 | 65440..=65500 | 44032..=55215)
}

/// port: TMP_TextParsingUtilities.IsCJK
pub(crate) fn is_cjk(c: u32) -> bool {
    matches!(
        c,
        19968..=40959
            | 13312..=19903
            | 131072..=173791
            | 173824..=177983
            | 177984..=178207
            | 178208..=183983
            | 183984..=191456
            | 196608..=201546
            | 201552..=205743
            | 63744..=64255
            | 194560..=195103
            | 12352..=12447
            | 12448..=12543
            | 12784..=12799
            | 110592..=110847
            | 110848..=110895
            | 110576..=110591
            | 110896..=110959
            | 12544..=12591
            | 12704..=12735
            | 11904..=12031
            | 12032..=12255
            | 12272..=12287
            | 12736..=12783
            | 12288..=12351
            | 12688..=12703
            | 94176..=94207
            | 65040..=65055
            | 65072..=65103
            | 65104..=65135
            | 65381..=65439
    )
}

/// port: TMP_Math.Approximately
pub(crate) fn approximately(a: f32, b: f32) -> bool {
    b - 0.0001 < a && a < b + 0.0001
}

/// port: Mathf.NextPowerOfTwo
pub(crate) fn next_power_of_two(value: i32) -> i32 {
    let mut v = value.wrapping_sub(1);
    v |= v >> 16;
    v |= v >> 8;
    v |= v >> 4;
    v |= v >> 2;
    v |= v >> 1;
    v.wrapping_add(1)
}
