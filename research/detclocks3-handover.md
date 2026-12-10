# fix-detclocks3 handover (2026-12-10)

Follows `git show 1f875a443:research/detclocks2-handover.md`. Tasks: boot-cache gate on `determinism::det(world)`;
the halloweenportalentry genericFloat2 (timeAlive) rows.

## Gate

`persist::boot_cache::build` checks `determinism::det(world)` itself (was `DetermConvars.seed`
passed in by `start::install`; same marker).

## Portal timeAlive: HalloweenDungeon.PostServerLoad

Not a cache rebuild. Calldiff probe out/detclocks2/portal-invalidate.toml
(`BaseNetworkable.InvalidateNetworkCache`, when.prefab "portal", `stack = 8`) on a det vanilla
re-run of det-ai-short (26139947-probegraph clone, PORT=29380, PROBE_BOOT=1; end save 0 state
differences vs the pinned one): 16 calls, all at load/spawn (`OnNetworkGroupChange` <
`BaseNetworkable.Spawn` < `SaveRestore.Load` / `HalloweenDungeon.Spawn` /
`DeepSeaManager.ServerInit`), none in the det frames. Vanilla saves the boot-built cache, filled
after `PostServerLoad`'s `timeAlive += Random.Range(0f, 60f)` (12028: world.sav 50.51486 →
88.86831). Ours: `spawn_group::dungeon_fresh::portal_post_server_load`, from
`persist::load::post_load` (net id order), pinned draw at site `HalloweenDungeon.PostServerLoad`
added to the `Restored` record's genericFloat2; skipped on live-snapshot / `live_save` loads.

## Proof

- One base (A = 6caea3859 = master + fix-detclocks2, B = this); ab-bytes, 12 entries: the 10
  windows (list in `git show 1f875a443:research/detclocks-handover.md`) byte-identical; det-ai-short and
  det-gather-nodes change only the 4 portal genericFloat2 rows.
- det-ai-short: 2174 → 2170 state≠, prefix 0/481; all 4 portals equal vanilla (draws `gen:pin`).
- det-gather-nodes: 2193 → 2193, prefix 0/1001. Its store's rand.jsonl has no
  `HalloweenDungeon.PostServerLoad` calls (recorded before `RSF_TAP_RAND_SITES='*'`?), so the 4
  draws fall to `sim` and the rows stay unequal with other values. A re-pin with current
  det-record should close them.

## Open

- det-gather-nodes boot pins lack the site: re-pin (fix-det's det re-pin), then re-check.
- det-record's PORT defaults to 29280 on every install: two concurrent det-records on different
  installs collide (passed PORT=29380 here).
