# randloc handover (2026-12-08)

## randlog "at" in the byte compare
- Measured 12-01..08: 261 A/B entry DIFFs were randlog-only and equal once "at" is dropped (out/queue/ab2: 221,
  out/queue/ab27: 40, the engine/mod.rs split). Waves: 225 randlog-only entry changes by hash (223 in
  20261201-233852, an all-entries wave); their run dirs are pruned, so "at"-only can't be confirmed there.
- Fix: tools/wave-hashes.sh writes `randlog.jsonl@` (randlog without "at") beside the old line-stripped hash; `diff`
  compares `@` when both sums have it, else the old hash, so the first wave after this moves nothing.
  tools/ab-bytes.sh's `randlog.jsonl@`/at_file drop "at" too (a stale ab-cache @ hash just replays A).
  What randlog writes is unchanged: `replay randdiff` still shows "at". Draw order, values, `site`, `gen`, `tag` count.

Checked: tools/wave-tools-test.sh's new hashes/bin-archive/bin-prune cases pass; ab-needed: skip (tooling).

## Ratchet-sha archives
- replay-at already walks a ratchet sha to its parent's archive (inputs identical); the 3 replay-at builds of ratchet
  shas in 7 days (rf-bisect2 reflog: 51f4324c4, 67e09e84d, 1032f10c6) had no parent archive then. Cause: bin-prune
  protected wave heads by name, but the archive is keyed by the merge sha, so every wave archive was unprotected.
- Fix: tools/bin-archive.sh links out/bin/<HEAD> -> <merge sha> when HEAD only adds data/regress (checked: nothing
  under data/regress is include_str!'d or read by a build.rs); bin-prune counts the link's target as the wave head,
  skips links as entries and removes dangling ones. ab-bytes' A check reads build-info's commit and cmp's the same file.
