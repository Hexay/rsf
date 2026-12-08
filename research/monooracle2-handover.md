# monooracle2 handover

Follow-up to fix-monooracle. Write-up: research/mono-oracle.md (§ rsf-unity sweep, § Vector mode,
§ Engine stubs ranked).

- rsf-unity: `smooth_step` and `ln` are NaN-exact, `project` and `signed_angle_v` value-exact. New
  `rsf_unity::wide::Wide` (Mono load/store + SSE NaN rules). `lerp` and `inverse_lerp` are left
  inexact pending main's call (doc lists their callers).
- rsf-io: every float→int conversion goes through rsf-unity `round/floor/ceil_to_int` (Mono gives
  int.MinValue on overflow/NaN). Found by vfuzz on ElectricBattery's full-charge flag.
- Harness: `mono-oracle vectors` (self-check + port, per fn), `vector FN [N]` (one replay),
  `vfuzz N [fn|type]` (mutated `pre`). Run from `out/monooracle2/run` (Mono crash dumps land in
  the cwd). Logs: `out/monooracle2/vectors2.log`, `vfuzz.log`.
- Open: the self-check's misses (doc lists them by cause); sNaN quieting left unported; stubs next
  are Transform hierarchy math, then Physics (`tools/mono-oracle/stubrank.py`).
