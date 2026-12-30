# Wire-exact judge and tracked items

The bar: an entry's wire-visible output (client messages, saves, plugin hooks) may not get worse than its ceiling, and
no det entry's exact prefix may shrink. Internal-only divergence never fails a push; it becomes a tracked item.

## Classes (`tools/wire-judge.py verdicts <regress logs>`)
A failing entry's `WORSE:` reasons decide (a later log wins per entry: regress, retry, accept):
- **internal**: every reason is `state≠ N>M` or `probes≠ N>M`.
- **wire**: anything else worse: differ, `payload≠` (§ payload≠), unmapped, kicked, `cause back`, `sendcount new|worse`, `prefix N<M` (det),
  an unmeasured metric, or an unknown reason (unknown counts as wire).
- **error**: ERROR / MISSING lines (no output to judge; timeouts are retried by the caller first).

## Steps (`tools/wave-judge.sh`, run by tools/fastgate.sh after the trailer accepts)
1. **QUARANTINED**: the entry's tracked item is an open quarantine: not a failure.
2. **INTERNAL**: replayed once more with `--accept` (the ceiling follows, logged in the toml's `accepted`) and a
   tracked item written. A wire move in that rerun (a flaky entry) fails it like any other.
3. **UNATTRIBUTED**: a wire failure whose toml the branch doesn't touch is replayed with the base binary
   (`tools/replay-at.sh <base>`, `<run>/base-rerun.txt`). Base fails it too: the entry is quarantined (tracked item,
   kind `quarantine`). Base passes: it stays a failure.
4. What is left is a `FAIL` and fails the push (`<run>/judge-fails.txt`).

Tracked items of a push that doesn't land are removed; a landed one commits them with its ratchet. `--dry` replays and
writes nothing.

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
wave = "20261212-075928"   # the gate run's dir name, or nightly-<stamp>
branches = ["fix-repin-20261212b"]
```
A quarantine holds until the item is closed or deleted: the entry still runs and its numbers still show, but its
failures don't hold pushes. Lift it once the entry passes on master again.

## payload≠
An action's `missing`/`extra` compare keys only (`rpc <name>(<role>)`); payload≠ catches a wrong field inside an RPC both
sides send. `tools/replay/src/payload.rs` pairs each action window's server→client RPCs by key and entity in send order
(by key alone when the entity is unmapped), rewrites vanilla's mapped entity/item ids to ours' (ids ≥ 2^16, as LE u64
and as varints; updateditemcontainer/updateitem/updateloot decoded and their small uids mapped field by field,
`payload_uids.rs`; uids no client message named are paired from the compared RPCs, containers by index and items by slot
and itemid, kept one-to-one over the life: a uid that breaks the pairing, or a wrong item in the right slot, still
differs; a held entity's id no settled pair names is equal when it is as far from its item's paired uid on both sides)
and records the first pair whose bytes differ: `Action.payload` = `{rpc, offset, vanilla, ours, len}`, a
`payload≠ <rpc> @<offset> (vanilla 0x.., ours 0x..)` line in report.txt. Not part of `differ` or `allow`.
- `totals.payload`: actions with a payload≠ (unmapped actions excluded).
- Ceiling `max_payload_diffs`: seeded at the first `--update` (or pin), then ratcheted down; a rise is
  `WORSE: payload≠ N>M` (wire). Absent = `payload≠ N unchecked`. Det entries don't judge it.
- An entry found nondeterministic: drop its ceiling, track it (a replay determinism bug) and update it with
  `RSF_PAYLOAD_SEED=0`, which leaves an entry without a ceiling report-only.
- An entry whose payload≠ wobbles on one binary keeps its ceiling with a recorded noise (§ Noise).
- Nightly: `out/nightly/<stamp>/payload.tsv`, one line per action, `<entry> <conn>#<n> <rpc> <offset> <vanilla> <ours>`
  (`tools/wire-judge.py payload out/regress rf-nightly`): the exactness line's work list.

## Noise
Some entries' payload≠ moves by a few between runs of one binary (a replay determinism bug, tracked apart). Builds
assumed equal are not: measure on one archived sha, never compare numbers across builds.
- `noise_payload` / `noise_state` in the toml's `[expect]` (default 0) are written only by `replay regress noise
  <entry>… [--runs N] [-j N]`: N (default 5) runs each on one binary, outcome cache bypassed; noise = max − min and
  the ceiling = the top of the spread (a change logged in `accepted`). Every run above the old ceiling + noise refuses the entry: a real rise.
  Run it at an install, under `tools/locked.sh gate`, from master (MERGING.md § Installs), never in a branch.
- Judge: WORSE only above ceiling + noise; `--update` lowers a ceiling only to measured + noise. WORSE reasons still
  name the bare ceiling (`payload≠ 155>153`).
- Safety net, for a metric with no recorded noise: when every WORSE reason is a +1 on payload≠ or state≠, `regress run`
  (not `--accept`) replays the entry once more, fresh, with the same binary. Rerun within the ceilings: PASS on its
  numbers with ` — noise: <first reasons>, rerun <numbers>`, which the fast gate logs as `NOISE` in
  `out/fastgate/events.log`. Rerun over too: FAIL on the first run with ` — rerun: <reasons>`. A rise of 2 or more,
  or a +1 with any other reason, fails at once.
