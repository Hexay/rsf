# calldiff handover (fix-calldiff, 2026-12-08)

`replay calldiff` / `target/sim/calldiff`: the first port-tagged call where ours and vanilla part.
Use and design: docs/net/replay/CALLDIFF.md.

## Proofs (fresh captures, out/botfarm/calldiff/r1, r3; script out/calldiff/shield.txt)
- (a) gather8-auto-s8 shield pickup, r3 `--user 76561190000000000 --from 7.41`: MISSING
  Item.MaxStackable under PlayerInventory.GetIdealPickupContainer ← GiveItem ← WorldItem.Pickup;
  ours' GetIdealPickupContainer ret=1 (belt), vanilla's GetIdealSlot ret=7 (wear) vs ours' -1.
  = vanilla's equipOnPickup branch ours lacks (item/give.rs TODO). End state agrees: shield in
  ours' invMain[17], absent in vanilla's.
- (b) vehicles-ramupdate / metab-lifestory-s3 new-player spawn, r1 `--user …`: MISSING
  BaseNetworkable.SendNetworkGroupChange / UpdateNetworkGroup on the new player under
  BaseNetworkable.Spawn ← ServerMgr.SpawnNewPlayer ← ClientReady (fixed on fix-spawngroup 9aa8932d3,
  not in this branch).
- (c) r3 join, no `--from`: vanilla's OfflineMetabolism on the loading sleeper calls
  ItemContainer.OnCycle(1) (containerWear), ours doesn't (metabolism/offline.rs "Not ported").

## Gotchas
- Re-arm vanilla probes per run (`repro run --probes F`): RSF_PROBE_MAX_MB counts from the last arm;
  r2 hit it 6 min after boot and came back empty.
- `--user` first; without it the handshake's OnNetworkMessage timing is the first divergence.
- False hits the tool exposed: `#[hit]` on a shared entry before its type check (RPC_StartClimb on
  every RPC, WorldItem.Save on every entity) — fixed here; others show in the "ours' hits on
  entities vanilla never calls them on" line.
- OfflineMetabolism's hit is on the system (no ent); replay pins tick, so per-invoke pairing can't match.

## Open
- Tag gaps the never-called list shows (PlayerInventory.GiveItem folded into BasePlayer.GiveItem).
- Item.MaxStackable/IsDroppedInWorld/GetAnyBackpack: the equipOnPickup port (owner fix-queue).
