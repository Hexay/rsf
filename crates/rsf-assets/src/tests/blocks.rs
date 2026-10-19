use super::{BlockSpec, TestResult, build, pattern};
use crate::unityfs::Bundle;
use std::borrow::Cow;

fn bundle(codecs: &[u16], block_len: usize) -> Result<(Bundle<Vec<u8>>, Vec<u8>), std::io::Error> {
    let blocks: Vec<BlockSpec> = codecs
        .iter()
        .enumerate()
        .map(|(i, &codec)| BlockSpec {
            data: pattern(block_len, i as u8),
            codec,
        })
        .collect();
    let stream: Vec<u8> = blocks.iter().flat_map(|b| b.data.clone()).collect();
    let total = stream.len() as u64;
    let nodes = [(0, total - 100, "CAB-a"), (total - 100, 100, "CAB-a.resS")];
    let built = build(0x243, "6000.3.15x1", &blocks, &nodes);
    Ok((Bundle::from_bytes(built.file)?, stream))
}

#[test]
fn stored_blocks_read_in_place_across_boundaries() -> TestResult {
    let (b, stream) = bundle(&[0, 0, 0], 1000)?;
    for (at, len) in [(0u64, 10u64), (995, 10), (500, 2000), (0, 3000)] {
        let got = b.read(at, len)?;
        assert!(
            matches!(got, Cow::Borrowed(_)),
            "stored range {at}+{len} must borrow"
        );
        assert_eq!(&*got, &stream[at as usize..(at + len) as usize]);
    }
    assert_eq!(b.cached_bytes(), 0);
    Ok(())
}

#[test]
fn compressed_blocks_decompress_lazily() -> TestResult {
    let (mut b, stream) = bundle(&[3, 3, 3], 1000)?;
    assert_eq!(b.cached_bytes(), 0);

    let inside = b.read(1100, 50)?;
    assert!(matches!(inside, Cow::Borrowed(_)));
    assert_eq!(&*inside, &stream[1100..1150]);
    assert_eq!(
        b.cached_bytes(),
        1000,
        "only the touched block is decompressed"
    );

    let across = b.read(900, 1200)?;
    assert!(matches!(across, Cow::Owned(_)));
    assert_eq!(&*across, &stream[900..2100]);
    assert_eq!(b.cached_bytes(), 3000);

    b.release_blocks();
    assert_eq!(b.cached_bytes(), 0);
    assert_eq!(&*b.read(2990, 10)?, &stream[2990..3000]);
    Ok(())
}

#[test]
fn mixed_stored_and_compressed_span() -> TestResult {
    let (b, stream) = bundle(&[0, 3, 0], 700)?;
    assert_eq!(&*b.read(600, 900)?, &stream[600..1500]);
    assert!(matches!(b.read(10, 20)?, Cow::Borrowed(_)));
    assert_eq!(b.cached_bytes(), 700);
    Ok(())
}

#[test]
fn out_of_range_reads_fail() -> TestResult {
    let (b, _) = bundle(&[0, 3], 500)?;
    assert!(b.read(990, 11).is_err());
    assert!(b.read(u64::MAX, 2).is_err());
    assert!(b.read(1000, 0).is_ok());
    Ok(())
}

#[test]
fn stream_bytes_resolve_by_node_name() -> TestResult {
    let (b, stream) = bundle(&[0, 0], 600)?;
    let got = b.stream_bytes("archive:/CAB-a/CAB-a.resS", 10, 20)?;
    assert_eq!(&*got, &stream[1110..1130]);
    assert!(b.stream_bytes("archive:/CAB-a/CAB-a.resS", 90, 20).is_err());
    assert!(b.stream_bytes("archive:/CAB-b/CAB-b.resS", 0, 1).is_err());
    Ok(())
}
