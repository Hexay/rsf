# fix-gridon handover (2026-12-09)

## What landed

- `frame_grid = true` on 13 has-frames entries whose cause sets only improve on vanilla's recorded frames:
  ballista-r2-t1, clocks3-loot-w7, clocks5-hunt-s1-tt, combat4-hurtparent-cond-r12, frames-animals-r10,
  frames-familiar-r12, frames-hunt-r11, gather8-auto-s12, gather8-gaps-s11, gather8-reach-w1,
  gather8-siege-s4, livestock-firstsnap-r3, mutate-r3-t1.
- Per-entry numbers and cause sets: research/gridon-results.md.
- Still off: 7 noise, 6 mixed, 41 unchanged, 41 worse, 3 deliberate opt-outs (ai11-critters,
  deaths-npchits-s14, deaths-woundroll-s15).

## Fitted-to-free-clock suspects

On the grid these break entries that pass on the free clock. They look like send or timer rules fit to
ours' free clock. Don't trace them on wall-clock captures (main, 2026-12-09). Check them first when the
det lockstep scenarios show a divergence:
- Sleep span placement: secondsSleeping (currentLife/previousLife) is off by ms to 85 ms on the grid in
  6 entries (life5-tod, events27-halloween, clocks4-playerclocks-s2, ...). Where StartSleeping/EndSleeping
  land on frames.
- Mission-state send phase: client_receivevalidmissionstates missing or extra around join's
  server_requesttrees and later ConsoleCommands (5 entries).
- Battering-ram broadcast phase: client_batteringramupdate extra or missing (4 entries).
- Smaller: signalfromserverex after moveitem (3), BallistaGun.UpdateManualAim probes (2).

## Proof

- Trial: out/clocks/gridon-{free,grid}.log, gridon26-*.log, gridon41-*.log.
- Full A/B: see the proof commit's AB-Entries trailer.
