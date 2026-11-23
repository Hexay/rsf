# Core-type breadth ports (rsf-server)

Core types port into rsf-server itself (decision 2026-11-21): new files only, `pub fn` + `/// port:` +
`#[crate::probe::hit]`, unwired; every tag gets a `Vector-Skip` trailer. One file per agent under research/core/;
a new agent adds its own file and a line here.

- research/core/players.md — fix-port-player: BasePlayer (+nested), PlayerInventory/Eyes/Loot/Metabolism/Modifiers/Belt.
- research/core/entities.md — fix-port-entity: BaseEntity, BaseNetworkable, BaseCombatEntity, BaseMountable, Trigger*.
- research/core/items.md — fix-port-items: Item, ItemContainer, ItemManager, ItemMod*, loot containers; `ItemGraph`.
- research/core/world.md — fix-port-world: Climate, ConVar.Weather, World, HeldEntity, BuildingBlock, BaseProjectile.
- research/core/core-tail.md — fix-port-core3: visibility grid, occlusion, ConnectionQueue, WaterLevel, ServerMgr, clans.
- research/core/breadth-r5.md — fix-core5: census `(none)` methods; vehicles/deploy/world/games sub-agents; Unity math.
- research/core/exact-pass.md — fix-core-exact: wiring `(none)` ports so entries hit them.
- research/core/core-vectors-r6.md — fix-core-vec: `core-*` scenario vectors, StartSetFlags wiring.
- research/core/snapshot-order.md — fix-snap-order: puppet deliveries as vanilla's per-viewer SendAsSnapshot.
- research/core/bench-gaps-r6.md — fix-bench-gaps: bench claims, `block::set_flag` removal, window closes.
- research/net-handover.md — fix-dismount: mount pins matched by vanilla frame (herd2-puppetpose kick).
