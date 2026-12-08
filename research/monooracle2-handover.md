# monooracle2 handover

Follow-up to fix-monooracle. The write-up is research/mono-oracle.md (§ rsf-unity sweep).

- Push 1 (rsf-unity): `smooth_step` and `ln` are NaN-exact, `project` and `signed_angle_v`
  value-exact. New `rsf_unity::wide::Wide` (Mono load/store + SSE NaN rules). `lerp` and
  `inverse_lerp` are left inexact pending main's call (doc lists their callers). rsf-unity
  selects ALL, so the push carries a full A/B.
- Harness: 110 cases (`cases.rs` recorded + `unity_cases.rs` sweep). Signature strings drive the
  inputs; byref args and a struct `this` come back as outputs; 14 icalls are routed. The latest
  fuzz logs are `out/monooracle2/fuzz*.log`.
- Next: the vector-replay mode on rsf-io (task 2), then the icall-stub ranking (task 3).
