# fix-dotick handover (2026-12-11)

Task (main): det-ai-short's 22 bare `InvokeHandlerBase`1.DoTick` census draws (jitter draws
`census::label_jitter` left unkeyed), checked after fix-census landed.

## Finding

- Not Buoyancy.CheckSleepState (that was the guess). All 22 matched 1:1 a randomized fire with
  no keyed draw: 21 PuzzleReset.ResetTick, 1 WakeAIZ.TickWakeAIZ (f=2).
- Their next listed due is not DoTick's reschedule + jitter. The invoke was cancelled and
  re-registered after the run (PuzzleReset.ResetTimer: `CancelInvoke` +
  `InvokeRandomized(ResetTick, Random.Range(0,1), resetTickTime, 0.5)`; AIInformationZone's
  tickWakeAIZ likewise), e.g. generator.static's ResetTick ran at f=26 (due 0.785, repeat 10)
  and next at f=158 due 4.93, not ~10.8.
- So `base + Range == next` can never hold and the fire found no draw.

## Change

- crates/rsf-server/src/determinism/census.rs `label_jitter`: a next due outside
  `base ± random` is a re-registration's; the fire takes its draw by position, as one past the
  log's end does. Exact in f32: rounding is monotone, so every jittered due lies in
  `[fl(base - random), fl(base + random)]`.
- Test: tests/server/unit/determinism_census.rs `reregistered_invoke_keys_its_jitter`.
- det-ai-short: 22 bare → 1 (checked with a throwaway census::load probe, not committed).

## Open

- The last bare draw (f=160) is PuzzleReset key `…/10752727714023145552`: two PuzzleResets
  log the same `where` (f=7 lists both), so they share one place key and "next" is the other
  one's run, which falls inside base ± random by chance. That's a census-key collision
  (fix-census's area), not a label_jitter fix.
