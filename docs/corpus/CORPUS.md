# Session corpus

Manual sessions with a real `RustClient.exe`, recorded both directions. Captures live in
`out/corpus/<date>-<server>-<what>/` (gitignored: real traffic) — `tap.jsonl` (+ `server.log`); this
index is the tracked record of what each one contains. Never overwrite a session folder; add a row.

Record a vanilla session: `tools/tap-run.ps1 -Seed 12345 -Size 1000 -Save out/m2/proceduralmap.1000.12345.289.sav
-Out out/corpus/<name> -CaptureSeconds 3000 -TimeoutSeconds 3600 -StopFile out/corpus/stop.flag`, join
`127.0.0.1:28945`, then create the stop file. Ours: `rsf-server +rsf.map out/m2/…map +rsf.save out/m2/…sav
+server.ip 127.0.0.1 +server.port 28015 +rsf.capture out/corpus/<name>/tap.jsonl`, join `127.0.0.1:28015`.

| Session | Server / build | Map / save | Player did | Notes |
|---|---|---|---|---|
| `2026-10-19-vanilla-gather-realclient` | vanilla staging 25675327 | 1000/12345, M2 save | farmed, built, hit trees and an ore node, picked up hemp, planted seeds; died once and respawned | capcheck 163,255/163,255 exact (6,363 Ticks, 197 client RPCs) |
| `2026-10-19-ours-gather-realclient` | rsf-server (M2) | 1000/12345, M2 save | same intent | user saw: no tree X markers, no wood from hits, thrown rock despawns, can't plant, odd physics standing on an ore node. Unhandled: `BaseMelee.CLProject`, `BasePlayer.OnProjectileAttack`/`OnProjectileUpdate` (rock throw) |

Older single-purpose captures (not in this folder): `out/tap/25675327-realclient` (real-client walk,
capdiff reference), `out/capdiff/realclient.jsonl` (real client on rsf-server, M1).
