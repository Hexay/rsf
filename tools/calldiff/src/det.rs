//! Det runs (docs/net/replay/DET.md): frames pair by index, not time. Vanilla's frame = its
//! frameCount − det.jsonl's `start` (boot frames negative); ours' trace `f` is already the det
//! frame (`probe::when::At`), with boot folded into 0, so ours' frame 0 is dropped and the compare
//! starts at frame 1. No moves: det replays the same frames, so a
//! call in another frame is a divergence.

use std::io::{BufRead, BufReader};
use std::path::Path;

use super::keying::Keying;

pub struct DetKeys {
    pub start: u64,
}

impl Keying for DetKeys {
    // f32 holds frame numbers exactly below 2^24 (a det run's frameCount stays far below)
    fn vanilla(&self, frame: u64, _tt: u32) -> Option<f32> {
        Some(frame as f32 - self.start as f32)
    }

    fn ours(&self, _vkeys: &[f32], frame: u64, _vt: u32) -> Option<f32> {
        // frame 0 holds ours' whole boot too: boot-time rows go to det-phases, not calldiff
        (frame > 0).then_some(frame as f32)
    }
}

/// det.jsonl's start frame beside vanilla's `probe` file; `None` = not a det run.
pub fn start(probe: &Path) -> Option<u64> {
    let f = std::fs::File::open(probe.with_file_name("det.jsonl")).ok()?;
    BufReader::new(f).lines().map_while(Result::ok).find_map(|l| serde_json::from_str::<serde_json::Value>(&l).ok()?["start"].as_u64())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_pair_by_index_from_the_start() {
        let k = DetKeys { start: 252_396 };
        assert_eq!(k.vanilla(252_396, 0), Some(0.0));
        assert_eq!(k.vanilla(252_395, 0), Some(-1.0));
        // det-ai-short: ours' per-entity calls match vanilla's det frame at offset 0 (4761 vs 1955 at −1)
        assert_eq!(k.ours(&[], 1, 0), Some(1.0));
        assert_eq!(k.ours(&[], 0, 0), None);
    }
}
