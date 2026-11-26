# Deployables: industrial (`io/industrial/`)

Index and graph core: DEPLOYABLES.md § IO graph. IO side: rsf-io `crafter`/`adaptor`.

## Industrial

`IndustrialEntity.Queue` runs after the life story queue, whole.

- IndustrialCrafter (`crafter.rs`, RPCs `crafter_rpc.rs`):
  CheckCraft every 5 ± 2.5 s while On → RunJob (blueprint slots 0–3 with the parent workbench's
  level, ingredients from 4–8, FullOutput when 9–12 can't take it) → CompleteCraft after the
  blueprint time; `inventory.givebp` (conn/give.rs). Repro `data/repro/io-crafter.txt`.
- IndustrialStorageAdaptor (`adaptor.rs`, `adaptor_sort.rs`): passthrough = Power In − 1; the
  parent container's dirty mark (polled before `loot_tick`) → RequestSort → `SortQueue` after the
  pending trees → ApplySorting (stack merge, `item::sort` = .NET introsort, positions). Name sort
  (`adaptor_name.rs`) compares truth translations.json ranks (TranslateDump: each item's
  GetServerTranslation per server language, ranked by vanilla's InvariantCultureIgnoreCase
  compare); without the file it stays off. Repro `data/repro/io-adaptor-sort.txt`.
- IndustrialConveyor (rsf-io `conveyor`, `industrial` = FindContainerSource; host
  `conveyor*.rs`, `storage.rs`): ScheduleMove every 5 ± 2.5 s while On → RunConveyor (filters
  Any/And/Not, buffers, min/max, quick move, split + MoveToContainer, ReceiveItemTransferDetails
  within 30 m); `refresh` from NotifyIndustrialNetworkChanged (pipe connect, Disconnect,
  ClearConnections, load). Strict mode's multi-frame transfer (a run over 1.5 ms of wall time
  stops after a filter pass or an output; the next run resumes there) is ported, its stop pinned
  (`conveyor_frames`: vanilla's next-run `multiFrame*` fields, probe watch); unpinned, runs
  complete (`conveyor_frames.rs`). Adaptors on ovens: no
  container (not ported). Repro `data/repro/io-conveyor.txt` (`pipe` step = the pipe tool).
- Hopper (rsf-io `hopper`, host `hopper.rs`): Power In (0) ≥ 8 sets Reserved8, which repeats
  QueueScan every 0.5 s (→ `IndustrialEntity.Queue`); its industrial storage is the parent box's
  whole inventory; `SetParent` sets the mount flags from the box's `HopperMountType` (Barrel
  Reserved3, else Reserved4). Not ported: the item intake (ScanForItemsTick, MovingItems, IntakeItem
  need the ItemTrigger / RaycastOriginPoint / MoveTarget geometry from the client bundles).
  Vectors `data/vectors/io-hopper`.
- Placement parents a setSocketParent deployable to a `SupportsChildDeployables` target
  (`farming::parent::supports_child_deployables`; building blocks still not).
