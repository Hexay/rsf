# fix-tapprobe handover (round 8, capture tooling)

Worktree /srv/agents/work/rf-tapprobe (branch fix-tapprobe from origin/master 8d0490ec7), clone
/srv/agents/work/rust-builds/26139947-tapprobe, k=27 (port 29640), own tap build out/tapprobe/tap-bin
(`TAP_BIN`), scratch out/tapprobe/.

## Push 1: SaveInfo + msg (1ddf3fea5, in progress)

- Tap: `ProbeSave.cs` encodes a `BaseNetworkable.SaveInfo` arg; vector probes add the entry msg and
  the record's top-level `msg` (after the call). `ProbeValue.IsArg` takes SaveInfo; `ProbeState.Roots`
  adds the connection's player. Format: docs/net/PROBES.md § Record, § Vectors.
- rsf-vectors: `Vector::msg`, `Vector::save_info`, `Observed::msg`, `check::compare_msg`,
  `save::compare_leaves`; extract shape adds `disk:`/`wrote:`. Tests: crates/rsf-vectors/tests/msg.rs.
- rsf-server bench: `vector/save_arg.rs` (SaveInfo/ProtoEntity FromProbe moved from arg.rs,
  ToWorld for ProtoEntity, connect_viewer/disconnect_viewers), `save_this` skips network saves.

## Queue

2. ProbeTargets.OwnerOf for any EntityComponentBase (`baseEntity` = `gameObject.ToBaseEntity() as T`).
3. RSF_PROBE_MAX_MB per window (reset on `rsf.probes`), plus a per-process hard ceiling.
4. (coordinator, after 3) at the window's start mark, record each LivestockAnimal's
   `conditionUnsentHealth` (unsaved, LivestockAnimal.cs:236/1552/1586) plus `DecayStarted` as a
   cross-check (it IS disk-saved: SaveFamiliarity :2176, Load ORs it :2197; main accepted). Format
   and reader agreed with fix-livestock (a9f46a7889578c87a). Then recapture combat4-hurtparent-s16
   and one herd entry as NEW entries; byte A/B identical on existing entries.

## Files read

- out/decomp/26139947/src/Assembly-CSharp/NPCNetworking.cs:56-64 — SaveComponent writes
  npcTargetState only when `isServer && !info.forDisk`.
- BaseNetworkable.cs:26-74 — SaveInfo {msg, forDisk, forTransfer, forConnection, cachedTime}.
- BaseEntity.cs:4942-4963 — ownerInfo reads `info.forConnection.userid`; components' SaveComponent last.
- EntityComponent.cs — `baseEntity` = `gameObject.ToBaseEntity() as T`, cached lazily.
- tools/tap/src/ProbeTargets.cs:28-44 — OwnerOf (task 2).
- tools/tap/src/ProbeTapOut.cs:12-24, ProbeTap.cs:22-25 — RSF_PROBE_MAX_MB per process (task 3).
