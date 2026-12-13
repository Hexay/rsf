# Wire-exact judge and tracked items

The merge bar since 2026-12-12 (user; research/porting-workflow-v2.md § Decisions): an entry's wire-visible output
(client messages, saves, plugin hooks) may not get worse than its ceiling, and no det entry's exact prefix may shrink.
Internal-only divergence never fails a merge; it becomes a tracked item.

## Classes (`tools/wire-judge.py verdicts <regress logs>`)
A failing entry's `WORSE:` reasons decide (a later log wins per entry: regress, retry, accept):
- **internal**: every reason is `state≠ N>M` or `probes≠ N>M`.
- **wire**: anything else worse: differ, `payload≠` (§ payload≠), unmapped, kicked, `cause back`, `sendcount new|worse`, `prefix N<M` (det),
  an unmeasured metric, or an unknown reason (unknown counts as wire).
- **error**: ERROR / MISSING lines (no output to judge; timeouts are retried by the caller first).

## Wave steps (`tools/wave-judge.sh`, run by merge-wave.sh after trailer accepts, before attribution)
1. **QUARANTINED**: the entry's tracked item is an open quarantine: not a failure.
2. **INTERNAL**: replayed once more with `--accept` (the ceiling follows, logged in the toml's `accepted`) and a
   tracked item written. A wire move in that rerun (a flaky entry) fails it like any other.
3. **UNATTRIBUTED**: a FAIL whose toml no branch of the wave touches is replayed with the base binary
   (`tools/replay-at.sh <base>`, `<wave>/base-rerun.txt`). Base fails it too: the entry is quarantined (tracked
   item, kind `quarantine`) and the wave goes on. Base passes: it stays a failure.
4. What is left goes to attribution and blame as before (MERGING.md § Retries).

Tracked items of a try that doesn't land are removed (untracked files survive `reset --hard`, and a dirty main
checkout pauses the daemon). A landed wave commits them with its ratchet.

`--dry` replays nothing and writes nothing: it prints the items, taking base verdicts from `<wave>/attribution.md`.
Today's failed waves under it: 20261212-053154 → clans-roles-s18 UNATTRIBUTED (differ 50>48; base fails it too),
20261212-075928 → livestock-spawninit INTERNAL (state≠ 73→79); both land.

## Tracked items (`data/tracked/<entry>.toml`)
```
entry = "livestock-spawninit"
kind = "internal"          # internal | quarantine
status = "open"            # the exactness line closes it (status = "closed") or deletes the file
owner = "exactness"
cause = "unknown"          # filled in when known
opened = "2026-12-12"

[[seen]]                   # one per metric per judged run; later runs append
when = "2026-12-12"
kind = "internal"
metric = "state≠"
before = 73
after = 79
commit = "296ff6171"       # the gated (merged) commit
wave = "20261212-075928"
branches = ["fix-repin-20261212b"]
```
A quarantine holds until the item is closed or deleted: the entry still runs and its numbers still show, but its
failures don't hold merges. Lift it once the entry passes on master again.

## payload≠
An action's `missing`/`extra` compare keys only (`rpc <name>(<role>)`), so a wrong field inside an RPC both sides
send never counted (clans-roles-s18 #73: client_horseupdate's last byte, normalVariation, 0 on ours and 2 on vanilla).
`tools/replay/src/payload.rs` pairs each action window's server→client RPCs by key and entity in send order (the n-th
vanilla `rpc x(other)` on entity e with the n-th of ours on e's mapped id; by key alone when e is unmapped), rewrites
vanilla's mapped entity/item ids to ours' (ids ≥ 2^16, as LE u64 and as varints; updateditemcontainer/updateitem
decoded and their small container/item uids mapped field by field, `payload_uids.rs`) and records the first pair whose bytes differ: `Action.payload` = `{rpc, offset, vanilla, ours, len}`, a
`payload≠ <rpc> @<offset> (vanilla 0x.., ours 0x..)` line in report.txt. Not part of `differ` or `allow` (RPCs whose key
is missing or extra are not compared).
- `totals.payload`: actions with a payload≠ (unmapped actions excluded).
- Ceiling `max_payload_diffs`: seeded at the first `--update` (or pin), then ratcheted down; a rise is
  `WORSE: payload≠ N>M` (wire). Absent = `payload≠ N unchecked` under better. Seeded 2026-12-13 from master 511a72df6
  after two `--fresh` runs of every entry gave identical lists (0 unstable of 265; the 41 det entries don't judge it).
  An entry found nondeterministic later: drop its ceiling, track it (a replay determinism bug) and update it with
  `RSF_PAYLOAD_SEED=0`, which leaves an entry without a ceiling report-only.
- Nightly: `out/nightly/<stamp>/payload.tsv`, one line per action, `<entry> <conn>#<n> <rpc> <offset> <vanilla> <ours>`
  (`tools/wire-judge.py payload out/regress rf-nightly`): the exactness line's work list.
