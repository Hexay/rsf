# fix-freea handover (step 1 of the A/B cut: a free A side)

Why A sides missed out/ab-cache (research/speed/gate-throughput.md § A-side cache, on fix-speedgate):
1. ab-bytes kept the newest 12 sums per entry, about 2.2 h of waves plus A/B stores, so a merge base older than that
   had lost its seed. Now 200 (tools/ab-bytes.sh `store`).
2. Truth was installed after the wave (merge-batch.sh), and the regress key hashes bake path, size and mtime, so the
   new master's seed died on arrival. Now merge-wave.sh installs before its regress, under the gate
   (tools/truth-install.sh, docs/net/replay/MERGING.md § Truth installs). Dropped branches revert, and so does a
   wave that doesn't land.

Proof: tools/truth-install-test.sh (10 cases, run from wave-tools-test.sh). Toy docs-only waves through
merge-wave.sh: a landed wave keeps the install, and a wave whose push fails reverts it (scratch
wave-install-toy.sh). No full wave has been dry-run: watch the first real wave with `--install`.

Measure after a day: the `a: N of M entries same from cached outputs` lines in full A/B reports, against the 0 of
about 34 before.

Main installs: `cp tools/merge-batch.sh out/coord/` after landing. New flag: `--install-changed PIN=STAGE_REL`.
