# Linux vanilla install and the out/ data it produces

The Linux path from a fresh checkout to every per-build `out/` artifact the server's real world
reads (truth, world, bakes). No game client, Steam account or root needed.

## Install (DepotDownloader, pinned)

steamcmd is 32-bit and needs i386 libc (root to install); DepotDownloader is 64-bit .NET and
downloads the free dedicated server (app 258550) anonymously, pinned by depot manifest:

```sh
B=/srv/agents/work/rust-builds
# DepotDownloader-linux-x64.zip from github.com/SteamRE/DepotDownloader/releases → $B/depotdownloader/
$B/depotdownloader/DepotDownloader -app 258550 -depot 258552 -manifest 1632958440323253420 -dir $B/26139947
$B/depotdownloader/DepotDownloader -app 258550 -depot 258554 -manifest 2507054976021021832 -dir $B/26139947
chmod +x $B/26139947/RustDedicated   # gotcha: DepotDownloader drops exec bits
printf 'buildid 26139947\n' > $B/26139947/BUILD.txt   # tools/vanilla-lib.sh reads the build from it
```

258552 = Linux binaries, 258554 = shared content (~5.3 GB). Current branches, build ids and
manifest gids: `https://api.steamcmd.net/v1/info/258550` (`depots.<id>.manifests.public.gid`).

## Data, in order (each from the checkout root; `SERVER_DIR` defaults to the path above)

| step | writes | time |
|---|---|---|
| `tools/truth-run.sh` | `out/truth/<build>/` (Harmony mod dump; docs/truth/TRUTH-EXTRACTOR.md) | ~1 min |
| `tools/map-sav.sh` | `out/m2-<build>/proceduralmap.1000.12345.289.{map,sav}`, `out/occlusion/<build>/*.dat` | ~6 min |
| `tools/bake-all.sh` | `out/physics`, `out/building` (placement + extra), `out/combat` (combat, explosives, corpses), `out/climate` | ~2 min |

`task truth`, `task m2:sav` and `task bake:all` run the same on Linux. Only one vanilla server may
run from an install at a time (`vanilla_check_idle`). A vanilla server takes ~3 GB RSS.

Botfarm's `--world bigmap`: `SEED=2026 SIZE=2000 OUT=out/m2-26139947-2000 tools/map-sav.sh` (~8 min).
rsre (botfarm's class hierarchy): `task rsre:build`, then
`DOTNET_ROLL_FORWARD=Major tools/rsre/bin/Release/net9.0/rsre snapshot <install> --build <id> --no-source`
(net9 tool, .NET 10 runtime).

## Console and capture

- `tools/tap-run.sh` = `tap-run.ps1` (env vars instead of switches; usage in its header).
- Gotcha: the Linux server ignores stdin unless it is a TTY, so there is no console-window
  equivalent of `vanilla-console.ps1`. Commands go over web RCON (`RCON_PASSWORD` → `+rcon.web 1`
  on PORT+1); botfarm's client is `tools/botfarm/src/rcon.rs`.
- Binaries run outside `cargo run` need `libsteam_api.so` beside them (RUNPATH `$ORIGIN`); botfarm
  copies it from `target/<profile>/build/steamworks-sys-*/out/` at startup.

## Oracle install and lockstep runs (world checks, vectors)

The deterministic vanilla runs (`out/vectors/<run>`: det.jsonl, det-end.sav, server.log) run from
`$B/26139947-oracle`, a reflink clone, never the base install:
`cp -a --reflink=always $B/26139947 $B/26139947-oracle` (6 GB apparent, ~0 on btrfs; what
tools/vectors-run.sh does when it is absent). Nothing else is installed into it: `tools/tap-run.sh`
builds tools/tap (`dotnet build`, .NET SDK 10) against its Managed dir, deploys `RsfTap.dll` into
its HarmonyMods for the run and removes it after. Rebuild = delete the dir and clone again.

A world check's vanilla run, without writing data/vectors (vectors-run.sh would, and `cargo run`s
`vectors` outside the build lock): `tools/determinism-run.sh` with the scenario header's env, e.g.
`OUT=out/vectors/npcw1 FRAMES=4800 RSF_DET_RANDLOG=1 RSF_DET_INVOKES=0-4800
RSF_SCENARIO=$PWD/data/scenarios/npc-combat.txt TAP_BIN=out/tap-bin/<you>
SERVER_DIR=$B/26139947-oracle PORT=<29100+20k> tools/locked.sh vanilla sh tools/determinism-run.sh`
(~3 min; add `PROBES=data/vector-probes/<system>.toml` where the check reads probe.jsonl).
