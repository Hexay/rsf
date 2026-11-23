# Core handover: Exact pass

Index and conventions: research/core-handover.md.

Branch `fix-core-exact` (worktree /srv/agents/work/rf-core-exact, gate worktree rf-core-exact-gate).
Task: make the most-called `(none)` covered-but-unverified ports provable. (none) verified 940 → ~967
(master wave coverage + own 8–10 entry runs; the merge wave gives the real number).

Method
- Work list: `out/core-exact/cands.tsv` (calls, name, nohit|secondary|suspect, tag sites), from the
  scratchpad `cands.py <wt> <ledger.json> <coverage.json> <shared.txt> <out>`; per-tag entry index
  `hitidx.py <run-suffix> <out.json>`; `cover.py` picks entries covering host tags.
- Each wiring calls the unwired breadth port at the live site of the vanilla method that calls it
  (decompile read per site), so the host's passing entries hit the tag. A/B vs master per push:
  every file identical but coverage.json and det-spawns `site` line numbers.

Pushes
1. 89f775dc3 (pure, 940 → 961): flags_port predicates via HasFlag; Door/locks/PlayerOpenLoot/SVSwitch/
   AnyMounted; CanInteract, CanHoldItem, OnReceiveTick, ShouldParent, kick-unresponsive, TeamUpdate,
   UpdateAcquaintancesFor, endloot, DoImmediateDemolish, teleportpos (player-flag ports, IsAlive,
   timeSinceLastTick); ValidBounds/GetHeight (TerrainMeta getters, OutOfMargin, NormalizeZ); Kill /
   SendNetworkUpdate_Flags (get_IsDestroyed); GetID (CoordToID).
2. f859b7af7 (behaviour, bytes unchanged): CanInteract IsTransferProtected/IsRestrained/crawl branch,
   OnReceiveTick IsTransferProtected, PlayerOpenLoot IsTransferring, ValidBounds.Test tutorial group
   (assert: unreachable, no groups 100..1000). Drops IsIncapacitated in entries that never crawl-check.
3. 32401edfc (pure): InputState Flip/IsDown/WasDown/WasJustPressed in OnReceiveTick (`tick::input_state`);
   BasePlayer.IsConnected and BaseNetworkable.ShouldNetworkTo split from secondary tags.
4. (pure): IsGod via IsAdmin/IsDeveloper/IsConnected; HasEntityInParents EqualNetID (not reached yet).

Open (not done; next agent)
- Still nohit in the core port files: IsDebugging, TriggeredNoclip + HasMovedInLS/ComparePos (ours'
  TriggerParent lacks the EntityMovementMask check: behaviour), BaseScriptableObject ops (live item
  code compares ids, not ScriptableRef), ByteMap, StartSetFlags/FlagsUpdateScope (live `flags::set`
  lacks InvalidateNetworkCache/OnFlagsChanged: merge = behaviour), get_IsNpc, IsBot (occlusion::supports
  takes `&Player`), GetNetworkPosition/Rotation (save takes `&Transform`), TerrainWaterMap.GetHeight01
  (ours' lerp is f32, the port uses `lerp_exact`: check bytes).
- Signage `RPC_UpdateSign`'s "!msg.player.IsAdmin" is ours' `is_admin` (admin OR developer): behaviour fix.
- rsf-npc NPCPlayer/BaseAIBrain (≈500M census calls) and rsf-ai rows left to their owners.
