# Autoprobe capture line handover (2026-12-13)

Vanilla inputs for the called fns that have none: arm the generated probes, record, convert, install.
Background: research/autoprobe-handover.md, docs/net/PASSIVE-CAPTURE.md. Slot `/srv/agents/work/rf-slot-capture`.
(research/capture-handover.md is the older round-7 capture, still cited by CORPUS.md and EXACT-PASS.md.)

## State

- [ ] trial (arm all, ~20 min), [ ] main's go, [ ] long run, [ ] vectors + bench, [ ] install, [ ] oracle seed list.
- Trial 1 (`cap-trial`, 11:20) never finished booting: the user slice sat at memory.high beside two heavy compiles
  (peak 52.8 GB, server 2.9 GB), then the box rebooted at 11:34. It measured nothing about the arm set.
- Clone `/srv/agents/work/rust-builds/26139947-autoprobe` checked 2026-12-13 against the base install: same
  BUILD.txt, Assembly-CSharp.dll and UnityPlayer.so.
- `out/capture/arm-all.toml`: 4923 probes (4617 at cap 4 max 24, 306 hot at cap 1 max 8); 560 fns left out because
  out/autoprobe/vec-er and vec-near already hold them.

## Commands (from the slot, in the background)

- `out/capture/run.sh <run name> <arm.toml> <minutes>`: refuses a leftover server, mod or busy port; waits until the
  user's anon+shmem is under 35 GB; runs census-run under the vanilla lock on port 29380 with a private `TAP_BIN`.
  Its watchdog stops this clone's server after 30 s over 46 GB and writes why to `out/capture/<run>.stop`.
- Outputs: memory every 5 s in `out/capture/<run>.mem`, every record in `out/botfarm/<run>/probe-all.jsonl`, windows
  in `r*/`, per-window logs in `run-<i>.log`.
- The steps after a run: research/autoprobe-handover.md § Next capture, with probe-all.jsonl as the input.

## Found

- census-run.sh passed `PROBES` on to tap-run through the environment, so the emit-ready and emit-near captures armed
  at boot as well as in window 0 (both server.log files show two arms). Fixed: it unsets PROBES before `repro up`.
- Those runs also replayed every window; emit-ready lost two 900 s hung replays. `repro run --no-replay` skips it, and
  census-run uses it whenever PROBES is set.
- Records made between arming and a window's start mark used up a fn's `max`, were in no `r<n>` slice, and `repro down`
  deleted them. census-run now keeps the whole file.
- `repro run --probes` waited 900 s for the arm reply; about 4.9k probes at the measured 130 ms each is 640 s or more.
  Now 2400 s.
- The tap drops records past `RSF_PROBE_MAX_MB` (default 1024) per arm, whatever census-run's `MAX_MB` says;
  run.sh sets 8192 (hard limit `RSF_PROBE_HARD_MB` 12288).
- Both runs spent most probe calls past `max` (87 M and 511 M calls `maxed`, 100 s and 339 s in the tap): a fn that
  is done still costs a prefix per call until it is re-armed away.
