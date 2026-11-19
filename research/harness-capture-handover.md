# Port harness, capture side (harness-capture, 2026-11-19)

Design: research/port-harness-design.md §1 (§6 settled). Branch `fix-harness-capture` (from
fix-harness 4ded383a). Rust side: harness1, research/harness-handover.md on fix-harness.

## Format additions (what the tap now writes; matches harness1's contract)

- Probe key `save = true` (ProbeConfig/ProbeState; `like` copies it). Every networkable node of
  `pre`/`post` gets `"save": "<base64 ProtoBuf.Entity>"` = `Save(SaveInfo{forDisk, cachedTime})`
  then `PostSave`, written before `PostSave` runs (as WatchTap). A node that is destroyed or has
  no `net` at snapshot time: `"destroyed": true` and no save (in practice post only).
  Serializer: `tools/tap/src/EntitySave.cs` (`EntitySave.Base64`, `EntitySave.Saving`), shared
  with WatchTap. While `Saving`: ProbeTap's prefix records nothing (no probe records from inside
  Save), RandTap drops records. Re-entrant (restores the outer value).
- Node key order: `{"id","type","v",["save"|"destroyed"],["inv"]}`.
- RPC args: a `BaseEntity.RPCMessage` param is recorded by default (IsSimple) under its param name
  (`rpc` for CodeLock.TryUnlock) as `{"player": <net id|null>, "read": "<base64>"|null}`; `read`
  = bytes from the stream's current position to its length, read at entry without moving it.
  **Scenario-made RPCMessages (`rsf.call lk TryUnlock pl`) have `read: null`** (no stream); the
  decoder must treat null as an empty stream. The RPC player joins the graph roots.
- Unchanged: `id`, `type`, `v` (state paths), `s` statics keys = the toml strings, `clk`, `rrt`, `rng`.

## Probe generation

- `rsre packet <build> A.B,C.D` (comma list now) → `out/packets/<build>/<T.M>.json`; json gains
  `Statics` per method (ldsfld/ldsflda) and `Fields` (FieldFacts.cs: Entity/Edge/Simple/Saved/Type/Item).
- `replay probes-gen --vectors <system> [--fns A.B,…]` → `data/vector-probes/server/<system>.toml`
  (tools/replay/src/probes_vectors.rs). Without `--fns`: the system packet's ported methods; each
  fn needs its own packet (error names the rsre command). Rules: state = entity, simple, (not
  Saved or entity-holding); graph = entity-holding fields (+ one level through a non-entity
  holder: `engineSwitchPrefab.instance`, arrays/lists `x.*.y`, EntityRef → `.uid`); statics =
  static scalars ∪ var convars; rng / invokes from the closure; save and clock always.
  `data/vector-probes/server/exclude.txt`: bare glob = never, `state: <glob>` = graph only.
- Known looseness: `Saved` = read by any `Save(SaveInfo)` (+ callees depth 2 + callvirt overrides),
  so a field read only for the network message counts as saved (entity-holding fields go to state
  anyway for that reason). Big closures (DoRepair: 491 methods through callvirt overrides) give
  dozens of state names that are null on the actual nodes; harmless by contract (only non-null
  pre paths need a watch::Field). Generated tomls carry no per-fn knobs (`known`, `ignore`): add a
  merge of hand keys when one is needed.

## Pilot captures

Scenario changes: doors.txt gains d9 + code lock lk (whitelisted pl, p2 not); `rsf.auth <codelock> <player>`
adds to `whitelistPlayers`. Runner: SYSTEM=x … PROBES=data/vector-probes/server/x.toml on install
clone `rust-builds/26139947-harnesscap`, port 29440, raw probe.jsonl in `out/vectors/server-<x>/`.
Extraction used harness1's uncommitted save-aware rsf-vectors (copied into a temp worktree);
this branch's own `vectors` bin drops `save`, so re-extract after fix-harness lands:
`vectors out/vectors/server-<x>/probe.jsonl --out data/vectors/server/<x> --cap 24 --per-shape 2`.

| fn | calls | vectors | pre saves | post saves (changed) |
|---|---|---|---|---|
| CCTV_RC.SetLookingAtPoint | 4 | 2 | 2 | 2 |
| CodeLock.TryUnlock (noop, not listed, unlock) | 3 | 3 | 6 | 1 |
| AutoTurret.IdleTick | 1154 | 10 | 10 | 8 |
| BaseCombatEntity.DoRepair | 22 | 15 | 30 | 18 |
| MiningQuarry.EngineSwitch | 16 | 5 | 20 | 10 |

No probe in these files has callees probed, so `calls` is empty everywhere. The doors run took
6592 s of server wall for 800 frames (others ran 70–110 s); cause not looked at (host load?).
