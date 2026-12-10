# calldiff + det-loop handover (fix-calldiff, 2026-12-10)

- `replay calldiff`: the first port-tagged call where ours and vanilla part. It streams multi-GB
  probes, takes a Keying (time by default; det frames via fix-det), and writes `calldiff.first.json`
  for stepdiff. See docs/net/replay/CALLDIFF.md.
- `task det-loop -- pass|board`: the det scenarios on a landed master produce a board and a ranked
  queue (`out/det/queue.tsv`). See docs/net/replay/DET-LOOP.md. FIX-AGENT-BRIEF § Loop works from that
  queue.

## State
- Landed: fix-calldiff3 (wave 41) and fix-detloop (with fix-det, master cca36cd32). fix-detloop2
  carries the fixes from the first pass below; check its ancestry by sha.
- First pass on cca36cd32 (`--reruns 0 --stepdiffs 0`): 0/2 exact, prefix 0/1482. Both det entries
  diverge at boot on the same take: id 21459, `beehive.natural` extra in ours, 44 boot takes matching.
  The queue has one `boot` row whose `next` is det-phases. The whole chain (wide re-run → calldiff
  → stepdiff) hasn't run on a det scenario yet.

## Next
1. When fix-det's second push lands (det-record INPUT/HOLDERS, tap RSF_PROBE_TO, 32 det pins), run
   `tools/replay-at.sh <sha>` if `out/bin/<sha>` is missing, then `task det-loop -- pass` with the
   defaults (4 re-runs, 1 stepdiff) from a clean checkout at that master. Background it: it takes hours.
2. Expect the first non-boot rows to need a wide re-run, then a vector re-run, before `ready`. Each
   pass carries the scenarios forward; re-runs over budget wait for the next pass.

## Gotchas
- The wave caches det verdicts, and a cached verdict has no run dir, so the board runs `--fresh`.
- A stepdiff where ours skipped (`SKIPPED:` with exit 1, or an older "0 ours") is `stepped:unproven`,
  never clean. The first `pre` test (siege r1#34, BallistaGun.ClampYaw) skipped on
  `Mortar.yawClamp`, which ours couldn't set. fix-monooracle owns the setter.
- Boot divergences are invisible to probes, which arm from the det start: use det-phases, not calldiff.
- Re-arm vanilla probes per run: RSF_PROBE_MAX_MB counts from the last arm.
- Botfarm calldiff: pass `--user` first, or handshake timing is the first divergence.
- A `#[hit]` on a shared entry before its type check is a false hit (see the "ours' hits on entities
  vanilla never calls them on" line).

## Open
- calldiff proofs from 2026-12-08 that are still unfixed: the equipOnPickup port (item/give.rs, owner
  fix-queue) and OfflineMetabolism's ItemContainer.OnCycle (metabolism/offline.rs).
