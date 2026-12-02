# fix-speed-mem handover

- Result: rsf-server `debug = false` in profile.sim (Cargo.toml). Numbers in research/speed/build-memory.md.
- Proof: ab-bytes vs e3f6a1f37 (merge base) on vehicles-gunpairing, gather8-animals-r1, siege-explosive-r2,
  ai12-critters: 0 DIFF of 4 (out/speed-mem/ab).
- Raw data: out/speed-mem/meas.tsv (label, crate, wall s, peak KB, user s, sys s), passive.tsv (every
  rsf_server rustc on the box, 4 h), replay.tsv, diag-edit{1,2}.txt (-Ztime-passes of an edit rebuild).
- Measurement scripts (session scratchpad, not tracked): measwrap*.sh = RUSTC_WRAPPER that holds heavy and
  /usr/bin/time's rsf_server; variant*.sh/meas*.sh = cold + 2 body edits per variant; sampler.py = passive RSS.
- Proposed to main, not landed: `-C lto=off` for rsf_server only (rustc-wrap.sh), edit 300 → 100 s, 9.8 → 7.6 GiB,
  replay +11–21% CPU. Bytes not A/B'd for that arm.
- Facts: Cargo.toml [profile.sim.package.rsf-server] → lifecycle.rs::spawned is the edit probe; the rsf_server
  incremental dir is 7.6 GB per worktree (build dir sim/incremental).
