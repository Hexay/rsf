use super::{BlockSpec, Built, TestResult, build, pattern};
use crate::unityfs::{Bundle, parse_directory};

/// Builds a one-node bundle whose directory does NOT end on a 16-byte boundary, so the
/// 0x200 pad is non-empty and a reader that skips it would be off by 1..15 bytes.
fn misaligned(flags: u32, payload: &[u8]) -> Built {
    for extra in 0..32 {
        let name = format!("CAB-{}", "a".repeat(extra));
        let blocks = [BlockSpec {
            data: payload.to_vec(),
            codec: 0,
        }];
        let built = build(
            flags,
            "6000.3.15x1",
            &blocks,
            &[(0, payload.len() as u64, &name)],
        );
        if !built.info_end.is_multiple_of(16) {
            return built;
        }
    }
    unreachable!("some name length misaligns the directory")
}

#[test]
fn padded_directory_aligns_data_start() -> TestResult {
    let payload = pattern(100, 1);
    let built = misaligned(0x243, &payload);
    let dir = parse_directory(&built.file)?;
    assert_eq!(dir.data_start as usize, built.data_start);
    assert_eq!(dir.info_end as usize, built.info_end);
    assert_eq!(dir.data_start % 16, 0);
    assert!(
        dir.data_start as usize > built.info_end,
        "pad must be skipped"
    );
    assert_eq!(dir.header.revision, "6000.3.15x1");

    let bundle = Bundle::from_bytes(built.file)?;
    let node = &bundle.nodes()[0];
    assert_eq!(&*bundle.node_bytes(node)?, payload.as_slice());
    Ok(())
}

#[test]
fn unpadded_directory_starts_data_right_after_it() -> TestResult {
    let payload = pattern(64, 2);
    let built = misaligned(0x043, &payload);
    let dir = parse_directory(&built.file)?;
    assert_eq!(dir.data_start as usize, built.info_end);
    assert_ne!(dir.data_start % 16, 0);
    let bundle = Bundle::from_bytes(built.file)?;
    assert_eq!(&*bundle.node_bytes(&bundle.nodes()[0])?, payload.as_slice());
    Ok(())
}

#[test]
fn directory_at_end_starts_data_after_header() -> TestResult {
    let payload = pattern(40, 3);
    let blocks = [BlockSpec {
        data: payload.clone(),
        codec: 3,
    }];
    let built = build(0x2c3, "6000.3.15x1", &blocks, &[(0, 40, "CAB-x")]);
    let dir = parse_directory(&built.file)?;
    assert_eq!(dir.data_start as usize, built.data_start);
    let bundle = Bundle::from_bytes(built.file)?;
    assert_eq!(&*bundle.node_bytes(&bundle.nodes()[0])?, payload.as_slice());
    Ok(())
}

#[test]
fn rejects_non_unityfs() {
    assert!(parse_directory(b"UnityWeb\0\0\0\0").is_err());
}
