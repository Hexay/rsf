# botfarm — findings from the bot loop (staging 26139947)

Vanilla-side facts and bot-loop gotchas the farm runs turned up. Run mechanics: docs/net/BOTFARM-RUN.md;
bot engine: docs/client/HEADLESS-CLIENT.md § Bots.

## Vanilla behaviour seen by bots

- Vanilla accepts the first tick after an admin `teleportpos`.
- Vanilla broadcasts `chat.add` to every bot.
- Bears and polar bears (vanilla AI) kill bots at the rally spots.
- Seed 12345 has no buildable spot: DoPlace toasts "Cannot build this close to Harbor/Substation".
  Hence `--world bigmap`.
- Vanilla's DoPlace rejections on bigmap: "Blocked by Wood Storage Box" (boxes re-placed on one
  spot), a road, a car lift, and Harbor where a group's spot lies late in the rally list.

## Hard-to-reach surface (what a call's guard or handler needs)

- Global-group entities (`ClanManager`, `RelationshipManager`): the client view skips them; bots
  target the global managers directly (`precond.rs`).
- A held item's RPCs need its held entity to appear; weapon mods and phones never showed one.
- A weapon mod's zoom needs the mod attached; landmine disarm needs a second player on it;
  `EngineSwitch`/`DieselEngine` need a quarry / excavator parent; trains need a track spawn.
- Fractional reload is accepted only for shotguns/bolt/crossbow after a `StartReload`; a launcher
  with an empty magazine and livestock loading (a flatbed module and a led animal) were exercised
  but never accepted.
- `BaseMelee.CLProject`, `BaseAIBrain.SubmitAIDesign`: no target to call them on.
- Monument/event machinery (rentable shops, satellite computer, coaling tower, excavator, lifts,
  NPC talkers, travelling vendor, missions, reclaim terminal, wipe laptop) stays behind the catalog's
  deny list.

## Bot-loop gotchas

- An `entity.spawn`'s snapshot can arrive after the console reply, so a reach step waits for it.
- Stopped-short walks are corrected (by the server) or blocked (every heading).
- Siege waits 3 s after a teleport (AntiHack cooldown); bots join 2.5 s apart (vanilla's
  ID_IP_RECENTLY_CONNECTED, docs/design/BOTFARM.md § Bot CLI).
