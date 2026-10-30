# NPCs

`crates/rsf-server/src/npc/`. Vanilla (build 26139947): NPCPlayer.cs, ScarecrowNPC.cs,
HumanNPC.cs, NPCPlayerCorpse.cs, BasePlayer.cs (OnAttacked, Hurt, ScaleDamage, OnDied, Save).

Player-type NPCs (`NPCPlayer`: scarecrows, scientists, tunnel dwellers, bandit guards, shopkeepers,
mission providers) are handled as animals are (docs/server/ANIMALS.md): no AI. They carry `Npc`
and `Combat`, never `Player` (no connection, tick, AntiHack or metabolism).

| Piece | Where |
|---|---|
| Saved NPCs (shopkeepers, mission providers; AI NPCs are never saved) restored from the `.sav`, networked as `BasePlayer.Save` for a non-owner (no main, metabolism, life stories) | `entity::saved` → `npc::spawn::{network_player, restored}` |
| A replay's NPCs and their held entities, spawned at startup with vanilla's uids as their first snapshot showed them (`EquipLoadout` rolls) | `npc::spawn::init` (rsf.pins `npcs`) |
| `mortarCooldown = -GetNetworkTime` per send | `npc::save` |
| Damage: `BasePlayer.OnAttacked` → `ScarecrowNPC.Hurt` (soul release, `scarecrow_body_dmg_modifier`) → `BasePlayer.Hurt` / `ScaleDamage` (worn area protection from its snapshot's wear, else `baseProtection`; weapon `DamageProperties`; `pveBulletDamageMultiplier`), flinch signals, headshot effect | `npc::damage` (from `melee::on_attacked`) |
| Death: `BasePlayer.OnDied` → `NPCPlayer.CreateCorpse` (type's corpse prefab, `Reserved2`/`Reserved5`, clothes kept, `ApplyLoot` = its `LootSpawnSlots`), `Strip`, the dead snapshot, `KillMessage` next frame (children die with it); `NPCPlayerCorpse.PreDropItems` keeps the clothes out of the drop | `npc::corpse`, `combat::corpse::drop_items` |
| Movement, look, flags, model state, held item, AI signals (`Signal.Attack` swings), strikes on players | pinned: `animal::puppet` (`npcs`), `combat::npc_hits` |

Not ported: AI (brains, navigation, senses, target choice, thrown beancans), `SetLootableIn`
(corpses are not lootable here yet), a soul-released scarecrow's `bonusLootSlots`, worn-item
condition loss, `HumanNPC` mounting, the NPC's own `Hurt` → `Senses.Memory`.

## Pins (`rsf.pins` → `npcs`)

`tools/replay/src/npcs.rs`: every unsaved entity of vanilla's stream with a `basePlayer` whose
prefab is under `assets/prefabs/npc/` or `assets/rust.ai/agents/npcplayer/` (not a corpse), and its
children (held entities), with:

- `snapshot`: its last snapshot before the window opens, else its first (hex `ProtoBuf.Entity`);
- `start` / `track` / `leaves` / `rpcs` as the animals' (`animal::pins`); a destroy followed
  within 0.5 s by a snapshot is a group switch (the snapshot's group reproduces it), not a leave;
- `snaps`: later snapshots whose state (not pose) changed — `npc::apply_snapshot` takes vanilla's
  flags, model state and held item, keeping our health and life state.

Left out of `rpcs`: what the server sends itself (`Client_SetJustAttacked`, the flinch signals
5–9) and sends to nobody (`capdiff::session::Pkt::unheard`: an NPC's owner RPCs —
`SetHostileLength`, `UpdateMetabolism`, `HitNotify` — have no connection).

The NPC's children follow its group switches and hiding (`npc::follow`).

## Replay status (2026-10-30, botfarm batch-3)

On master fece213 the NPCs cut batch-3 from 6706 to 6657 differing actions (of 14152): missing
`signalfromserverex(other)` 3207 → 2600 (the scarecrows' attack swings). Left: ours sends ~10 %
more NPC signals and snapshots than vanilla's recipients got (no per-viewer leaves: a viewer that
lost the NPC keeps it until the NPC switches group); NPC-thrown beancans (AI) are not spawned, so
the scarecrow that blew itself up in s4 lives on; a few player hits on a scarecrow that vanilla
did not land (no `HitNotify`/flinch in vanilla) land in ours.
