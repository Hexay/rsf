//! Header and sizing checks; whole-file decoding is verified against texture2ddecoder over a
//! real install by `rsf-assets-scan --verify-crunch` (no game data is checked in).

use super::*;

/// A header with valid signature/sizes; palettes and tables point nowhere.
fn header(width: u16, height: u16, levels: u8, format: u8) -> Vec<u8> {
    let mut h = vec![0u8; 70 + 4 * levels as usize];
    let len = h.len() as u32;
    h[0..2].copy_from_slice(b"Hx");
    h[2..4].copy_from_slice(&(len as u16).to_be_bytes());
    h[6..10].copy_from_slice(&len.to_be_bytes());
    h[12..14].copy_from_slice(&width.to_be_bytes());
    h[14..16].copy_from_slice(&height.to_be_bytes());
    h[16] = levels;
    h[17] = 1;
    h[18] = format;
    h
}

#[test]
fn reads_header_fields() -> Result<(), Error> {
    let i = info(&header(256, 64, 9, 2))?;
    assert_eq!((i.width, i.height, i.levels), (256, 64, 9));
    assert_eq!(i.format, BlockFormat::Bc3);
    assert_eq!(info(&header(8, 8, 1, 0))?.format, BlockFormat::Bc1);
    Ok(())
}

#[test]
fn rejects_bad_files() {
    assert!(info(&[0u8; 10]).is_err());
    let mut bad_sig = header(8, 8, 1, 0);
    bad_sig[0] = b'X';
    assert!(info(&bad_sig).is_err());
    assert!(
        info(&header(8, 8, 1, 10)).is_err(),
        "ETC1 is not a BC format"
    );
    let mut faces = header(8, 8, 1, 0);
    faces[17] = 6;
    assert!(info(&faces).is_err());
    assert!(unpack(&header(8, 8, 1, 0)).is_err(), "no endpoints");
}

#[test]
fn level_sizes_round_up_to_whole_blocks() {
    let i = Info {
        width: 64,
        height: 16,
        levels: 7,
        format: BlockFormat::Bc1,
        crn_format: 0,
    };
    assert_eq!(i.level_blocks(0), (16, 4));
    assert_eq!(i.level_blocks(3), (2, 1));
    assert_eq!(i.level_size(6), (1, 1));
    assert_eq!(i.level_bytes(6), 8);
    assert_eq!(BlockFormat::Bc5.block_bytes(), 16);
}
