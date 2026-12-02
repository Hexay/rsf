# fix-speedgate handover

Measurements and decisions: research/speed/gate-throughput.md. Lane fix split out as fix-gatelane
(research/gatelane-handover.md).

## Landed on this branch
- data/replay-unread.txt: data/ paths no replay opens. tools/replay/src/regress/cache.rs `inputs` leaves them out
  of the key; tools/porttags/src/select.rs `classify` treats them as tooling data, so a repro-only branch gets
  `skip` from ab-needed instead of ALL (checked on a throwaway commit). Guard: porttags
  tests::replay_unread_data_unnamed. The guard skips `#[cfg(test)]` tails and bins via select::outside_replay.
- ab-bytes.sh: a full A/B (every entry, A ≠ B, compared with cmp) records out/ab-full/<branch>@<sha>. A repeat on
  that HEAD exits 2 unless FULL_AGAIN=1, which appends `full-again <epoch> <tree> <branch> <sha> prev=<dir>` to
  out/.locks.log. Tested in a fake checkout (scratch fullguard-test.sh: 9 cases).
- Proof: byte A/B on 12 entries, 6769d0180 vs 9f703b9ff: 0 DIFF (out/speedgate/ab-key). The key only decides cache
  hits; ab-bytes runs `--fresh`.

## Data (out/speedgate/)
- box.tsv: 5 s sampler (epoch, busy %, MemAvailable MB, replay children, rsf_server match count ≈ 5 × rustcs, load1).
- strace2.txt: 8 regress children. childopens.py (scratch) lists their data/ opens.
- jscale/: -j sandwich, 12 entries per run (summary.txt).

## Not done, with sizes
- Read-set keying of bakes, so new truth files don't kill every A-side seed: about 11 A sides/day. It needs every
  bake read routed through one recorder. Not started.
- Buildbox gate lane: rejected for now (doc § Buildbox).
