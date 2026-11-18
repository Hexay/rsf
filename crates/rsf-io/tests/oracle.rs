//! Generic oracle rows (data/oracle, docs/truth/TRUTH-EXTRACTOR.md § Oracle) against this crate's ports.
#![allow(clippy::unwrap_used)]

use rsf_vectors::oracle::{Out, check};

#[test]
fn mathf_smooth_step() {
    check("mathf-smooth-step", |_, r| Some(vec![Out::F32(rsf_io::climate::smooth_step(r.f32(0), r.f32(1), r.f32(2)))])).unwrap().assert();
}
